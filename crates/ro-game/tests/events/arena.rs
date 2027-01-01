//! Titan's Arena in an instance whose level is the fight's (K394, RE-TA-1/2/6): one `FiveClansTownArena_C` per base
//! is opened as a spawned actor at its base's point, the base's firewall reaches the client as `CurrentGateState`
//! (RepLayout command 16), and a dead fighter revives at its own clan's base.
#![allow(
    clippy::cast_possible_truncation,
    reason = "world coordinates in f32 (spec 6.4)"
)]

use std::collections::BTreeSet;

use ro_content::event::definition::EventDefinitionRow;
use ro_content::{CharacterClass, Nation, PlayerClass, Race, StartPoint};
use ro_game::effect::Effect;
use ro_game::event::five_clan::FiveClanView;
use ro_game::unit::UnitRef;
use ro_net_ue::NetGuid;
use ro_net_ue::replication::{ContentObject, read_content_block_header, read_new_actor};
use ro_protocol::enums::ENetRole;
use ro_protocol::rep::{FieldUpdates, ReplicatedClass};
use ro_protocol::udp::{self, FiveClansTownArenaCRep};
use ro_util::{ClanId, Clock, NpcId};

use super::*;
use crate::remote::{LEVEL, NPC_IDS, VIEWER, level_builder, new_actor};
use crate::ue_client::{AnyRefs, Delivered, take};

const WOLVES: ClanId = ClanId(41);
/// The base the viewer's clan holds: the first by actor name, 5 m from the viewer.
const BASE_ONE: Vec3 = Vec3::new(VIEWER.x + 500.0, VIEWER.y, VIEWER.z);
const BASE_RADIUS: f32 = 300.0;

/// A Karus start point of the level named `name` at `at`, as the five `PlayerTown_C` of `L_ClanBoss_5v5`.
fn base_point(name: &str, at: Vec3) -> StartPoint {
    StartPoint {
        level_path: LEVEL.to_owned(),
        actor_name: name.to_owned(),
        location_cm: at,
        rotation_pitch_deg: 0.0,
        rotation_yaw_deg: 0.0,
        rotation_roll_deg: 0.0,
        town_nation: Nation::Karus,
        random_radius_cm: BASE_RADIUS,
        nation: Nation::Karus,
        minimum_level: 1,
        maximum_level: 83,
        level_number: 0,
        gate_name: String::new(),
        player_level_cap: 0,
    }
}

/// The bases of the test level: `(arena actor, town actor)` in base order, as the five of `L_ClanBoss_5v5`.
const BASES: [(&str, &str); 5] = [
    ("FiveClansTownArena_C_1", "PlayerTown_C_1"),
    ("FiveClansTownArena_C_2", "PlayerTown_C_3"),
    ("FiveClansTownArena_C_3", "PlayerTown_C_5"),
    ("FiveClansTownArena_C_5", "PlayerTown_C_7"),
    ("FiveClansTownArena_C_7", "PlayerTown_C_9"),
];
/// The half extent of every test base's box, cm.
const BOX_HALF: i32 = 1_000;

/// Where base `n` (0 = the first) stands: the first near the viewer, the others 400 m and more away.
fn base_at(n: usize) -> Vec3 {
    BASE_ONE + Vec3::X * (40_000.0 * f32::from(u8::try_from(n).unwrap()))
}

/// The level of the harness with five base points and boxes, and a Five Clan event fought in its zone.
fn arena_content() -> Content {
    let bases: Vec<String> = BASES
        .iter()
        .enumerate()
        .map(|(n, (arena, town))| {
            let at = base_at(n);
            format!(
                r#"{{"arena": "{arena}", "town": "{town}", "center_cm": [{}, {}, {}], "half_extent_cm": [{BOX_HALF}, {BOX_HALF}, {BOX_HALF}], "yaw_deg": 0}}"#,
                at.x as i32, at.y as i32, at.z as i32
            )
        })
        .collect();
    let five_clan = EventDefinitionRow {
        configuration: format!(
            r#"{{"maximum_clans": 5, "nation_places": 1, "clan_seats": 5, "crystal_losses": 3, "out_hours": 5, "crystal_npc_id": 4317, "boss_npc_id": 21005, "closed_below_percent": 50, "last_clan_below_percent": 20, "dead_out_seconds": 120, "boss_delay_seconds": [300, 420], "boss_respawn_hours": 72, "boss_spawn_group": "L_ClanBoss_5v5/titan_boss", "bases": [{}]}}"#,
            bases.join(", ")
        ),
        duration_minutes: Some(60),
        winning_score: None,
        ..definition(EventId(-105), "five_clan_crystal", "five_clan", "attach")
    };
    // The harness's viewer is a level-1 warrior: the session content needs its class rows, as `common::content`'s.
    let mut builder = level_builder()
        .class_coefficient(common::coefficient(
            PlayerClass::Warlord,
            0.0026,
            0.0,
            0.003,
        ))
        .class_start(common::start(
            Race::OrcWarriorMale,
            CharacterClass::Warrior,
            PlayerClass::Warlord,
            [70, 70, 60, 50, 40],
            (41, 21),
            ValueStatus::Observed,
        ))
        .events(EventRows {
            definitions: vec![five_clan],
            ..EventRows::default()
        });
    for (n, (_, town)) in BASES.iter().enumerate() {
        builder = builder.start_point(base_point(town, base_at(n)));
    }
    builder.build().unwrap()
}

/// A harness on the arena's level, the viewer a member of [`WOLVES`], its instance reporting to the returned end.
async fn arena() -> (crate::remote::Harness, mpsc::UnboundedReceiver<EventReport>) {
    let content = arena_content();
    let setup = ro_game::zone::world_actors::ZoneSetup::from_content(
        &content,
        common::dorion().zone_id,
        1,
        None,
        NPC_IDS,
        ro_game::instance::ActorIdRange {
            first: 1_000_000,
            last: 1_000_999,
        },
    )
    .unwrap();
    let mut h = Harness::new_using(setup, &tuning(128, 0), None, move |deps| {
        deps.session.content = Arc::new(content);
    })
    .await;
    let viewer = h.viewer;
    h.instance.player_mut(viewer).unwrap().clan = Some(Arc::new(ro_game::social::ClanTag {
        id: WOLVES,
        name: "Wolves".to_owned(),
        authority: ro_db::clan::ClanAuthority::Leader,
        grade: 1,
        cape: None,
        alliance: None,
        bonuses: Vec::new(),
    }));
    let (service, heard) = EventReporter::channel();
    h.input(InstanceInput::Event(EventInput::Connect(service)));
    for _ in 0..40 {
        h.tick();
    }
    (h, heard)
}

/// The fight running in the harness's zone, [`WOLVES`] on base 1; no boss is due (the test level has none).
fn fight() -> FiveClanView {
    FiveClanView {
        is_running: true,
        is_fighting: true,
        boss_due: false,
        zone: Some(common::dorion().zone_id),
        crystal_npc: NpcId(4317),
        boss_npc: NpcId(21005),
        dead_out: Duration::from_secs(120),
        bases: [(1, WOLVES)].into(),
        out: BTreeSet::new(),
        out_characters: BTreeSet::new(),
    }
}

type Tape = FieldUpdates<FiveClansTownArenaCRep>;

fn tape(d: &Delivered) -> Tape {
    let mut r = d.data.reader();
    if d.open {
        let actor = read_new_actor(&mut r, true, &mut AnyRefs).unwrap();
        assert!(
            actor.spawn.is_none(),
            "a base is a placed actor (level export v11)"
        );
    }
    let header = read_content_block_header(&mut r, true, &mut AnyRefs).unwrap();
    assert_eq!(header.object, ContentObject::Actor);
    assert!(header.has_rep_layout);
    let payload = take(&mut r, header.payload_bits);
    FiveClansTownArenaCRep::read_props(&mut payload.reader(), &mut AnyRefs).unwrap()
}

/// The delivered indices of the opens of the base actor `name`.
fn opens_of(h: &crate::remote::Harness, name: &str) -> Vec<usize> {
    let own = h.instance.zone().unwrap().level_actor_guid(name);
    let is_it = |guid: NetGuid| own == Some(guid);
    let delivered = &h.client.delivered;
    (0..delivered.len())
        .filter(|i| delivered[*i].open && is_it(new_actor(&delivered[*i]).actor))
        .collect()
}

/// RE-TA (e7f115e8c, read live in zone 2500): the class net cache of `FiveClansTownArena_C` is the 10 Actor properties
/// (indices 0 to 9) and its one own replicated property `CurrentGateState` at index 10, no net function, and its
/// network checksum is the AActor checksum 0x295e1466 folded with that bool: 0x7ee03db2. The property goes out as
/// RepLayout command 16 (after the 15 AActor commands), and the export of a placed base names the class by that
/// checksum. `GateActor_Child_C` replicates nothing of its own and has no entry.
#[tokio::test]
async fn the_arena_class_net_cache_and_checksum_are_re_ta_s() {
    let class = &udp::FIVE_CLANS_TOWN_ARENA_C;
    assert_eq!(class.checksum, Some(0x7ee0_3db2));
    assert_eq!(class.net_field_count, Some(11));
    let gate = class.field_index("CurrentGateState").unwrap();
    assert_eq!(class.fields[gate].ty, "bool");
    assert_eq!(class.fields[gate].handle, Some(16));
    // The net cache numbers whole properties: the RepLayout commands of one struct property (Actor's
    // AttachmentReplication.*) share one index.
    let mut properties: Vec<&str> = Vec::new();
    for field in &class.fields[..gate] {
        let property = field.name.split('.').next().unwrap();
        if !properties.contains(&property) {
            properties.push(property);
        }
    }
    assert_eq!(
        properties.len(),
        10,
        "CurrentGateState is net cache index 10: {properties:?}"
    );
    assert_eq!(
        gate + 1,
        class.fields.len(),
        "CurrentGateState is the last command"
    );
    assert!(
        udp::CLASSES
            .iter()
            .all(|c| !c.name.starts_with("GateActor")),
        "the gate has no net cache entry"
    );
    assert!(udp::CLASSES.iter().any(|c| c.name == class.name));

    let (h, _heard) = arena().await;
    let zone = h.instance.zone().unwrap();
    let base = zone.level_actor_guid("FiveClansTownArena_C_1").unwrap();
    let entry = zone.netguids().lookup(base).unwrap();
    let path = entry.path.as_ref().unwrap();
    assert_eq!(path.name.to_text().unwrap(), "FiveClansTownArena_C_1");
    assert_eq!(path.network_checksum, 0x7ee0_3db2);
}

/// Level export v11: each base is a `FiveClansTownArena_C` placed in the level, opened by its path with no spawn
/// information; the viewer near base 1 gets its channel opened once, with its roles and no gate yet; the bases 400 m
/// away are not opened (relevant by distance).
#[tokio::test]
async fn the_bases_are_placed_actors_opened_by_their_path() {
    // RE-TA-6: the class net cache holds 11 entries and CurrentGateState is RepLayout command 16.
    let class = &udp::FIVE_CLANS_TOWN_ARENA_C;
    assert_eq!(class.net_field_count, Some(11));
    let gate = class.field_index("CurrentGateState").unwrap();
    assert_eq!(class.fields[gate].handle, Some(16));
    let (h, _heard) = arena().await;
    let opens = opens_of(&h, "FiveClansTownArena_C_1");
    assert_eq!(opens.len(), 1, "base 1 is opened once");
    let opened = &h.client.delivered[opens[0]];
    let first = tape(opened);
    assert_eq!(first.values.role.value(), Some(&ENetRole::RoleAuthority));
    assert_eq!(
        first.values.current_gate_state.value(),
        None,
        "no gate before a fight"
    );
    assert!(
        opens_of(&h, "FiveClansTownArena_C_2").is_empty(),
        "400 m away"
    );
}

/// RE-TA-1/2: once the fight runs, the base's gate reaches the client as `CurrentGateState`; with no boss alive (the
/// test level has none) every gate is down, so base 1 is updated to `false`, once.
#[tokio::test]
async fn the_gate_reaches_the_client_as_current_gate_state() {
    let (mut h, _heard) = arena().await;
    let open = opens_of(&h, "FiveClansTownArena_C_1")[0];
    let channel = h.client.delivered[open].channel;
    let gates = |h: &crate::remote::Harness| -> Vec<Option<bool>> {
        h.client.delivered[open + 1..]
            .iter()
            .filter(|d| d.channel == channel && !d.data.is_empty())
            .map(|d| tape(d).values.current_gate_state.value().copied())
            .collect()
    };
    assert_eq!(
        gates(&h),
        Vec::<Option<bool>>::new(),
        "vacuum guard: no fight"
    );
    h.input(InstanceInput::Event(EventInput::FiveClan(Some(fight()))));
    for _ in 0..4 {
        h.tick();
    }
    assert_eq!(
        gates(&h),
        [Some(false)],
        "the boss is not alive: the gate is down"
    );
}

/// The official rules: a dead fighter falls back to its own clan's base: its town revive lands within the base
/// point's radius, not at the zone's other points. Vacuum guard: without the fight the same revive lands elsewhere.
#[tokio::test]
async fn a_dead_fighter_revives_at_its_clans_base() {
    for running in [true, false] {
        let (mut h, _heard) = arena().await;
        let view = FiveClanView {
            is_running: running,
            ..fight()
        };
        h.input(InstanceInput::Event(EventInput::FiveClan(Some(view))));
        let viewer = h.viewer;
        h.instance.apply(&mut vec![Effect::Kill {
            unit: UnitRef::Player(viewer),
            killer: None,
        }]);
        let at = h.clock.now();
        h.instance
            .apply(&mut vec![Effect::Revive { player: viewer, at }]);
        let unit = &h.instance.player(viewer).unwrap().player.unit;
        assert_eq!(unit.life, ro_game::unit::Life::Alive, "running {running}");
        let near_base = unit.position.truncate().distance(BASE_ONE.truncate()) <= BASE_RADIUS + 1.0;
        assert_eq!(near_base, running, "running {running}: {:?}", unit.position);
    }
}

/// The official base limit in the base box (level export v11): with two players in base 1's box the timer starts,
/// and after 120 s both still inside die; a player standing alone in the box starts no timer (the vacuum guard).
#[tokio::test]
async fn two_players_in_a_base_box_die_after_its_limit() {
    for crowd in [false, true] {
        let (mut h, _heard) = arena().await;
        let viewer = h.viewer;
        let other = crowd.then(|| h.subject(BASE_ONE).0);
        // A clan member too, so the fight seats it instead of putting it out.
        if let Some(other) = other {
            let clan = h.instance.player(viewer).unwrap().player.clan.clone();
            h.instance.player_mut(other).unwrap().clan = clan;
        }
        h.input(InstanceInput::Event(EventInput::FiveClan(Some(fight()))));
        for _ in 0..13 {
            h.clock.advance(Duration::from_secs(10));
            h.tick();
        }
        let dead = |h: &crate::remote::Harness, id| {
            matches!(
                h.instance.player(id).unwrap().player.unit.life,
                ro_game::unit::Life::Dead { .. }
            )
        };
        assert_eq!(
            dead(&h, viewer),
            crowd,
            "crowd {crowd}: the viewer 5 m from the box's centre"
        );
        if let Some(other) = other {
            assert!(dead(&h, other), "the second player in the box");
        }
    }
}

/// F20957: before the boss appears (the fight's preparation) the bases' doors stay shut: base 1's gate reaches the
/// client as standing, and two players in its box are still alive after the limit, where they die once the fight runs
/// (`two_players_in_a_base_box_die_after_its_limit`, the vacuum guard).
#[tokio::test]
async fn before_the_boss_the_doors_stay_shut_and_no_timer_runs() {
    let (mut h, _heard) = arena().await;
    let open = opens_of(&h, "FiveClansTownArena_C_1")[0];
    let channel = h.client.delivered[open].channel;
    let viewer = h.viewer;
    let other = h.subject(BASE_ONE).0;
    let clan = h.instance.player(viewer).unwrap().player.clan.clone();
    h.instance.player_mut(other).unwrap().clan = clan;
    let preparation = FiveClanView {
        is_fighting: false,
        ..fight()
    };
    h.input(InstanceInput::Event(EventInput::FiveClan(Some(
        preparation,
    ))));
    for _ in 0..13 {
        h.clock.advance(Duration::from_secs(10));
        h.tick();
    }
    let gates: Vec<Option<bool>> = h.client.delivered[open + 1..]
        .iter()
        .filter(|d| d.channel == channel && !d.data.is_empty())
        .map(|d| tape(d).values.current_gate_state.value().copied())
        .collect();
    assert_eq!(gates, [Some(true)], "the doors stand");
    for id in [viewer, other] {
        assert_eq!(
            h.instance.player(id).unwrap().player.unit.life,
            ro_game::unit::Life::Alive
        );
    }
}

/// F20957: the Summoning Scroll is allowed in Titan's Arena (rule 9), but a player in a base, the safe zone, cannot be
/// teleported (rule 7): the viewer in base 1's box is kept out of it, and 30 m away it is not. Vacuum guard: without a
/// fight nothing keeps it out.
#[tokio::test]
async fn the_summoning_scroll_is_kept_out_of_the_bases_only() {
    let (mut h, _heard) = arena().await;
    let viewer = h.viewer;
    assert!(!h.instance.forbids_party_summon(viewer), "no fight");
    h.input(InstanceInput::Event(EventInput::FiveClan(Some(fight()))));
    h.tick();
    assert!(h.instance.forbids_party_summon(viewer), "in base 1's box");
    h.instance.player_mut(viewer).unwrap().unit.position = BASE_ONE - Vec3::X * 3_000.0;
    assert!(
        !h.instance.forbids_party_summon(viewer),
        "outside every base"
    );
}

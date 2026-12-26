//! Remote players on zone TCP (Phase 2 Task 20): the answers to c2s 0x03/0x05 for other players
//! (s2c 0x03/0x05 and 0x03/0x06, by the visible set), the blink of an arriving player and its clear
//! to every observer (s2c 0x09, G-P2-16), and the equipment visual to the player and its observers
//! (s2c 0x29/0x02). Driven through the instance's tick with players of the zone TCP login
//! (`common/zone_join.rs`) and test players; interest management is set up from the `[interest]`
//! tunables and the relevancy facts. The answers for level NPCs, which follow the requester's UDP
//! channels, use the UDP harness of `common/remote.rs`. The byte comparison with the capture is
//! `remote_tcp_golden.rs`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
#[path = "common/remote.rs"]
mod remote;
#[path = "common/ue_client.rs"]
mod ue_client;
#[path = "common/zone_join.rs"]
mod zone_join;

use glam::Vec3;
use metrics_exporter_prometheus::{PrometheusBuilder, PrometheusHandle};
use ro_game::effect::Effect;
use ro_game::instance::{ActorIdRange, InstanceInput, OpenBudget};
use ro_game::interest::InterestConfig;
use ro_game::item::{Container, ItemInstance, SlotRef};
use ro_game::player::{AbnormalType, SPAWN_PROTECTION};
use ro_game::unit::{ActorId, PlayerId, UnitRef};
use ro_game::world::AdmissionId;
use ro_game::zone::remote_actors::InterestTuning;
use ro_game::zone::world_actors::ZoneSetup;
use ro_net_ue::NetGuidCache;
use ro_protocol::enums::{EquipmentType, UnitType};
use ro_protocol::rep::FieldMask;
use ro_protocol::tcp::{
    ActorListRequest, ActorListRequestEntries, ActorSelfSetupComplete, ActorSpawnCompactRemoteList,
    ActorSpawnFullList, ActorStateDelta, PingKeepalive,
};
use ro_protocol::udp::SocialGameStateCRep;
use ro_protocol::{Dir, TcpMessage, decode_tcp, facts};
use ro_util::{CharacterId, Clock, ItemId, ItemSerial, ZoneId};
use zone_join::{TcpClient, Zone};

const FIRST_ACTOR_ID: u64 = 9000;
const START_MS: i64 = 1_796_000_000_000;
/// The interest update period of the tests (the registered 6 ticks).
const EVERY: usize = 6;
/// The client's cache pointer of a request entry (any value; the server ignores it).
const CLIENT_POINTER: u64 = 0x0000_7FF6_1234_5678;
/// Where the first login stands.
const AT: Vec3 = Vec3::new(-103_610.0, -2891.0, -56.0);

fn setup() -> ZoneSetup {
    ZoneSetup {
        zone: ZoneId(common::DORION),
        zone_name: "Dorion".to_owned(),
        channel: 1,
        channel_rules: ro_game::world::ChannelRules::default(),
        is_event_zone: false,
        level_path: "/Game/Maps/Dorion/L_Dorion".to_owned(),
        world_settings: Some("WorldSettings_1".to_owned()),
        level_actors: Vec::new(),
        npc_actor_ids: ActorIdRange {
            first: 257,
            last: 999,
        },
        spawned_actor_ids: ro_game::instance::ActorIdRange {
            first: 1_000_000,
            last: 1_000_999,
        },
        game_state: SocialGameStateCRep::default(),
        game_state_fields: FieldMask::empty(),
        world_time_at_start_s: 0.0,
        elapsed_at_start_s: 0,
        netguids: NetGuidCache::new(),
    }
}

fn tuning() -> InterestTuning {
    InterestTuning {
        grid: InterestConfig {
            cell_size_cm: 8000,
            hysteresis_pct: 10,
            max_visible: 128,
            update_every_ticks: u16::try_from(EVERY).unwrap(),
        },
        budget: OpenBudget {
            per_connection_per_tick: 4,
        },
        relevant_timeout_ms: 0,
        join_classes: Vec::new(),
    }
}

/// The instance with its first zone TCP login (the viewer), interest management on, the viewer
/// ready and not blinking; its violation counters on a local recorder.
async fn zone() -> (Zone, PrometheusHandle, PlayerId) {
    let recorder = PrometheusBuilder::new().build_recorder();
    let metrics = recorder.handle();
    let mut z =
        zone_join::zone_with_player_recorded(setup(), FIRST_ACTOR_ID, START_MS, &recorder).await;
    z.instance
        .set_interest(tuning().setup(std::iter::empty()).unwrap())
        .unwrap();
    let viewer = z.instance.player_id(z.character).unwrap();
    observer(&mut z, viewer);
    (z, metrics, viewer)
}

/// Makes a logged-in player a ready, normal viewer (its UDP join and spawn protection are not
/// part of these tests).
fn observer(z: &mut Zone, id: PlayerId) {
    z.instance.set_view_ready(id);
    z.instance.player_mut(id).unwrap().abnormal_type = AbnormalType::Normal;
}

/// Another zone TCP login at `at`, a ready normal viewer.
async fn login(z: &mut Zone, name: &str, at: Vec3) -> (PlayerId, zone_join::Login) {
    let login = z.login(name, at).await;
    let id = z.instance.player_id(login.character).unwrap();
    observer(z, id);
    (id, login)
}

/// A test player (no connection) at `at` with its own actor id, in the abnormal type `abnormal`.
fn subject(z: &mut Zone, n: u64, at: Vec3, abnormal: AbnormalType) -> PlayerId {
    let mut player = common::player(&common::warrior_row(), 1);
    player.character = CharacterId(50_000 + i64::try_from(n).unwrap());
    player.actor_id = ActorId::new(5000 + n).unwrap();
    player.name = format!("Subject{n}");
    player.unit.position = at;
    player.abnormal_type = abnormal;
    z.instance
        .add_player(player, AdmissionId::new(20_000 + n))
        .unwrap()
}

/// Runs the ticks of one interest update period.
fn update(z: &mut Zone) {
    for _ in 0..EVERY {
        z.instance.tick(z.clock.now());
    }
}

fn request(ids: &[u64]) -> TcpMessage {
    TcpMessage::ActorListRequest(ActorListRequest {
        entries: ids
            .iter()
            .map(|&actor_id| ActorListRequestEntries {
                cached_actor_ptr: CLIENT_POINTER,
                actor_id,
            })
            .collect(),
    })
}

/// Queues `msg` as the TCP input of the zone's first player and runs a tick.
fn send(z: &mut Zone, msg: TcpMessage) {
    z.inbound
        .try_send(InstanceInput::Tcp {
            character: z.character,
            admission: z.admission,
            msg,
        })
        .unwrap();
    z.instance.tick(z.clock.now());
}

/// A message out of its 0x04 envelope, if it is in one.
fn unwrapped(msg: TcpMessage) -> TcpMessage {
    match msg {
        TcpMessage::ZlibEnvelopeS2c(envelope) => *envelope.compressed_block,
        other => other,
    }
}

/// Every message the server has queued for the client.
async fn drain(tcp: &mut TcpClient) -> Vec<TcpMessage> {
    tcp.drain().await.into_iter().map(unwrapped).collect()
}

/// The `n` messages the client must get, each within the harness's long wait, then every further one
/// that is queued.
async fn receive(tcp: &mut TcpClient, n: usize) -> Vec<TcpMessage> {
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        out.push(unwrapped(tcp.recv().await));
    }
    out.extend(drain(tcp).await);
    out
}

/// The violations of `kind` counted so far.
fn violations(metrics: &PrometheusHandle, kind: &str) -> f64 {
    metrics
        .render()
        .lines()
        .find(|l| l.starts_with("ro_violations_total") && l.contains(&format!("kind=\"{kind}\"")))
        .and_then(|l| l.rsplit(' ').next())
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.0)
}

fn actor_id(z: &Zone, id: PlayerId) -> u64 {
    z.instance.player(id).unwrap().player.actor_id.get()
}

// covers: tcp:0x03:actor_spawn_compact_remote_list
#[tokio::test]
async fn actor_list_request_for_visible_player_is_answered() {
    let (mut z, metrics, _) = zone().await;
    let b = subject(&mut z, 1, AT + Vec3::X * 1000.0, AbnormalType::Normal);
    update(&mut z);
    let id = actor_id(&z, b);
    send(&mut z, request(&[id]));
    let got = receive(&mut z.tcp, 2).await;
    let player = &z.instance.player(b).unwrap().player;
    // The full list, then the compact list with the same player (capture frames 2180 -> 2187).
    assert_eq!(
        got,
        [
            TcpMessage::ActorSpawnFullList(ActorSpawnFullList {
                entries: vec![player.remote_full_entry().unwrap()],
            }),
            TcpMessage::ActorSpawnCompactRemoteList(ActorSpawnCompactRemoteList {
                entries: vec![player.remote_spawn_entry().unwrap()],
            }),
        ]
    );
    assert_eq!(violations(&metrics, "unexpected_message"), 0.0);
}

/// The entries are the subject's own state: the full character record of its self state and the
/// identity record of its self identity (R-PROTO-6), in the form of the captured player entries.
#[tokio::test]
async fn the_answer_carries_the_spawn_entries_from_the_subject_state() {
    let (mut z, _, _) = zone().await;
    let b = subject(&mut z, 2, AT + Vec3::Y * 2000.0, AbnormalType::Normal);
    update(&mut z);
    let id = actor_id(&z, b);
    send(&mut z, request(&[id]));
    let got = receive(&mut z.tcp, 2).await;
    let player = &z.instance.player(b).unwrap().player;
    let TcpMessage::ActorSpawnFullList(full) = &got[0] else {
        panic!("{got:?}");
    };
    let entry = &full.entries[0];
    let own = player.self_state().unwrap().character;
    assert_eq!(entry.selector, 0, "tcp.actor.player_list_selector");
    assert_eq!(entry.actor_id, player.actor_id.get());
    let c = &entry.character;
    assert_eq!(
        (c.max_hp, c.hp, c.mana, c.max_mana),
        (own.max_hp, own.hp, own.mana, own.max_mana)
    );
    assert_eq!((c.nation, c.unit_type), (own.nation, UnitType::UnitPlayer));
    let body = c.full_body.as_ref().unwrap();
    assert_eq!(
        (body.player_class, body.level, body.race),
        (own.player_class, own.level, own.race)
    );
    assert_eq!(body.skin_morph_array, own.skin_morph_array);
    assert_eq!(body.equip_slots.len(), own.equip_slots.len());
    assert!(c.short_body.is_none());
    // Not blinking: the name tail with an empty name.
    assert_eq!(body.is_blinking, AbnormalType::Normal.wire());
    assert_eq!(entry.inner_sub, 3);
    assert_eq!(entry.actor_name.as_deref(), Some(&[][..]));
    assert_eq!(
        (entry.post_state_value, entry.post_state_byte),
        (None, None)
    );

    let TcpMessage::ActorSpawnCompactRemoteList(compact) = &got[1] else {
        panic!("{got:?}");
    };
    let identity = player.self_identity().unwrap();
    let e = &compact.entries[0];
    assert_eq!((e.selector, e.actor_id), (0, player.actor_id.get()));
    assert_eq!(e.name, identity.name);
    assert_eq!(
        e.player_clan_id, identity.player_clan_id,
        "no clan until Phase 6"
    );
    assert_eq!(e.session_idx, identity.session_idx);
    assert_eq!(e.player_character_id, identity.player_character_id);
}

/// Phase 2 RE closure C-3: the spawn records are answers only; an appear pushes none.
#[tokio::test]
async fn appear_pushes_no_spawn_entry() {
    let (mut z, _, viewer) = zone().await;
    let b = subject(&mut z, 3, AT + Vec3::X * 1000.0, AbnormalType::Normal);
    update(&mut z);
    assert!(
        z.instance
            .player(viewer)
            .unwrap()
            .visible()
            .contains(ro_game::unit::UnitRef::Player(b)),
        "visible"
    );
    assert!(drain(&mut z.tcp).await.is_empty());
}

#[tokio::test]
async fn actor_list_request_for_invisible_player_is_refused_once() {
    let (mut z, metrics, _) = zone().await;
    let far = subject(&mut z, 4, AT + Vec3::X * 20_000.0, AbnormalType::Normal);
    update(&mut z);
    let id = actor_id(&z, far);
    for _ in 0..3 {
        send(&mut z, request(&[id]));
    }
    send(
        &mut z,
        TcpMessage::PingKeepalive(PingKeepalive { qpc_ticks: 5 }),
    );
    let got = drain(&mut z.tcp).await;
    assert!(
        matches!(&got[..], [TcpMessage::Pong(_)]),
        "no answer, only the pong: {got:?}"
    );
    assert_eq!(
        violations(&metrics, "unexpected_message"),
        1.0,
        "once per id"
    );
    // Another invisible player: one more.
    let other = subject(&mut z, 5, AT + Vec3::Y * 20_000.0, AbnormalType::Normal);
    update(&mut z);
    let other_id = actor_id(&z, other);
    send(&mut z, request(&[other_id, id]));
    assert_eq!(violations(&metrics, "unexpected_message"), 2.0);
    // The own id and an unknown id: no answer, no violation (Phase 1 rule).
    send(&mut z, request(&[FIRST_ACTOR_ID, 777_777]));
    assert!(drain(&mut z.tcp).await.is_empty());
    assert_eq!(violations(&metrics, "unexpected_message"), 2.0);
}

/// G-P2-16 (K111): a viewer that sees a blinking player arrive gets its 0x09 blink set before it can
/// ask for its records (capture frames 6739 -> 6752 -> 6756); the records carry the blink and no tail.
// covers: tcp:0x09:actor_state_delta
#[tokio::test]
async fn blink_set_precedes_spawn_entry_for_arriving_player() {
    let (mut z, _, _) = zone().await;
    let b = subject(&mut z, 6, AT + Vec3::X * 1000.0, AbnormalType::Blinking);
    update(&mut z);
    let id = actor_id(&z, b);
    send(&mut z, request(&[id]));
    let got = receive(&mut z.tcp, 3).await;
    let player = &z.instance.player(b).unwrap().player;
    assert_eq!(
        got.first(),
        Some(&TcpMessage::ActorStateDelta(ActorStateDelta {
            actor_id: player.actor_id.get(),
            table_selector: 0,
            state_tag: 3,
            state_value: u32::from(AbnormalType::Blinking.wire()),
        })),
        "{got:?}"
    );
    let TcpMessage::ActorSpawnFullList(full) = &got[1] else {
        panic!("{got:?}");
    };
    let entry = &full.entries[0];
    assert_eq!(
        entry.character.full_body.as_ref().unwrap().is_blinking,
        AbnormalType::Blinking.wire()
    );
    assert_eq!(
        (entry.inner_sub, entry.actor_name.as_ref()),
        (0, None),
        "tcp.actor.player_list_tail_kind_blinking"
    );
    assert!(matches!(got[2], TcpMessage::ActorSpawnCompactRemoteList(_)));
    assert_eq!(got.len(), 3);
}

/// A player whose protection ended before the viewer saw it: no 0x09 at the appear, and its
/// entry is normal with the name tail.
#[tokio::test]
async fn present_players_are_not_blinking() {
    let (mut z, _, viewer) = zone().await;
    let far = AT + Vec3::X * 30_000.0;
    let b = subject(&mut z, 7, far, AbnormalType::Blinking);
    let now = z.clock.now();
    z.instance
        .player_mut(b)
        .unwrap()
        .start_spawn_protection(now);
    update(&mut z);
    z.clock.advance(SPAWN_PROTECTION);
    z.instance.tick(z.clock.now());
    assert!(!z.instance.player(b).unwrap().player.is_blinking());
    assert!(drain(&mut z.tcp).await.is_empty(), "it was out of view");
    z.instance.apply(&mut vec![Effect::MoveTo {
        unit: UnitRef::Player(b),
        position: AT + Vec3::X * 1000.0,
        yaw_deg: None,
    }]);
    update(&mut z);
    assert!(
        z.instance
            .player(viewer)
            .unwrap()
            .visible()
            .contains(UnitRef::Player(b))
    );
    let appeared = drain(&mut z.tcp).await;
    assert!(
        appeared.is_empty(),
        "no 0x09 for a player that does not blink: {appeared:?}"
    );
    let id = actor_id(&z, b);
    send(&mut z, request(&[id]));
    let got = receive(&mut z.tcp, 2).await;
    let TcpMessage::ActorSpawnFullList(full) = &got[0] else {
        panic!("{got:?}");
    };
    assert_eq!(
        full.entries[0]
            .character
            .full_body
            .as_ref()
            .unwrap()
            .is_blinking,
        u8::try_from(facts::TCP_ACTOR_STATE_ABNORMAL_TYPE_NORMAL).unwrap()
    );
    assert_eq!(full.entries[0].inner_sub, 3, "the name tail");
}

/// Phase 2 RE closure R-02 #3: a disappear has no TCP message (the removal is the UDP channel
/// close), also for a blinking player.
#[tokio::test]
async fn disappear_sends_nothing_on_tcp() {
    let (mut z, _, viewer) = zone().await;
    let b = subject(&mut z, 10, AT + Vec3::X * 1000.0, AbnormalType::Blinking);
    update(&mut z);
    assert_eq!(drain(&mut z.tcp).await.len(), 1, "the blink set");
    z.instance.apply(&mut vec![Effect::MoveTo {
        unit: UnitRef::Player(b),
        position: AT + Vec3::X * 30_000.0,
        yaw_deg: None,
    }]);
    update(&mut z);
    assert!(
        !z.instance
            .player(viewer)
            .unwrap()
            .visible()
            .contains(UnitRef::Player(b)),
        "gone from view"
    );
    assert!(drain(&mut z.tcp).await.is_empty());
}

/// G-P2-16: when a player's protection ends, the player and every player that sees it get the
/// 0x09 clear; a player that does not see it gets nothing.
#[tokio::test]
async fn blink_clear_reaches_every_observer() {
    let (mut z, _, _) = zone().await;
    let (_, mut near) = login(&mut z, "Cem", AT + Vec3::Y * 1500.0).await;
    let (_, mut far) = login(&mut z, "Dan", AT + Vec3::X * 30_000.0).await;
    let (b, mut own) = login(&mut z, "Gul", AT + Vec3::X * 1000.0).await;
    let now = z.clock.now();
    {
        let player = z.instance.player_mut(b).unwrap();
        player.abnormal_type = AbnormalType::Blinking;
        player.start_spawn_protection(now);
    }
    update(&mut z);
    drain(&mut own.tcp).await;
    let set = |msgs: &[TcpMessage]| {
        msgs.iter()
            .filter(|m| matches!(m, TcpMessage::ActorStateDelta(d) if d.state_value == 4))
            .count()
    };
    assert_eq!(set(&drain(&mut z.tcp).await), 1, "the set on appear");
    assert_eq!(set(&drain(&mut near.tcp).await), 1);
    assert!(drain(&mut far.tcp).await.is_empty());

    z.clock.advance(SPAWN_PROTECTION);
    z.instance.tick(z.clock.now());
    let clear = TcpMessage::ActorStateDelta(ActorStateDelta {
        actor_id: actor_id(&z, b),
        table_selector: 0,
        state_tag: 3,
        state_value: u32::from(AbnormalType::Normal.wire()),
    });
    assert_eq!(drain(&mut z.tcp).await, std::slice::from_ref(&clear));
    assert_eq!(drain(&mut near.tcp).await, std::slice::from_ref(&clear));
    assert_eq!(drain(&mut own.tcp).await, [clear], "the player itself");
    assert!(
        drain(&mut far.tcp).await.is_empty(),
        "it does not see the player"
    );
    assert!(!z.instance.player(b).unwrap().player.is_blinking());
}

/// G-Q-50 (Task 38b M-2): a player that leaves while it blinks takes its clear with it. An observer that
/// got its blink set gets no 0x09 clear of it, at the deadline or later (`tcp_session`'s
/// `a_leave_before_the_deadline_cancels_the_clear` sees only the closed connection of the player).
#[tokio::test]
async fn a_leave_before_the_deadline_sends_no_clear_to_observers() {
    let (mut z, _, _) = zone().await;
    let (b, gone) = login(&mut z, "Gul", AT + Vec3::X * 1000.0).await;
    let now = z.clock.now();
    {
        let player = z.instance.player_mut(b).unwrap();
        player.abnormal_type = AbnormalType::Blinking;
        player.start_spawn_protection(now);
    }
    update(&mut z);
    let of_b = actor_id(&z, b);
    let deltas = |msgs: &[TcpMessage]| {
        msgs.iter()
            .filter(|m| matches!(m, TcpMessage::ActorStateDelta(d) if d.actor_id == of_b))
            .count()
    };
    // Vacuum guard: the viewer sees the player and got its blink set.
    assert_eq!(deltas(&drain(&mut z.tcp).await), 1, "the set on appear");

    z.clock.advance(SPAWN_PROTECTION / 2);
    z.inbound
        .try_send(InstanceInput::PlayerLeave {
            character: gone.character,
            admission: gone.admission,
            reason: ro_game::instance::LeaveReason::Replaced,
        })
        .unwrap();
    z.instance.tick(z.clock.now());
    assert!(z.instance.player_id(gone.character).is_none(), "it left");
    z.clock.advance(SPAWN_PROTECTION);
    update(&mut z);
    assert_eq!(
        deltas(&drain(&mut z.tcp).await),
        0,
        "no clear of a player that left"
    );
}

/// The equipment visual goes to the player and the players that see it, nobody else.
// covers: tcp:0x29:equip_item_visual_multicast
#[tokio::test]
async fn equipment_change_reaches_observers_only() {
    let (mut z, _, _) = zone().await;
    let (owner, mut owner_tcp) = login(&mut z, "Eda", AT + Vec3::X * 1000.0).await;
    let (_, mut far) = login(&mut z, "Fuat", AT + Vec3::X * 30_000.0).await;
    update(&mut z);
    drain(&mut z.tcp).await;
    drain(&mut owner_tcp.tcp).await;
    drain(&mut far.tcp).await;
    let slot = EquipmentType::WeaponRight;
    {
        let player = z.instance.player_mut(owner).unwrap();
        let at = SlotRef::new(Container::Equipment, u16::from(u8::from(slot))).unwrap();
        let worn = ItemInstance::plain(ItemSerial(7), ItemId(120_010_000), 1, 12_000);
        player.inventory.place(at, worn, false).unwrap();
    }
    z.instance.apply(&mut vec![Effect::EquipmentChanged {
        player: owner,
        slot,
    }]);
    z.instance.tick(z.clock.now());
    let visual = TcpMessage::EquipItemVisualMulticast(
        z.instance
            .player(owner)
            .unwrap()
            .player
            .equipment_visual(slot),
    );
    let TcpMessage::EquipItemVisualMulticast(v) = &visual else {
        unreachable!()
    };
    assert_eq!(
        (v.item_id, v.duration, v.equip_slot_type),
        (120_010_000, 12_000, slot)
    );
    assert_eq!(
        drain(&mut z.tcp).await,
        std::slice::from_ref(&visual),
        "an observer"
    );
    assert_eq!(
        drain(&mut owner_tcp.tcp).await,
        [visual],
        "the player itself"
    );
    assert!(drain(&mut far.tcp).await.is_empty(), "not an observer");
}

/// An empty slot: the empty record's item and durability (capture: item 0, duration 0).
#[tokio::test]
async fn equipment_visual_of_an_empty_slot() {
    let (z, _, viewer) = zone().await;
    let v = z
        .instance
        .player(viewer)
        .unwrap()
        .player
        .equipment_visual(EquipmentType::Feet);
    assert_eq!((v.item_id, v.duration), (0, 0));
    assert_eq!(v.actor_id, FIRST_ACTOR_ID);
}

/// R-PROTO-8: what the player writes round-trips, and every truncation of it is refused.
#[tokio::test]
async fn the_written_messages_roundtrip_and_truncations_are_refused() {
    let (mut z, _, _) = zone().await;
    let b = subject(&mut z, 9, AT, AbnormalType::Blinking);
    let player = &z.instance.player(b).unwrap().player;
    for msg in [
        TcpMessage::ActorSpawnFullList(ActorSpawnFullList {
            entries: vec![player.remote_full_entry().unwrap()],
        }),
        TcpMessage::ActorSpawnCompactRemoteList(ActorSpawnCompactRemoteList {
            entries: vec![player.remote_spawn_entry().unwrap()],
        }),
        TcpMessage::EquipItemVisualMulticast(player.equipment_visual(EquipmentType::Head)),
    ] {
        let mut bytes = Vec::new();
        msg.encode(&mut bytes).unwrap();
        assert_eq!(decode_tcp(Dir::S2C, &bytes).unwrap(), msg);
        for cut in 2..bytes.len() {
            assert!(decode_tcp(Dir::S2C, &bytes[..cut]).is_err(), "cut at {cut}");
        }
        let mut trailing = bytes;
        trailing.push(0);
        assert!(decode_tcp(Dir::S2C, &trailing).is_err());
    }

    // R-PROTO-7: a value outside the enum is refused: the slot of 0x29/0x02, the unit type of a
    // 0x03/0x05 entry. The byte is found as the one byte two writes that differ only in it differ in.
    let head = TcpMessage::EquipItemVisualMulticast(player.equipment_visual(EquipmentType::Head));
    let feet = TcpMessage::EquipItemVisualMulticast(player.equipment_visual(EquipmentType::Feet));
    let slot = (0..=u8::MAX)
        .find(|v| EquipmentType::try_from(*v).is_err())
        .unwrap();
    refused_with_invalid_byte(&head, &feet, slot);
    let entry = player.remote_full_entry().unwrap();
    let mut npc = entry.clone();
    npc.character.unit_type = UnitType::UnitNpc;
    let unit_type = (0..=u8::MAX)
        .find(|v| UnitType::try_from(*v).is_err())
        .unwrap();
    refused_with_invalid_byte(
        &TcpMessage::ActorSpawnFullList(ActorSpawnFullList {
            entries: vec![entry],
        }),
        &TcpMessage::ActorSpawnFullList(ActorSpawnFullList { entries: vec![npc] }),
        unit_type,
    );
}

/// `a` and `b` are written with one differing byte; `a` with `invalid` there must be refused.
fn refused_with_invalid_byte(a: &TcpMessage, b: &TcpMessage, invalid: u8) {
    let (mut x, mut y) = (Vec::new(), Vec::new());
    a.encode(&mut x).unwrap();
    b.encode(&mut y).unwrap();
    assert_eq!(x.len(), y.len());
    let differing: Vec<usize> = (0..x.len()).filter(|&i| x[i] != y[i]).collect();
    assert_eq!(differing.len(), 1, "{differing:?}");
    x[differing[0]] = invalid;
    assert!(decode_tcp(Dir::S2C, &x).is_err(), "value {invalid} refused");
}

// ------------------------------------------------------------------------------------------------
// The answers for level NPCs follow the requester's UDP channels (review I-1)
// ------------------------------------------------------------------------------------------------

/// The viewer of the UDP harness with both NPCs seeded, after its first interest update (the NPC
/// 30 m away is open, the one 200 m away is not); its violation counters on a local recorder.
async fn npc_harness() -> (remote::Harness, PrometheusHandle) {
    let recorder = PrometheusBuilder::new().build_recorder();
    let metrics = recorder.handle();
    // The placed form of the level's NPCs (client build 2026-12-04), whose actor ids the requests name.
    let mut h = remote::Harness::with_placed_npcs_recorded(
        remote::seeded_level_setup(),
        &remote::tuning(128, 0),
        &recorder,
    )
    .await;
    h.update();
    drain(&mut h.tcp).await;
    (h, metrics)
}

/// The 0x03/0x05 list of an answer with only NPC entries; the empty 0x03/0x06 list follows it, as
/// after every official answer that names no player (452 of 452 in
/// `phase3-official-20261212-173003`).
fn npc_answer(got: &[TcpMessage]) -> &ActorSpawnFullList {
    match got {
        [
            TcpMessage::ActorSpawnFullList(list),
            TcpMessage::ActorSpawnCompactRemoteList(ActorSpawnCompactRemoteList { entries }),
        ] if entries.is_empty() => list,
        other => panic!("a 0x03/0x05 list and an empty 0x03/0x06 expected: {other:?}"),
    }
}

/// Review I-1: a placed NPC's channel stays open when the NPC leaves the viewer's view (Task 19),
/// so the client keeps the actor and its request for it is answered.
#[tokio::test]
async fn an_opened_npc_out_of_view_is_still_answered() {
    let (mut h, metrics) = npc_harness().await;
    let viewer = h.viewer;
    h.move_to(viewer, remote::VIEWER + Vec3::X * 19_000.0);
    h.update();
    drain(&mut h.tcp).await;
    h.send_tcp(request(&[remote::NEAR_NPC_ID]));
    let got = receive(&mut h.tcp, 2).await;
    let list = npc_answer(&got);
    let entry = &list.entries[..];
    assert_eq!(entry.len(), 1);
    assert_eq!(
        (
            entry[0].selector,
            entry[0].actor_id,
            entry[0].character.unit_type
        ),
        (1, remote::NEAR_NPC_ID, UnitType::UnitNpc)
    );
    assert_eq!(violations(&metrics, "unexpected_message"), 0.0);
}

/// Review I-1: an interest-managed NPC the connection never opened gets no entry and one Low
/// violation, however often it is asked for.
#[tokio::test]
async fn a_never_opened_npc_is_refused_once() {
    let (mut h, metrics) = npc_harness().await;
    for _ in 0..3 {
        h.send_tcp(request(&[remote::FAR_NPC_ID]));
    }
    h.send_tcp(TcpMessage::PingKeepalive(PingKeepalive { qpc_ticks: 5 }));
    let got = drain(&mut h.tcp).await;
    assert!(
        matches!(&got[..], [TcpMessage::Pong(_)]),
        "no answer, only the pong: {got:?}"
    );
    assert_eq!(violations(&metrics, "unexpected_message"), 1.0);
}

/// Review M-4: a request that interleaves players and an NPC is answered in request order: the
/// full list with every entry, then the compact list with the players only, in the same order.
#[tokio::test]
async fn a_mixed_request_keeps_the_request_order_in_both_lists() {
    let (mut h, metrics) = npc_harness().await;
    let (a, _) = h.subject(remote::VIEWER + Vec3::Y * 1000.0);
    let (b, _) = h.subject(remote::VIEWER - Vec3::Y * 1000.0);
    h.update();
    drain(&mut h.tcp).await;
    let id = |h: &remote::Harness, p: PlayerId| h.instance.player(p).unwrap().player.actor_id.get();
    let (ida, idb) = (id(&h, a), id(&h, b));
    h.send_tcp(request(&[idb, remote::NEAR_NPC_ID, ida]));
    let got = receive(&mut h.tcp, 2).await;
    let entry = |p: PlayerId| {
        h.instance
            .player(p)
            .unwrap()
            .player
            .remote_full_entry()
            .unwrap()
    };
    let identity = |p: PlayerId| {
        h.instance
            .player(p)
            .unwrap()
            .player
            .remote_spawn_entry()
            .unwrap()
    };
    let [
        TcpMessage::ActorSpawnFullList(full),
        TcpMessage::ActorSpawnCompactRemoteList(compact),
    ] = &got[..]
    else {
        panic!("{got:?}");
    };
    let ids: Vec<u64> = full.entries.iter().map(|e| e.actor_id).collect();
    assert_eq!(ids, [idb, remote::NEAR_NPC_ID, ida]);
    assert_eq!(full.entries[0], entry(b));
    assert_eq!(full.entries[1].selector, 1, "the NPC");
    assert_eq!(full.entries[2], entry(a));
    assert_eq!(compact.entries, [identity(b), identity(a)]);
    assert_eq!(violations(&metrics, "unexpected_message"), 0.0);
}

// ------------------------------------------------------------------------------------------------
// c2s 0x03/0x0a pushes no spawn set (P9-068, G-P1-31)
// ------------------------------------------------------------------------------------------------

/// The viewer's c2s 0x03/0x0a `actor_self_setup_complete`.
fn setup_complete(h: &remote::Harness) -> TcpMessage {
    TcpMessage::ActorSelfSetupComplete(ActorSelfSetupComplete {
        selector: 0,
        actor_id: h.instance.player(h.viewer).unwrap().player.actor_id.get(),
    })
}

/// P9-068 / G-P1-31: c2s 0x03/0x0a is answered with the viewer's stat snapshot s2c 0x13/0x02 only,
/// never with a spawn set, although a player is in view and a level NPC's channel is open. The
/// official server does the same: in each of the nine decoded official zone TCP streams the client
/// sends one 0x03/0x0a and its first c2s 0x03/0x05 only after it, and every s2c 0x03/0x06 answers
/// one c2s 0x03/0x05 (365/365, 56/56, 55/55, 41/41, 36/36, 25/25, 18/18, 12/12, 3/3), so no spawn list
/// is pushed at 0x03/0x0a (`docs/phase-9/p9-068-setup-complete-recordings.md`). The client then asks
/// for the actors its UDP channels named, and that request is answered (the actors exist: no
/// vacuous pass).
// covers: tcp:0x03:actor_self_setup_complete
#[tokio::test]
async fn setup_complete_pushes_no_spawn_set_and_the_client_asks_for_it() {
    let (mut h, metrics) = npc_harness().await;
    let (subject, _) = h.subject(remote::VIEWER + Vec3::X * 1000.0);
    h.update();
    drain(&mut h.tcp).await;
    assert!(
        h.instance
            .player(h.viewer)
            .unwrap()
            .visible()
            .contains(UnitRef::Player(subject)),
        "the subject is in view"
    );
    let snapshot = h
        .instance
        .player(h.viewer)
        .unwrap()
        .player
        .ability_values()
        .unwrap();
    h.send_tcp(setup_complete(&h));
    let got = receive(&mut h.tcp, 1).await;
    assert_eq!(got, [TcpMessage::CharStateAttrDelta(snapshot)]);
    // The spawn records come as the answer to the client's own request, after 0x03/0x0a.
    let id = h.instance.player(subject).unwrap().player.actor_id.get();
    h.send_tcp(request(&[id, remote::NEAR_NPC_ID]));
    let got = receive(&mut h.tcp, 2).await;
    let [
        TcpMessage::ActorSpawnFullList(full),
        TcpMessage::ActorSpawnCompactRemoteList(compact),
    ] = &got[..]
    else {
        panic!("{got:?}");
    };
    let ids: Vec<u64> = full.entries.iter().map(|e| e.actor_id).collect();
    assert_eq!(ids, [id, remote::NEAR_NPC_ID]);
    assert_eq!(compact.entries.len(), 1);
    assert_eq!(violations(&metrics, "unexpected_message"), 0.0);
}

/// A repeated c2s 0x03/0x0a (the official client sends one per connection) amplifies nothing: each
/// is answered with one 0x13/0x02 of a fixed size, never with a spawn set, the ratio of the ping's
/// echo; the connection's inbound rate limit bounds how many arrive.
#[tokio::test]
async fn a_repeated_setup_complete_is_answered_one_to_one_without_a_spawn_set() {
    let (mut h, metrics) = npc_harness().await;
    h.subject(remote::VIEWER + Vec3::Y * 1000.0);
    h.update();
    drain(&mut h.tcp).await;
    for _ in 0..3 {
        h.send_tcp(setup_complete(&h));
    }
    let got = receive(&mut h.tcp, 3).await;
    assert_eq!(got.len(), 3, "{got:?}");
    assert!(
        got.iter()
            .all(|m| matches!(m, TcpMessage::CharStateAttrDelta(_))),
        "{got:?}"
    );
    assert_eq!(violations(&metrics, "unexpected_message"), 0.0);
}

/// A 0x03/0x0a that names another actor than the viewer's own is not answered and is one Low
/// violation (decode never trusts the client).
#[tokio::test]
async fn a_setup_complete_for_another_actor_is_not_answered() {
    let (mut h, metrics) = npc_harness().await;
    h.send_tcp(TcpMessage::ActorSelfSetupComplete(ActorSelfSetupComplete {
        selector: 0,
        actor_id: remote::NEAR_NPC_ID,
    }));
    h.send_tcp(TcpMessage::PingKeepalive(PingKeepalive { qpc_ticks: 5 }));
    let got = drain(&mut h.tcp).await;
    assert!(
        matches!(&got[..], [TcpMessage::Pong(_)]),
        "no answer, only the pong: {got:?}"
    );
    assert_eq!(violations(&metrics, "unexpected_message"), 1.0);
}

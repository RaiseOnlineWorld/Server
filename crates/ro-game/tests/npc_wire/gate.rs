//! CW-DOOR (K390 (3)): a castle gate is a body of its spawn point whose actor is the door the level places
//! (`BP_CastleDefenseWarInteractableDoor_C_1` …): the body replicates on that door, opened by its path without spawn
//! information, with the door's class and its open state `DoorStatus`, so no second body stands beside it. The holder's
//! clan opens and closes it; destroyed gates come back closed when the crystal falls.

use std::sync::Arc;

use ro_game::event::castle_war::gates::GateRefusal;
use ro_game::event::castle_war::war::{CastleWarView, WarStatus};
use ro_game::event::message::EventInput;
use ro_game::instance::InstanceInput;
use ro_protocol::enums::ECastleDefenseWarStatement;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::udp::BpCastleDefenseWarInteractableDoorCRep;
use ro_protocol::ue::ObjectRef;
use ro_util::ClanId;

use super::*;

const GATE: &str = "BP_CastleDefenseWarInteractableDoor_C_1";
const CRYSTAL: &str = "BP_CastleDefenseWarCrystal_C_1";
const WOLVES: ClanId = ClanId(41);

/// A spawn point of `class` named `name` (the placed actor's name), 10 m from the viewer's start.
fn pawn_point(name: &str, class: SpawnerClass, offset: f32) -> SpawnPointDef {
    SpawnPointDef {
        id: SpawnPointId {
            level_path: common::DORION_LEVEL.to_owned(),
            slot_object_name: name.to_owned(),
        },
        class,
        ..slot_at(1, VIEWER + Vec3::X * offset)
    }
}

/// The level with the castle's gate and crystal.
fn castle() -> ContentBuilder {
    content_with(pawn_point(GATE, SpawnerClass::CastleWarDoor, 1000.0)).spawn_point(pawn_point(
        CRYSTAL,
        SpawnerClass::CastleWarCrystal,
        1500.0,
    ))
}

/// The body spawned at the point named `name`.
fn body(w: &Wire, name: &str) -> (NpcKey, Npc) {
    w.npcs()
        .into_iter()
        .find(|(_, npc)| npc.spawn.point.slot_object_name == name)
        .unwrap()
}

/// The index in `delivered` of the open of `guid`.
fn open_of(w: &Wire, guid: NetGuid) -> usize {
    let opens: Vec<usize> =
        w.h.client
            .delivered
            .iter()
            .enumerate()
            .filter(|(_, d)| d.open && new_actor(d).actor == guid)
            .map(|(i, _)| i)
            .collect();
    assert_eq!(opens.len(), 1, "one open");
    opens[0]
}

/// The new actor and property tape of a gate's open.
fn gate_open(
    d: &Delivered,
) -> (
    NewActor,
    FieldUpdates<BpCastleDefenseWarInteractableDoorCRep>,
) {
    let mut r = d.data.reader();
    let actor = read_new_actor(&mut r, true, &mut AnyRefs).unwrap();
    let header = read_content_block_header(&mut r, true, &mut AnyRefs).unwrap();
    assert_eq!(header.object, ContentObject::Actor);
    let payload = take(&mut r, header.payload_bits);
    let tape =
        BpCastleDefenseWarInteractableDoorCRep::read_props(&mut payload.reader(), &mut AnyRefs)
            .unwrap();
    (actor, tape)
}

/// The `DoorStatus` values of the gate's updates on `channel` after delivered index `from`.
fn door_updates(w: &Wire, channel: u32, from: usize) -> Vec<Option<bool>> {
    w.h.client.delivered[from + 1..]
        .iter()
        .filter(|d| d.channel == channel && !d.open && !d.data.is_empty())
        .filter_map(|d| {
            let mut r = d.data.reader();
            let header = read_content_block_header(&mut r, true, &mut AnyRefs).ok()?;
            let payload = take(&mut r, header.payload_bits);
            BpCastleDefenseWarInteractableDoorCRep::read_props(&mut payload.reader(), &mut AnyRefs)
                .ok()
        })
        .map(|tape| tape.values.door_status.value().copied())
        .collect()
}

/// The war running in the harness's zone and level, `holder` holding the castle; the viewer is a member of [`WOLVES`].
fn war(w: &mut Wire, holder: Option<ClanId>) {
    let viewer = w.h.viewer;
    w.h.instance.player_mut(viewer).unwrap().clan = Some(Arc::new(ro_game::social::ClanTag {
        id: WOLVES,
        name: "Wolves".to_owned(),
        authority: ro_db::clan::ClanAuthority::Leader,
        grade: 1,
        cape: None,
        alliance: None,
        bonuses: Vec::new(),
    }));
    let view = CastleWarView {
        status: WarStatus {
            statement: ECastleDefenseWarStatement::Running,
            next_change: None,
            holder,
        },
        owner_clan_name: String::new(),
        zone: Some(ZoneId(common::DORION)),
        level_path: Some(common::DORION_LEVEL.to_owned()),
        holder_alliance: None,
    };
    w.h.input(InstanceInput::Event(EventInput::CastleWar(Some(view))));
}

/// The viewer presses F at the lever of the door `guid`: the controller's `ServerRecvObjeTrigger(TriggerActor = door)`
/// (P11-100, RE 2e2d35b8d), then an acknowledged tick.
fn press(w: &mut Wire, guid: NetGuid) {
    let rpc = pc::ServerRecvObjeTriggerParams {
        trigger_actor: Some(ObjectRef::new(guid.0)),
    };
    let channel = w.h.pc_channel();
    let call = ue_client::call(&rpc, &udp::MMO_PLAYER_CONTROLLER_C);
    let bunch = w.h.client.actor_calls(channel, true, &[call]);
    w.h.send(&[bunch]);
    w.h.ack();
}

/// The gate's body has the placed door's static NetGUID, named as the level places it, and its open carries no spawn
/// information, the door's class with its HP and `DoorStatus` closed; no spawned `BP_NPC_Base_C` stands for it.
/// Vacuum guard: the crystal, a spawned body, opens with its spawn information.
#[tokio::test]
async fn a_castle_gate_is_its_placed_door_opened_by_its_path() {
    let w = Wire::new_from(castle(), 0).await;
    let (_, gate) = body(&w, GATE);
    assert!(gate.net.gate.is_some());
    assert!(gate.net.net_guid.is_static(), "{:?}", gate.net.net_guid);
    assert_eq!(name_of(&w.h, gate.net.net_guid).as_deref(), Some(GATE));
    let (actor, tape) = gate_open(&w.h.client.delivered[open_of(&w, gate.net.net_guid)]);
    assert_eq!(actor.spawn, None, "opened by its path");
    assert_eq!(tape.values.door_status.value(), Some(&false));
    assert_eq!(tape.values.hp.value(), Some(&MAX_HEALTH));
    assert_eq!(tape.values.role.value(), Some(&ENetRole::RoleAuthority));
    let (_, crystal) = body(&w, CRYSTAL);
    assert!(crystal.net.gate.is_none());
    let crystal_open = new_actor(&w.h.client.delivered[open_of(&w, crystal.net.net_guid)]);
    assert!(crystal_open.spawn.is_some(), "vacuum guard: a spawned body");
}

/// PN 10.0.0 item 19: the holder's clan opens and closes a gate, and the door tells the client (`DoorStatus`); another
/// clan is refused and nothing changes. Vacuum guard: no update before the toggle.
#[tokio::test]
async fn the_holder_opens_and_closes_a_gate_and_the_door_tells_the_client() {
    let mut w = Wire::new_from(castle(), 0).await;
    war(&mut w, Some(WOLVES));
    w.update();
    let (key, gate) = body(&w, GATE);
    let open = open_of(&w, gate.net.net_guid);
    let channel = w.h.client.delivered[open].channel;
    assert_eq!(
        door_updates(&w, channel, open),
        Vec::<Option<bool>>::new(),
        "vacuum guard"
    );
    assert_eq!(
        w.h.instance.toggle_castle_gate(key, Some(ClanId(42))),
        Err(GateRefusal::NotTheHolder)
    );
    assert_eq!(w.h.instance.toggle_castle_gate(key, Some(WOLVES)), Ok(true));
    w.update();
    assert_eq!(
        w.h.instance.toggle_castle_gate(key, Some(WOLVES)),
        Ok(false)
    );
    w.update();
    let crystal = body(&w, CRYSTAL).0;
    assert_eq!(
        w.h.instance.toggle_castle_gate(crystal, Some(WOLVES)),
        Err(GateRefusal::NoGate)
    );
    assert_eq!(door_updates(&w, channel, open), [Some(true), Some(false)]);
}

/// When the crystal falls, a destroyed gate comes back with its full HP, and every gate is closed for the new holder.
/// Vacuum guard: the gate was open and dead before.
#[tokio::test]
async fn destroyed_gates_come_back_closed_when_the_crystal_falls() {
    let mut w = Wire::new_from(castle(), 0).await;
    war(&mut w, Some(WOLVES));
    let (gate, _) = body(&w, GATE);
    let (crystal, _) = body(&w, CRYSTAL);
    assert_eq!(
        w.h.instance.toggle_castle_gate(gate, Some(WOLVES)),
        Ok(true)
    );
    w.kill(gate);
    assert!(
        !matches!(w.npc(gate).life, NpcLife::Alive),
        "vacuum guard: destroyed"
    );
    assert_eq!(
        w.h.instance.toggle_castle_gate(gate, Some(WOLVES)),
        Err(GateRefusal::Destroyed)
    );
    let viewer = w.h.viewer;
    w.h.instance.apply(&mut vec![Effect::Kill {
        unit: UnitRef::Npc(crystal),
        killer: Some(UnitRef::Player(viewer)),
    }]);
    let back = w.npc(gate);
    assert!(matches!(back.life, NpcLife::Alive));
    assert_eq!(back.unit.health, MAX_HEALTH);
    assert_eq!(back.net.gate.map(|g| g.is_open), Some(false));
}

/// The castle war's level: an event level of the harness's zone beside its default level (K399 (1): zone 5000).
const CASTLE_LEVEL: &str = "/Game/Maps/CastleDefenceWar/L_CastleDefenceWar";

/// A room on an event level (K399 (1): the castle war's room of zone 5000 on `L_CastleDefenceWar`, whose default level
/// is Narungard) spawns the pawns of its own level: the gate stands at its point. Vacuum guard: an instance of the same
/// zone on its default level spawns nothing of the castle's level.
#[tokio::test]
async fn a_room_on_an_event_level_spawns_the_pawns_of_its_level() {
    let gate = SpawnPointDef {
        id: SpawnPointId {
            level_path: CASTLE_LEVEL.to_owned(),
            slot_object_name: GATE.to_owned(),
        },
        ..pawn_point(GATE, SpawnerClass::CastleWarDoor, 1000.0)
    };
    let build = || {
        content_with(gate.clone())
            .zone_level(ro_content::ZoneLevel {
                zone_id: ZoneId(common::DORION),
                level_path: CASTLE_LEVEL.to_owned(),
                map_name: None,
                level_selection: ro_content::LevelSelection::Event,
                is_default: false,
                landing_level_number: None,
                row_status: ValueStatus::Guessed,
            })
            .build()
            .unwrap()
    };
    for (on_castle, spawned) in [(false, 0), (true, 1)] {
        let content = build();
        let setup = if on_castle {
            ZoneSetup::for_level(
                &content,
                ZoneId(common::DORION),
                CASTLE_LEVEL,
                1,
                None,
                PLACED_IDS,
                SPAWNED_IDS,
            )
        } else {
            ZoneSetup::from_content(
                &content,
                ZoneId(common::DORION),
                1,
                None,
                PLACED_IDS,
                SPAWNED_IDS,
            )
        }
        .unwrap();
        let mut h = Harness::with_content(setup, &tuning(128, 0), content).await;
        h.instance.populate_zone_npcs(NpcConfig {
            max_per_instance: NonZeroU32::new(2000).unwrap(),
        });
        h.clock.advance(FIRST_DELAY);
        h.update();
        let names: Vec<String> = h
            .instance
            .npcs()
            .iter()
            .map(|(_, npc)| npc.spawn.point.slot_object_name.clone())
            .collect();
        assert_eq!(
            names.len(),
            spawned,
            "on the castle's level: {on_castle}, {names:?}"
        );
        if on_castle {
            assert_eq!(names, [GATE]);
        }
    }
}

/// K394, level export v10: a Five Clan crystal's point (`ATeam_Kristal_C`) spawns its body like the castle war's crystal,
/// a spawned actor (its class net cache is not read yet). Vacuum guard: a point of a class with rules of its own (an
/// hour-window boss, Phase 7; since K415 (10) a portal and since BATCH21-M a guard tower stand with their level and are
/// no longer such) spawns nothing.
#[tokio::test]
async fn a_five_clan_crystal_point_spawns_its_body() {
    for (class, spawned) in [
        (SpawnerClass::BossHourWindow, 0),
        (SpawnerClass::FiveClanCrystal, 1),
    ] {
        let w = Wire::new_from(
            content_with(pawn_point("ATeam_Kristal_C_1", class, 1000.0)),
            0,
        )
        .await;
        let npcs = w.npcs();
        assert_eq!(npcs.len(), spawned, "{class:?}");
        for (_, npc) in npcs {
            assert!(npc.net.gate.is_none());
            assert!(npc.net.net_guid.is_dynamic(), "a spawned actor");
        }
    }
}

/// P11-100 (RE 2e2d35b8d): the lever's F arrives as `ServerRecvObjeTrigger` naming the door; a member of the holder's
/// clan within reach opens the gate, and the door tells the client. Vacuum guard: no update before the press.
#[tokio::test]
async fn the_holders_lever_press_opens_the_gate() {
    let mut w = Wire::new_from(castle(), 0).await;
    war(&mut w, Some(WOLVES));
    w.update();
    let (_, gate) = body(&w, GATE);
    let open = open_of(&w, gate.net.net_guid);
    let channel = w.h.client.delivered[open].channel;
    assert_eq!(
        door_updates(&w, channel, open),
        Vec::<Option<bool>>::new(),
        "vacuum guard"
    );
    press(&mut w, gate.net.net_guid);
    w.update();
    assert_eq!(door_updates(&w, channel, open), [Some(true)]);
}

/// Every other press is refused and changes nothing: another clan's at the gate, and the holder's at the crystal.
#[tokio::test]
async fn a_press_of_another_clan_or_at_another_actor_changes_nothing() {
    for (holder, target) in [(ClanId(42), GATE), (WOLVES, CRYSTAL)] {
        let mut w = Wire::new_from(castle(), 0).await;
        war(&mut w, Some(holder));
        w.update();
        let (key, gate) = body(&w, GATE);
        let open = open_of(&w, gate.net.net_guid);
        let channel = w.h.client.delivered[open].channel;
        let guid = body(&w, target).1.net.net_guid;
        press(&mut w, guid);
        w.update();
        assert_eq!(
            door_updates(&w, channel, open),
            Vec::<Option<bool>>::new(),
            "{target}"
        );
        let is_open =
            w.h.instance
                .npcs()
                .get(key)
                .unwrap()
                .net
                .gate
                .as_ref()
                .unwrap()
                .is_open;
        assert!(!is_open, "{target}");
    }
}

/// Without a running war the press is refused too.
#[tokio::test]
async fn a_lever_press_without_a_war_changes_nothing() {
    let mut w = Wire::new_from(castle(), 0).await;
    w.update();
    let (key, gate) = body(&w, GATE);
    press(&mut w, gate.net.net_guid);
    w.update();
    let is_open =
        w.h.instance
            .npcs()
            .get(key)
            .unwrap()
            .net
            .gate
            .as_ref()
            .unwrap()
            .is_open;
    assert!(!is_open);
}

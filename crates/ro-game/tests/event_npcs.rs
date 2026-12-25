//! Event NPCs (Phase 5 Task 15a, K219 (4)): an NPC the client's level file does not have, from an operator row
//! of `content.spawn_point`. Switched off it is nowhere: not in the zone, not on the wire, and no request can
//! name it. Switched on it is an `NPC_C` like every other town NPC, opened as a dynamic actor, and the NPC gate
//! serves it by its NetGUID. The rows themselves, and which quests the two NPCs of Dorion offer, are tested with
//! the imported content (`ro-content::phase5_quests_real`), the import that keeps the rows in
//! `ro-import::level_spawner`. No event NPC was captured, so there is no byte golden: the records are read back
//! from the client's end.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

mod common;
#[path = "common/remote.rs"]
mod remote;
#[path = "common/ue_client.rs"]
mod ue_client;
#[path = "common/zone_join.rs"]
mod zone_join;

use std::sync::Arc;

use glam::Vec3;
use remote::{Harness, NPC_IDS, VIEWER, new_actor, tuning};
use ro_content::quest::{QuestRegistration, RegistrationType, ZoneBase};
use ro_content::test_support::kill_quest;
use ro_content::{
    Content, NpcInitSeed, NpcTemplate, Placement, RawBoxLife, Rotation, SpawnGroupRef,
    SpawnPointDef, SpawnPointId, SpawnerClass, ValueStatus,
};
use ro_game::instance::ActorIdRange;
use ro_game::zone::world_actors::ZoneSetup;
use ro_net_ue::NetGuid;
use ro_net_ue::replication::{NewActor, read_content_block_header, read_new_actor};
use ro_protocol::enums::{EChannelCloseReason, PlayerResHpType};
use ro_protocol::rep::{FieldUpdates, ReplicatedClass};
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::tcp::{ActorListRequest, ActorListRequestEntries};
use ro_protocol::udp::{self, NpcCRep};
use ro_protocol::ue::ObjectRef;
use ro_protocol::{FString, TcpMessage};
use ro_util::{NpcId, QuestId, ZoneId};
use ue_client::{AnyRefs, Item, call, decode, items, take};

const RAMAZAN: NpcId = NpcId(8325);
const NAME: &str = "EventNpc_Ramazan";
const QUEST: QuestId = QuestId(272);
const WOLF: NpcId = NpcId(70_033);
/// Half the height of the capsule of the template.
const HALF_HEIGHT: f32 = 90.0;
/// 5 m from the viewer.
const FEET: Vec3 = Vec3::new(VIEWER.x + 500.0, VIEWER.y, VIEWER.z - HALF_HEIGHT);

fn template(npc_id: NpcId) -> NpcTemplate {
    NpcTemplate {
        npc_id,
        name: format!("NPC {}", npc_id.0),
        actor_class_path: String::new(),
        skeletal_mesh_path: String::new(),
        animation_instance_path: String::new(),
        capsule_height_cm: 120.0,
        capsule_radius_cm: 60.0,
        pawn_capsule_height_cm: HALF_HEIGHT,
        pawn_capsule_radius_cm: 40.0,
        scale_x: 1.0,
        scale_y: 1.0,
        scale_z: 1.0,
        family_type: 0,
        npc_title: 0,
        is_target_select_disabled: false,
        box_life: RawBoxLife(0.0),
    }
}

/// The operator row of the NPC.
fn point(is_enabled: bool) -> SpawnPointDef {
    SpawnPointDef {
        id: SpawnPointId {
            level_path: common::DORION_LEVEL.to_owned(),
            slot_object_name: NAME.to_owned(),
        },
        class: SpawnerClass::Operator,
        group: SpawnGroupRef {
            code: "L_Dorion/event_npc".to_owned(),
            is_enabled: true,
            is_level_group: true,
        },
        placement: Placement {
            location_cm: FEET,
            rotation: Rotation {
                pitch_deg: 0.0,
                yaw_deg: 90.0,
                roll_deg: 0.0,
            },
        },
        radius_cm: 0.0,
        is_enabled,
        is_map_npc: false,
        is_dungeon: false,
        entries: Vec::new(),
        untimed_entries: vec![RAMAZAN],
        locations: Vec::new(),
    }
}

/// Dorion with the NPC's row, and a quest that only it offers.
fn content(is_enabled: bool) -> Content {
    common::content_builder(common::dorion())
        .with_premiums()
        .npc(template(RAMAZAN))
        .npc(template(WOLF))
        .npc_init_seed(NpcInitSeed {
            npc_id: RAMAZAN,
            name: "[Quest] Ramazan".to_owned(),
            npc_type: 0,
            selling_group: 0,
            level: 70,
            title: 0,
            box_drop_type: 0,
            maximum_health: 100_000,
            maximum_mana: Some(2000),
            status: ValueStatus::Guessed,
        })
        .spawn_point(point(is_enabled))
        .quest(kill_quest(QUEST.0, "Test/Feast", WOLF, 1))
        .quest_registration(QuestRegistration {
            id: 1,
            quest: QUEST,
            kind: RegistrationType::Start,
            npc: Some(RAMAZAN),
            zone: ZoneBase(common::DORION),
            is_every_server: true,
            is_enabled: true,
        })
        .build()
        .unwrap()
}

fn setup(content: &Content) -> ZoneSetup {
    let spawned = ActorIdRange {
        first: 1_000_000,
        last: 1_000_999,
    };
    let zone = ZoneId(common::DORION);
    ZoneSetup::from_content(content, zone, 1, None, NPC_IDS, spawned).unwrap()
}

/// The viewer, joined, after the first interest updates.
async fn town(is_enabled: bool) -> Harness {
    let content = Arc::new(content(is_enabled));
    let setup = setup(&content);
    let mut h = Harness::new_using(setup, &tuning(128, 0), None, move |deps| {
        deps.session.content = content;
    })
    .await;
    h.update();
    h
}

type Tape = FieldUpdates<NpcCRep>;

/// Every open of an actor whose archetype is the default object of `NPC_C`: its index in the delivered
/// bunches, the new actor and its properties.
fn opens(h: &Harness) -> Vec<(usize, NewActor, Tape)> {
    let zone = h.instance.zone().unwrap();
    let is_npc = |archetype: NetGuid| {
        zone.netguids()
            .lookup(archetype)
            .and_then(|object| object.path.as_ref())
            .is_some_and(|path| path.name.to_text().unwrap() == "Default__NPC_C")
    };
    let delivered = h.client.delivered.iter().enumerate();
    delivered
        .filter(|(_, d)| d.open)
        .filter(|(_, d)| {
            new_actor(d)
                .spawn
                .is_some_and(|spawn| is_npc(spawn.archetype))
        })
        .map(|(index, d)| {
            let mut r = d.data.reader();
            let actor = read_new_actor(&mut r, true, &mut AnyRefs).unwrap();
            let header = read_content_block_header(&mut r, true, &mut AnyRefs).unwrap();
            let payload = take(&mut r, header.payload_bits);
            let tape = NpcCRep::read_props(&mut payload.reader(), &mut AnyRefs).unwrap();
            (index, actor, tape)
        })
        .collect()
}

/// The NPC as the client names it: the actor it was sent.
fn reference(h: &Harness) -> ObjectRef {
    let opens = opens(h);
    let [(_, actor, _)] = opens.as_slice() else {
        panic!("{} opens of the event NPC", opens.len());
    };
    ObjectRef::new(actor.actor.0)
}

fn accept(h: &mut Harness, npc: ObjectRef) -> bool {
    let quest = h.instance.content().quests.quest(QUEST).unwrap();
    let (package, object) = quest.asset_path.rsplit_once('.').unwrap();
    let inside = |outer, name| ObjectRef {
        net_guid: ObjectRef::DEFAULT_GUID,
        export: Some(Box::new(ro_protocol::ue::ObjectExport {
            flags: ObjectRef::HAS_PATH,
            path: Some(ro_protocol::ue::ObjectPath {
                outer,
                name: FString::new(name),
                network_checksum: None,
            }),
        })),
    };
    let params = pawn::AcceptQuestParams {
        quest: Some(inside(inside(ObjectRef::new(0), package), object)),
        quest_npc: Some(npc),
    };
    let channel = h.pawn_channel();
    let call = call(&params, &udp::MODULAR_PLAYER_CHARACTER_C);
    let bunch = h.client.actor_calls(channel, true, &[call]);
    h.send(&[bunch]);
    let player = &h.instance.player(h.viewer).unwrap().player;
    player.quests.get(QUEST).is_some()
}

/// The `InitNpcClinet` answers to a request for `npc`.
fn init(h: &mut Harness, npc: ObjectRef) -> Vec<pc::InitNpcClinetParams> {
    let from = h.client.delivered.len();
    let params = pc::ServerGetNpcClinetParams { npc: Some(npc) };
    let call = call(&params, &udp::MMO_PLAYER_CONTROLLER_C);
    let channel = h.pc_channel();
    let bunch = h.client.actor_calls(channel, true, &[call]);
    h.send(&[bunch]);
    h.ack();
    h.client.delivered[from..]
        .iter()
        .filter(|d| d.channel == channel)
        .flat_map(|d| items(d, &udp::MMO_PLAYER_CONTROLLER_C))
        .filter_map(|item| match item {
            Item::Rpc("InitNpcClinet", params) => Some(decode(&params)),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn an_event_npc_is_off_and_not_visible() {
    let content = content(false);
    assert_eq!(
        content.spawns.for_level(common::DORION_LEVEL).len(),
        1,
        "vacuum guard: its row is there"
    );
    assert!(setup(&content).level_actors.is_empty());
    let mut h = town(false).await;
    for _ in 0..5 {
        h.update();
    }
    assert_eq!(h.instance.npcs().iter().count(), 0);
    assert!(opens(&h).is_empty());
    // Whatever a client names, nobody offers the quest.
    // 1 is the NetGUID that stands for a path.
    for guid in (0..200).filter(|guid| *guid != ObjectRef::DEFAULT_GUID) {
        assert!(!accept(&mut h, ObjectRef::new(guid)), "{guid}");
    }
}

/// Of the row, its group and the group's zone each one switches it off, and a monster's entry is no NPC.
#[test]
fn every_switch_must_be_on() {
    let stands = |change: &dyn Fn(&mut SpawnPointDef)| {
        let mut row = point(true);
        change(&mut row);
        let table = ro_content::SpawnTable::new([row]);
        table.event_npcs(common::DORION_LEVEL).count() == 1
    };
    assert!(stands(&|_| {}), "vacuum guard");
    assert!(!stands(&|row| row.is_enabled = false));
    assert!(!stands(&|row| row.group.is_enabled = false));
    assert!(!stands(&|row| row.group.is_level_group = false));
    assert!(!stands(&|row| row.class = SpawnerClass::FieldSlot));
    assert!(!stands(&|row| row.untimed_entries.clear()));
}

#[tokio::test]
async fn an_enabled_event_npc_stands_there() {
    let h = town(true).await;
    let zone = h.instance.zone().unwrap();
    let placed: Vec<_> = zone
        .placed_level_actors()
        .map(|(index, class, at)| (zone.level_actor_name(index).unwrap(), class, at))
        .collect();
    // Without ground data its feet are at the point; its location is the middle of its body.
    assert_eq!(
        placed,
        [(NAME, udp::NPC_C.name, FEET + Vec3::Z * HALF_HEIGHT)]
    );
    // It is no monster: nothing can fight it, and it never dies or comes back.
    assert_eq!(h.instance.npcs().iter().count(), 0);
}

#[tokio::test]
async fn an_event_npc_is_opened_as_npc_c_with_its_ssid() {
    let mut h = town(true).await;
    let opens_now = opens(&h);
    let [(_, actor, tape)] = opens_now.as_slice() else {
        panic!("{} opens", opens_now.len());
    };
    assert!(actor.actor.is_dynamic(), "the client has no such actor");
    let spawn = actor.spawn.as_ref().unwrap();
    assert!(spawn.location.is_some() && spawn.rotation.is_some());
    assert!(spawn.velocity.is_none() && spawn.scale.is_none());
    let rep = &tape.values;
    assert_eq!(rep.spawn_s_sid.value(), Some(&RAMAZAN.0));
    assert_eq!(rep.hp.value(), Some(&100_000));
    assert_eq!(rep.max_hp.value(), Some(&100_000));
    // Its two answers are those of every town NPC.
    let npc = reference(&h);
    let answers = init(&mut h, npc.clone());
    assert_eq!(answers.len(), 1);
    assert_eq!(answers[0].npc, Some(npc));
    let name = answers[0].npc_name.as_ref().unwrap().to_text().unwrap();
    assert_eq!(name, "[Quest] Ramazan");
    let id = u64::try_from(*rep.i_rep.value().unwrap()).unwrap();
    let before = h.tcp.drain().await;
    let is_list = |msg: &TcpMessage| matches!(msg, TcpMessage::ActorSpawnFullList(_));
    assert!(!before.iter().any(is_list), "nothing asked yet");
    h.send_tcp(TcpMessage::ActorListRequest(ActorListRequest {
        entries: vec![ActorListRequestEntries {
            cached_actor_ptr: 0x7ff6_0000_0000,
            actor_id: id,
        }],
    }));
    let answer = h.tcp.drain().await;
    let lists: Vec<_> = answer
        .iter()
        .filter_map(|msg| match msg {
            TcpMessage::ActorSpawnFullList(list) => Some(list),
            _ => None,
        })
        .collect();
    assert_eq!(lists.len(), 1);
    assert_eq!(lists[0].entries.len(), 1);
    assert_eq!(lists[0].entries[0].actor_id, id);
}

/// Out of view its channel closes, as a dynamic actor's does, and it opens again when the player is back.
#[tokio::test]
async fn an_event_npc_leaves_the_client_out_of_view() {
    let mut h = town(true).await;
    let (index, first, _) = opens(&h).remove(0);
    let channel = h.client.delivered[index].channel;
    let viewer = h.viewer;
    h.move_to(viewer, VIEWER - Vec3::X * 60_000.0);
    h.update();
    h.update();
    assert_eq!(
        h.closes_since(channel, index),
        [Some(EChannelCloseReason::Relevancy)]
    );
    h.move_to(viewer, VIEWER);
    h.update();
    h.update();
    let again = opens(&h);
    assert_eq!(again.len(), 2);
    assert_eq!(again[1].1.actor, first.actor, "the same NPC");
}

#[tokio::test]
async fn a_spawned_npc_passes_the_gate_by_distance_and_life() {
    let mut h = town(true).await;
    let npc = reference(&h);
    let viewer = h.viewer;
    // The range of an NPC is 11 m; the NPC stands 5 m away.
    h.move_to(viewer, VIEWER - Vec3::X * 700.0);
    assert!(!accept(&mut h, npc.clone()), "12 m away");
    h.move_to(viewer, VIEWER);
    // Dead as `Player::is_dead` reads it: by its posture.
    let posture = h.instance.player(viewer).unwrap().player.activity.posture;
    h.instance.player_mut(viewer).unwrap().activity.posture = PlayerResHpType::PlayerUserDead;
    assert!(!accept(&mut h, npc.clone()), "dead");
    h.instance.player_mut(viewer).unwrap().activity.posture = posture;
    assert!(accept(&mut h, npc), "vacuum guard");
}

#[tokio::test]
async fn an_enabled_event_npc_offers_its_quests() {
    let mut h = town(true).await;
    let npc = reference(&h);
    assert!(accept(&mut h, npc));
}

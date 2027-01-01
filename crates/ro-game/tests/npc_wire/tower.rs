//! Phase 11 BATCH21-M (RE 924a958e6): the client's `isGuardTower()` reads the NPC's `+0xF14`, which only
//! `InitNpcClinet` writes, from its third parameter `NpcType`. A guard tower's body sends its stat row's `npc_type`
//! (content 1041: 62) in the `InitNpcClinet` written on the viewer's controller right after the body's open; a monster
//! gets none, whatever its stat row holds.

use ro_content::GuardTower;
use ro_protocol::FString;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::ue::ObjectRef;

use super::*;

const TOWER: &str = "HumanKule14_31";
/// `npc_stat.npc_type` of the guard tower (content 1041, guessed: 62 or 63 make `isGuardTower()` true).
const GUARD_TOWER_TYPE: u8 = 62;

fn tower_id() -> SpawnPointId {
    SpawnPointId {
        level_path: common::DORION_LEVEL.to_owned(),
        slot_object_name: TOWER.to_owned(),
    }
}

/// A Karus guard tower 10 m from the viewer and a plain field slot of one monster beside it, both of [`MONSTER`],
/// whose stat row carries the tower's name and `npc_type`.
fn level() -> ContentBuilder {
    let tower = SpawnPointDef {
        id: tower_id(),
        class: SpawnerClass::Tower,
        is_map_npc: false,
        ..slot_at(1, VIEWER + Vec3::X * 1000.0)
    };
    content_with(tower)
        .spawn_point(slot_at(1, VIEWER + Vec3::Y * 1000.0))
        .guard_tower(
            tower_id(),
            GuardTower {
                nation: Nation::Karus,
                target_area_radius_cm: 2360.0,
            },
        )
        .npc_stat(NpcStat {
            name: Some(Stat {
                value: "Tower".to_owned(),
                status: ValueStatus::Observed,
            }),
            npc_type: Some(Stat {
                value: GUARD_TOWER_TYPE,
                status: ValueStatus::Guessed,
            }),
            ..stat()
        })
}

/// The body spawned at the point named `name`.
fn body(w: &Wire, name: &str) -> Npc {
    w.npcs()
        .into_iter()
        .find(|(_, npc)| npc.spawn.point.slot_object_name == name)
        .map(|(_, npc)| npc)
        .expect("a body at the point")
}

/// Every `InitNpcClinet` the viewer got, with its delivery index.
fn inits(w: &Wire) -> Vec<(usize, pc::InitNpcClinetParams)> {
    let channel = w.h.pc_channel();
    w.h.client
        .delivered
        .iter()
        .enumerate()
        .filter(|(_, d)| d.channel == channel && !d.open)
        .flat_map(|(i, d)| {
            crate::ue_client::items(d, &udp::MMO_PLAYER_CONTROLLER_C)
                .into_iter()
                .filter_map(move |item| match item {
                    crate::ue_client::Item::Rpc("InitNpcClinet", params) => Some((
                        i,
                        crate::ue_client::decode::<pc::InitNpcClinetParams>(&params),
                    )),
                    _ => None,
                })
        })
        .collect()
}

#[tokio::test]
async fn a_guard_tower_sends_its_npc_type_after_its_open() {
    let w = Wire::new_from(level(), 0).await;
    let tower = body(&w, TOWER);
    let monster = body(&w, "Pack");
    assert!(tower.guard.is_some());
    // Vacuum guard: both bodies are open for the viewer.
    let tower_open = w.h.opens_of(tower.net.net_guid);
    assert_eq!(tower_open.len(), 1, "the tower is open");
    assert_eq!(
        w.h.opens_of(monster.net.net_guid).len(),
        1,
        "the monster is open"
    );
    let inits = inits(&w);
    assert_eq!(inits.len(), 1, "one InitNpcClinet, the tower's: {inits:?}");
    let (at, init) = &inits[0];
    assert!(*at > tower_open[0], "after the tower's open");
    // SellingGrup, NpcTitle and BoxDropType 0 are not sent (the engine's send rule).
    assert_eq!(
        *init,
        pc::InitNpcClinetParams {
            npc: Some(ObjectRef::new(tower.net.net_guid.0)),
            npc_name: Some(FString::new("Tower")),
            npc_type: Some(GUARD_TOWER_TYPE),
            selling_grup: None,
            npc_level: Some(MONSTER_LEVEL),
            npc_title: None,
            box_drop_type: None,
        }
    );
    assert_eq!(monster.init, None, "a monster gets none");
}

/// Without an `npc_type` in its stat row the tower sends nothing (no value is made up).
#[tokio::test]
async fn a_tower_without_an_npc_type_sends_no_init() {
    let w = Wire::new_from(level().npc_stat(stat()), 0).await;
    let tower = body(&w, TOWER);
    assert!(tower.guard.is_some());
    assert_eq!(
        w.h.opens_of(tower.net.net_guid).len(),
        1,
        "the tower is open"
    );
    assert!(inits(&w).is_empty());
}

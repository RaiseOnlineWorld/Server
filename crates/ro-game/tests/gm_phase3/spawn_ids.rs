//! A GM's spawn beside the bodies that are still to come (Phase 7 Task 8).

use ro_content::{SpawnEntryDef, SpawnGroupRef, SpawnPointDef, SpawnPointId};
use ro_game::npc::{AttachMode, SpawnOwner};

use super::*;

const EVENT_GROUP: &str = "L_Dorion/event";
/// The range holds 3072 ids and the level's monster took one: this leaves one.
const EVENT_BODIES: u16 = 3070;

/// A field slot of an event's group: only an event brings it.
pub fn event_slot() -> SpawnPointDef {
    let slot = world::slot(VIEWER + Vec3::X * 5000.0);
    SpawnPointDef {
        id: SpawnPointId {
            slot_object_name: "Event".to_owned(),
            ..slot.id
        },
        group: SpawnGroupRef {
            code: EVENT_GROUP.to_owned(),
            is_enabled: true,
            is_level_group: false,
        },
        entries: slot
            .entries
            .iter()
            .map(|entry| SpawnEntryDef {
                count: EVENT_BODIES,
                ..*entry
            })
            .collect(),
        ..slot
    }
}

#[tokio::test]
async fn a_gm_does_not_take_the_ids_of_bodies_still_to_come() {
    let mut g = gm(Authority::AuthorityGameMaster).await;
    assert_eq!(g.h.instance.spawns().free_actor_ids(), 3071);
    let scheduled =
        g.h.instance
            .attach_spawn_group(EVENT_GROUP, SpawnOwner::EventRun(1), AttachMode::AsPlaced);
    assert_eq!(scheduled, Ok(u64::from(EVENT_BODIES)));
    let order = |count| GmCommand::SpawnMonster {
        near: g.h.character,
        npc: world::MONSTER,
        count,
        at: None,
        radius_cm: 100.0,
    };
    let (three, one) = (order(3), order(1));
    assert_eq!(g.execute(three).await, Ok(GmOutcome::Spawned { count: 1 }));
    assert_eq!(
        g.execute(one).await,
        Err(GmError::Refused(GmRefusal::NoActorId))
    );
}

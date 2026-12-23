//! The actor ids of spawned NPCs in a zone instance: the spawned NPCs' own range, disjoint from the
//! placed NPCs' and the players' (K148, `ZoneNet::spawned_npc_actor_ids`; review I-2 of Task 18).

use super::*;
use ro_content::LevelActor;
use ro_game::zone::world_actors::{ZoneSetup, ZoneSetupError};
use ro_protocol::udp;

/// A placed actor of the Dorion level.
fn placed(name: &str, class: &str, npc: Option<i32>) -> LevelActor {
    LevelActor {
        actor_name: name.to_owned(),
        actor_class: class.to_owned(),
        npc_id: npc.map(NpcId),
        placement: (class != udp::WORLD_SETTINGS.name).then_some(Placement {
            location_cm: Vec3::new(-110_929.18, -3_495.852_5, -189.942_43),
            rotation: Rotation {
                pitch_deg: 0.0,
                yaw_deg: 0.0,
                roll_deg: 0.0,
            },
        }),
    }
}

/// The test content with three placed NPCs, a chat area and the WorldSettings in the Dorion level,
/// and one field slot of five bodies.
fn zoned_content() -> ContentBuilder {
    let level = common::DORION_LEVEL;
    content(
        vec![field("Pack", 0, vec![entry(MONSTER, 5, 20, 0, 60)])],
        &[MONSTER],
    )
    .level_actor(level, placed("Sylas", udp::NPC_C.name, Some(7101)))
    .level_actor(
        level,
        placed("WorldSettings", udp::WORLD_SETTINGS.name, None),
    )
    .level_actor(level, placed("Althea", udp::NPC_C.name, Some(7111)))
    .level_actor(level, placed("Chat", udp::CHAT_AREA_MARADON_C.name, None))
    .level_actor(level, placed("Agatha", udp::NPC_C.name, Some(7114)))
}

/// A world whose zone is set up from `builder` with the placed NPCs' range `npc_ids` and the
/// spawned NPCs' range `spawned_ids`, its NPCs populated from the spawned range.
fn zoned(builder: ContentBuilder, npc_ids: ActorIdRange, spawned_ids: ActorIdRange) -> World {
    let content = builder.build().unwrap();
    let setup = ZoneSetup::from_content(
        &content,
        ZoneId(common::DORION),
        1,
        None,
        npc_ids,
        spawned_ids,
    )
    .unwrap();
    let mut w = World::unpopulated(content, 1, 18);
    w.instance.set_zone(setup).unwrap();
    w.instance.populate_zone_npcs(NpcConfig {
        max_per_instance: NonZeroU32::new(2000).unwrap(),
    });
    w
}

/// The K148 ranges of the committed configuration: placed NPCs 257-1023, spawned NPCs 1024-4095.
const PLACED: ActorIdRange = ActorIdRange {
    first: 257,
    last: 1023,
};
const SPAWNED: ActorIdRange = ActorIdRange {
    first: 1024,
    last: 4095,
};

#[test]
fn spawned_npcs_take_the_actor_ids_of_their_own_range() {
    let mut w = zoned(zoned_content(), PLACED, SPAWNED);
    let zone = w.instance.zone().unwrap();
    let placed: Vec<u64> = zone.level_npc_actor_ids().map(|id| id.get()).collect();
    assert_eq!(
        placed,
        [257, 258, 259],
        "the three placed NPCs, in name order (Agatha, Althea, Sylas)"
    );
    assert_eq!(zone.spawned_npc_actor_ids(), Some(SPAWNED));
    w.tick_at(FIRST_DELAY);
    let mut spawned: Vec<u64> = w.npcs().iter().map(|(_, n)| n.actor_id.get()).collect();
    spawned.sort_unstable();
    assert_eq!(
        spawned,
        [1024, 1025, 1026, 1027, 1028],
        "from the first id of the spawned range, never after the placed NPCs (K148)"
    );
}

#[test]
fn no_npc_spawns_without_a_spawned_actor_id() {
    // An empty spawned range: nothing is scheduled, nothing spawns.
    let empty = ActorIdRange {
        first: 1024,
        last: 1023,
    };
    let mut w = zoned(zoned_content(), PLACED, empty);
    assert_eq!(w.instance.zone().unwrap().spawned_npc_actor_ids(), None);
    assert_eq!(w.instance.spawns().pending(), 0, "nothing is scheduled");
    w.tick_at(FIRST_DELAY);
    assert!(w.npcs().is_empty());
    // One id: one body spawns, the four others find no id (and are not spawned, with a warning).
    let one = ActorIdRange {
        first: 1024,
        last: 1024,
    };
    let mut w = zoned(zoned_content(), PLACED, one);
    w.tick_at(FIRST_DELAY);
    let spawned: Vec<u64> = w.npcs().iter().map(|(_, n)| n.actor_id.get()).collect();
    assert_eq!(spawned, [1024]);
}

#[test]
fn a_spawned_range_that_overlaps_another_kind_is_refused() {
    let content = zoned_content().build().unwrap();
    let setup = |spawned: ActorIdRange| {
        ZoneSetup::from_content(&content, ZoneId(common::DORION), 1, None, PLACED, spawned).unwrap()
    };
    let refused = |spawned: ActorIdRange| {
        let mut w = World::unpopulated(zoned_content().build().unwrap(), 1, 18);
        w.instance.set_zone(setup(spawned)).unwrap_err()
    };
    // Into the placed NPCs' range (they share the client's actor kind).
    assert_eq!(
        refused(ActorIdRange {
            first: 1023,
            last: 4095
        }),
        ZoneSetupError::SpawnedActorIdOverlap {
            other: "placed NPCs'"
        }
    );
    // Into the players' range (200_000..=300_000 in this harness).
    assert_eq!(
        refused(ActorIdRange {
            first: 1024,
            last: 200_000
        }),
        ZoneSetupError::SpawnedActorIdOverlap { other: "players'" }
    );
    // Vacuum guard: the K148 range is accepted.
    let mut w = World::unpopulated(zoned_content().build().unwrap(), 1, 18);
    assert!(w.instance.set_zone(setup(SPAWNED)).is_ok());
}

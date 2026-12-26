//! The population of the served zones is what it was before groups were chosen by zone and channel (Phase 7
//! Task 8, G-P3-40).

use super::*;

/// Every channel of a served zone keeps the points of its level, in the same order: the order decides the
/// instance's draws. The old choice, every level group of the level, is still what `spawnable` reports.
#[tokio::test]
async fn served_zones_keep_their_population() {
    let db = imported().await;
    let content = load_content(db.pool()).await.unwrap();
    let before = content.spawns.spawnable(&content.npc_stats);
    for (zone, points) in [
        (DORION_ZONE, 325),
        (LUNASKAR_ZONE, 192),
        (PROTEAN_ZONE, 192),
    ] {
        let level = served_level(&content, zone);
        let before = &before.level(&level).unwrap().spawnable;
        assert_eq!(before.len(), points, "vacuum guard: {level}");
        for channel in 1..=5 {
            let now = content
                .spawns
                .spawnable_for(zone, &level, channel, &content.npc_stats)
                .unwrap();
            assert_eq!(&now.spawnable, before, "{level}, channel {channel}");
            assert!(
                content
                    .spawns
                    .groups_elsewhere(zone, &level, channel)
                    .is_empty(),
                "{level}, channel {channel}"
            );
        }
    }
}

/// The level of one zone spawns nothing in another zone.
#[tokio::test]
async fn a_level_spawns_only_in_its_own_zone() {
    let db = imported().await;
    let content = load_content(db.pool()).await.unwrap();
    let level = default_level(&content, DORION_ZONE);
    let count = |zone| content.spawns.for_instance(zone, &level, 1).count();
    // with the two switched-off points of the event NPCs (content 0240), whose group Dorion spawns
    assert_eq!(count(DORION_ZONE), 325 + 2, "vacuum guard");
    assert_eq!(count(LUNASKAR_ZONE), 0);
}

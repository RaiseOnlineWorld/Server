//! Spawn groups by zone, level and channel as the tables say it (Phase 7 Task 8, G-P3-40).

use ro_content::{ContentError, InvalidValue, SpawnTable};
use ro_util::ZoneId;

use super::*;

const ZONE: ZoneId = ZoneId(7000);

/// Two level groups of one slot each, "Azurak" and "Boss".
async fn two_groups(pool: &PgPool) {
    combat_ready(pool, 52021).await;
    for (slot, code) in [("Azurak", LEVEL_GROUP), ("Boss", "L_Dorion/first")] {
        group(pool, code, true, true).await;
        point(pool, slot, code, "BP_SpawnerSlot_C", &[]).await;
        entry(pool, slot, 0, 52021, Some((20.0, 0.0, 60.0))).await;
    }
}

/// The slots channel `channel` of `zone` spawns.
fn slots(spawns: &SpawnTable, zone: ZoneId, channel: u16) -> Vec<&str> {
    spawns
        .for_instance(zone, DORION, channel)
        .map(|p| p.id.slot_object_name.as_str())
        .collect()
}

#[tokio::test]
async fn null_channel_spawns_everywhere() {
    let db = empty().await;
    two_groups(db.pool()).await;
    let c = load_content(db.pool()).await.unwrap();
    for channel in 1..=4 {
        assert_eq!(slots(&c.spawns, ZONE, channel), ["Azurak", "Boss"]);
        let report = c.spawns.spawnable_for(ZONE, DORION, channel, &c.npc_stats);
        assert_eq!(report.unwrap().spawnable.len(), 2);
    }
    assert!(slots(&c.spawns, ZoneId(6000), 1).is_empty(), "another zone");
}

#[tokio::test]
async fn channel_two_does_not_spawn_a_channel_one_group() {
    // The column of the group and the column of the zone link say the same thing.
    for table in ["spawn_group", "zone_spawn_group"] {
        let db = empty().await;
        two_groups(db.pool()).await;
        exec(
            db.pool(),
            &format!(
                "UPDATE content.{table} SET channel_number = 1 \
                 WHERE spawn_group_code = 'L_Dorion/first'"
            ),
        )
        .await;
        let c = load_content(db.pool()).await.unwrap();
        assert_eq!(slots(&c.spawns, ZONE, 1), ["Azurak", "Boss"], "{table}");
        assert_eq!(slots(&c.spawns, ZONE, 2), ["Azurak"], "{table}");
        assert_eq!(
            c.spawns.groups_elsewhere(ZONE, DORION, 2),
            ["L_Dorion/first"],
            "{table}: left out, and said so"
        );
    }
}

#[tokio::test]
async fn a_group_stands_up_to_its_highest_channel() {
    let db = empty().await;
    two_groups(db.pool()).await;
    exec(
        db.pool(),
        "UPDATE content.spawn_group SET maximum_channel_number = 2 \
         WHERE spawn_group_code = 'L_Dorion/first'",
    )
    .await;
    let c = load_content(db.pool()).await.unwrap();
    let with_boss: Vec<u16> = (1..=4)
        .filter(|channel| slots(&c.spawns, ZONE, *channel).contains(&"Boss"))
        .collect();
    assert_eq!(with_boss, [1, 2]);
}

#[tokio::test]
async fn disabled_group_spawns_nothing() {
    let db = empty().await;
    two_groups(db.pool()).await;
    exec(
        db.pool(),
        "UPDATE content.spawn_group SET is_enabled = false WHERE spawn_group_code = 'L_Dorion/first'",
    )
    .await;
    let c = load_content(db.pool()).await.unwrap();
    assert_eq!(slots(&c.spawns, ZONE, 1), ["Azurak"]);
    // Switched off is no matter of zone or channel.
    assert!(c.spawns.groups_elsewhere(ZONE, DORION, 1).is_empty());
}

#[tokio::test]
async fn a_channel_below_one_stops_the_boot() {
    // content.zone_spawn_group has no check of its own.
    let db = empty().await;
    two_groups(db.pool()).await;
    exec(
        db.pool(),
        "UPDATE content.zone_spawn_group SET channel_number = 0 \
         WHERE spawn_group_code = 'L_Dorion/first'",
    )
    .await;
    let error = load_content(db.pool()).await.unwrap_err();
    assert!(
        matches!(
            &error,
            ContentError::InvalidValue {
                table: "zone_spawn_group",
                column: "channel_number",
                value: InvalidValue::Number(0),
            }
        ),
        "{error}"
    );
}

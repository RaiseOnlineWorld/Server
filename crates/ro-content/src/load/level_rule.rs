//! Loading the sublevels and the level settings the server reads (Phase 5 Task 5c).

use sqlx::PgConnection;

use crate::ContentError;
use crate::level_rule::LevelRuleTable;

/// `content.map_sublevel` and the levels of `content.map_level_setting` without teleport skills, with a reset
/// position and with town revives only.
pub(super) async fn read_level_rules(
    conn: &mut PgConnection,
) -> Result<LevelRuleTable, ContentError> {
    let sublevels = sqlx::query!(
        "SELECT level_path, package_name FROM content.map_sublevel \
         ORDER BY level_path COLLATE \"C\", package_name COLLATE \"C\""
    )
    .fetch_all(&mut *conn)
    .await?;
    let without_teleport_skills = sqlx::query_scalar!(
        "SELECT level_name FROM content.map_level_setting WHERE NOT is_teleport_skill \
         ORDER BY level_name COLLATE \"C\""
    )
    .fetch_all(&mut *conn)
    .await?;
    // The two position columns: `IsAlwaysSpawnTown` used by its name (K404 (3)), `IsResetPosition` loaded only (K406).
    let resetting_position = sqlx::query_scalar!(
        "SELECT level_name FROM content.map_level_setting WHERE is_reset_position \
         ORDER BY level_name COLLATE \"C\""
    )
    .fetch_all(&mut *conn)
    .await?;
    let town_revive_only = sqlx::query_scalar!(
        "SELECT level_name FROM content.map_level_setting WHERE is_always_spawn_town \
         ORDER BY level_name COLLATE \"C\""
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(LevelRuleTable::new(
        sublevels
            .into_iter()
            .map(|r| (r.level_path, r.package_name)),
        without_teleport_skills,
    )
    .with_position_rules(resetting_position, town_revive_only))
}

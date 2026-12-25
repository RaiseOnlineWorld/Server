//! Loading the bonuses of the rune stones (Phase 5 Task 3, [`crate::rune`]).

use sqlx::PgConnection;

use super::enum_value;
use crate::ContentError;
use crate::rune::{RuneBonusRow, RuneBonusTable, RuneTable};

/// `content.rune_stone_type` of the tables an item uses, without the bonuses of
/// `content.rune_excluded_bonus`.
pub(super) async fn read_runes(conn: &mut PgConnection) -> Result<RuneTable, ContentError> {
    const TABLE: &str = "rune_stone_type";
    let excluded =
        sqlx::query!("SELECT rune_type FROM content.rune_excluded_bonus ORDER BY rune_type")
            .fetch_all(&mut *conn)
            .await?
            .into_iter()
            .map(|row| enum_value("rune_excluded_bonus", "rune_type", row.rune_type))
            .collect::<Result<Vec<_>, _>>()?;
    let rows = sqlx::query!(
        "SELECT rune_table, rune_stone_id, rune_type, minimum_value, maximum_value, drop_rate, \
         rune_flag, limited_slot, expiration_time FROM content.rune_stone_type \
         ORDER BY rune_table COLLATE \"C\", rune_stone_id, position"
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut bonuses = Vec::with_capacity(rows.len());
    for r in rows {
        // The tables no item uses ([`RuneBonusTable::of_name`]).
        let Some(table) = RuneBonusTable::of_name(&r.rune_table) else {
            continue;
        };
        bonuses.push((
            table,
            r.rune_stone_id,
            RuneBonusRow {
                kind: enum_value(TABLE, "rune_type", r.rune_type)?,
                minimum: r.minimum_value,
                maximum: r.maximum_value,
                weight: r.drop_rate,
                flag: enum_value(TABLE, "rune_flag", r.rune_flag)?,
                limited: enum_value(TABLE, "limited_slot", r.limited_slot)?,
                lifetime_minutes: r.expiration_time,
            },
        ));
    }
    RuneTable::new(bonuses, &excluded)
}

//! The spins of a character (`game.character_spin_count`; `docs/data/tables/character_spin_count.md`; Phase 7
//! Task 28).
//!
//! **The count, the price and the prize are one transaction** ([`SpinCount`], a rider of the item transaction). The
//! statement itself holds the daily limit: two spins at once cannot both take the last place.

use ro_util::CharacterId;
use sqlx::{PgConnection, PgPool};

use crate::DbError;

/// Spins that an item transaction pays for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpinCount {
    /// The wheel.
    pub group_type: i16,
    /// The game day.
    pub day: i32,
    /// How many.
    pub spins: i16,
    /// The most of one day; `None` = no limit.
    pub limit: Option<i16>,
}

/// A result of the past.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PastSpin {
    /// The item.
    pub item_id: i32,
    /// Its pieces.
    pub amount: i32,
}

/// Counts the spins inside the item transaction that pays them. `false` = the limit of the day is reached: the
/// transaction must be rolled back. A clock that stepped back counts for the later day it finds.
pub(super) async fn count(
    tx: &mut PgConnection,
    character: CharacterId,
    spin: SpinCount,
) -> Result<bool, DbError> {
    if spin.limit.is_some_and(|limit| spin.spins > limit) {
        return Ok(false);
    }
    let done = sqlx::query!(
        "INSERT INTO game.character_spin_count AS c (character_id, group_type, counted_day, spin_count)
         VALUES ($1, $2, $3, $4)
         ON CONFLICT (character_id, group_type) DO UPDATE
         SET spin_count = CASE WHEN c.counted_day < excluded.counted_day THEN excluded.spin_count
                               ELSE c.spin_count + excluded.spin_count END,
             counted_day = GREATEST(c.counted_day, excluded.counted_day)
         WHERE $5::int2 IS NULL OR c.counted_day < excluded.counted_day
            OR c.spin_count::int4 + excluded.spin_count <= $5::int2",
        character.0,
        spin.group_type,
        spin.day,
        spin.spins,
        spin.limit,
    )
    .execute(&mut *tx)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// The spins in Postgres.
#[derive(Debug, Clone)]
pub struct SpinRepo {
    pool: PgPool,
}

impl SpinRepo {
    /// The repository over `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// The day `character` last spun the wheel on, and its spins of that day.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn last_day(
        &self,
        character: CharacterId,
        group_type: i16,
    ) -> Result<Option<(i32, i16)>, DbError> {
        let row = sqlx::query!(
            "SELECT counted_day, spin_count FROM game.character_spin_count
             WHERE character_id = $1 AND group_type = $2",
            character.0,
            group_type,
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|row| (row.counted_day, row.spin_count)))
    }

    /// The last items `character` was given for `reason` (the gain of a spin), the newest first. The log does not
    /// name the wheel: one is offered at a time.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn past(
        &self,
        character: CharacterId,
        reason: i16,
        limit: i64,
    ) -> Result<Vec<PastSpin>, DbError> {
        let rows = sqlx::query!(
            r#"SELECT item_id AS "item_id!", amount AS "amount!" FROM game.economy_log
               WHERE character_id = $1 AND reason = $2 AND item_id IS NOT NULL AND amount > 0
               ORDER BY occurred_at DESC, log_id DESC LIMIT $3"#,
            character.0,
            reason,
            limit,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| PastSpin {
                item_id: row.item_id,
                amount: row.amount,
            })
            .collect())
    }
}

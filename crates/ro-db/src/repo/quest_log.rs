//! `game.quest_log`: the quests a character accepted and abandoned (K388, P9-356;
//! `docs/data/tables/quest_log.md`). Append-only: this module inserts, reads one character's rows and removes the
//! rows past their period through `game.purge_quest_log` (the server role may not delete a row itself).
//!
//! The rows are written off the tick by one task of `ro-server` (`quest_log.rs`), never per event from a tick.

use jiff::Timestamp;
use ro_util::CharacterId;
use sqlx::PgPool;

use super::timestamp;
use crate::DbError;

/// The rows removed by one call of `game.purge_quest_log`.
pub const QUEST_LOG_PURGE_BATCH: u32 = 10_000;

/// One event of the quest log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuestLogRow {
    /// Server time (injected clock).
    pub at: Timestamp,
    /// The character.
    pub character: CharacterId,
    /// `content.quest.quest_id`.
    pub quest: i32,
    /// Enum `QuestLogEvent`: 1 accepted, 2 abandoned.
    pub event: i16,
    /// The NPC that gave the quest, for an accept.
    pub npc: Option<i32>,
    /// The zone where it happened.
    pub zone: i32,
}

/// The quest log on Postgres.
#[derive(Debug, Clone)]
pub struct PgQuestLog {
    pool: PgPool,
}

impl PgQuestLog {
    /// The log on `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Writes one event.
    ///
    /// # Errors
    /// [`DbError`]; an event outside 1 and 2, or an abandon with an NPC, is refused by the database.
    pub async fn record(&self, row: &QuestLogRow) -> Result<(), DbError> {
        sqlx::query!(
            "INSERT INTO game.quest_log (occurred_at, character_id, quest_id, event, npc_id, zone_id)
             VALUES (TIMESTAMPTZ 'epoch' + $1::bigint * INTERVAL '1 microsecond', $2, $3, $4, $5, $6)",
            row.at.as_microsecond(),
            row.character.0,
            row.quest,
            row.event,
            row.npc,
            row.zone,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// The events of `character`, oldest first.
    ///
    /// # Errors
    /// [`DbError`] when the query fails or a stored time is out of range.
    pub async fn rows_of(&self, character: CharacterId) -> Result<Vec<QuestLogRow>, DbError> {
        let rows = sqlx::query!(
            r#"SELECT (extract(epoch FROM occurred_at) * 1000000)::bigint AS "at_micros!",
                      character_id, quest_id, event, npc_id, zone_id
               FROM game.quest_log WHERE character_id = $1
               ORDER BY occurred_at, quest_log_id"#,
            character.0,
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|r| {
                Ok(QuestLogRow {
                    at: timestamp("occurred_at", r.at_micros)?,
                    character: CharacterId(r.character_id),
                    quest: r.quest_id,
                    event: r.event,
                    npc: r.npc_id,
                    zone: r.zone_id,
                })
            })
            .collect()
    }

    /// Removes the rows older than `keep_days` days, batch after batch, and returns how many went (K388).
    ///
    /// # Errors
    /// [`DbError`]; `keep_days` 0 is refused by the database.
    pub async fn purge(&self, keep_days: u16) -> Result<u64, DbError> {
        self.purge_in_batches(keep_days, QUEST_LOG_PURGE_BATCH)
            .await
    }

    /// [`Self::purge`] with batches of `batch` rows.
    ///
    /// # Errors
    /// As [`Self::purge`]; a batch of 0 or above 100,000 is refused by the database.
    pub async fn purge_in_batches(&self, keep_days: u16, batch: u32) -> Result<u64, DbError> {
        let batch_rows = i32::try_from(batch).unwrap_or(i32::MAX);
        let mut removed: u64 = 0;
        loop {
            // runtime: a call of the purge function, as `PgEconomyLog::purge_in_batches`
            let gone: i64 = sqlx::query_scalar("SELECT game.purge_quest_log($1, $2)")
                .bind(i32::from(keep_days))
                .bind(batch_rows)
                .fetch_one(&self.pool)
                .await?;
            let gone = u64::try_from(gone).unwrap_or(0);
            removed = removed.saturating_add(gone);
            if gone < u64::from(batch) {
                return Ok(removed);
            }
        }
    }
}

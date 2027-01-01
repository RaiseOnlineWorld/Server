//! Who left a running event, and who is barred for it (`game.character_event_ban`,
//! `docs/data/tables/character_event_ban.md`; Phase 7 Task 14). The rule is the caller's: this only keeps the
//! numbers, one row per character and event zone.
//!
//! **A GM's event ban counted in events** (`game.character_event_ban_by_count`, K413 (3); official ladder F 19955):
//! [`EventBanRepo::ban_by_count`] gives it, verifying the GM in its own transaction (K240 (5)); every occurrence
//! that began after it counts it down at its end ([`crate::EventRunRepo::close`]); [`EventBanRepo::banned_by_count`]
//! names who still has events left.

use std::num::NonZeroU8;

use jiff::Timestamp;
use ro_util::{AccountId, CharacterId, EventId, ZoneId};
use sqlx::PgPool;

use super::moderation::{PunishmentOwner, PunishmentRefusal, verify_in};
use crate::{DbError, EventRunId};

/// The leaves of one character from the event of one zone; the default = no row.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EventLeaves {
    /// Leaves that count together now.
    pub escape_count: u32,
    /// Bans so far.
    pub ban_count: u32,
    /// The last leave.
    pub last_escape_at: Option<Timestamp>,
    /// The occurrence of the leave that brought the last ban.
    pub banned_after: Option<EventRunId>,
}

/// The leaves of a character that wants to register.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LeavesOf {
    /// The character.
    pub character: CharacterId,
    /// Its leaves.
    pub leaves: EventLeaves,
    /// The occurrences of the event that began after [`EventLeaves::banned_after`]; cancelled ones do not
    /// count. 0 without a ban.
    pub occurrences_since: u32,
}

/// What a leave makes of the numbers; `None` = nothing is written.
pub type LeaveChange<'a> = &'a (dyn Fn(&EventLeaves) -> Option<EventLeaves> + Send + Sync);

/// The leaves in Postgres.
#[derive(Debug, Clone)]
pub struct EventBanRepo {
    pool: PgPool,
}

/// A count of the table; one that does not fit is the largest.
fn count(stored: i32) -> u32 {
    u32::try_from(stored).unwrap_or(0)
}

fn stored(count: u32) -> i32 {
    i32::try_from(count).unwrap_or(i32::MAX)
}

fn time(micros: Option<i64>) -> Result<Option<Timestamp>, DbError> {
    micros
        .map(|micros| {
            Timestamp::from_microsecond(micros).map_err(|_| DbError::StoredValue("last_escape_at"))
        })
        .transpose()
}

impl EventBanRepo {
    /// The repository over `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// The leaves of `characters` from the event `event` of `zone`; a character without a row is not in the
    /// answer.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn leaves_of(
        &self,
        characters: &[CharacterId],
        zone: ZoneId,
        event: EventId,
    ) -> Result<Vec<LeavesOf>, DbError> {
        let ids: Vec<i64> = characters.iter().map(|character| character.0).collect();
        let rows = sqlx::query!(
            r#"SELECT ban.character_id, ban.escape_count, ban.ban_count, ban.banned_after_run_id,
                      (EXTRACT(EPOCH FROM ban.last_escape_at) * 1000000)::int8 AS "last_escape_us?",
                      (SELECT count(*) FROM game.event_run AS run
                       WHERE run.event_id = $3 AND run.event_run_id > ban.banned_after_run_id
                         AND run.end_reason IS DISTINCT FROM 'cancelled') AS "since!"
               FROM game.character_event_ban AS ban
               WHERE ban.character_id = ANY($1) AND ban.zone_id = $2"#,
            &ids[..],
            zone.0,
            event.0,
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| {
                Ok(LeavesOf {
                    character: CharacterId(row.character_id),
                    leaves: EventLeaves {
                        escape_count: count(row.escape_count),
                        ban_count: count(row.ban_count),
                        last_escape_at: time(row.last_escape_us)?,
                        banned_after: row.banned_after_run_id.map(EventRunId),
                    },
                    occurrences_since: u32::try_from(row.since).unwrap_or(u32::MAX),
                })
            })
            .collect()
    }

    /// Counts a leave of `character` at `at` by `change`. Written again after a lost answer it counts once:
    /// a row that holds this very moment already stays as it is.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn count_leave(
        &self,
        character: CharacterId,
        zone: ZoneId,
        at: Timestamp,
        change: LeaveChange<'_>,
    ) -> Result<(), DbError> {
        let mut tx = self.pool.begin().await?;
        let row = sqlx::query!(
            r#"SELECT escape_count, ban_count, banned_after_run_id,
                      (EXTRACT(EPOCH FROM last_escape_at) * 1000000)::int8 AS "last_escape_us?",
                      (EXTRACT(EPOCH FROM last_operation_at) * 1000000)::int8 AS "last_operation_us!"
               FROM game.character_event_ban WHERE character_id = $1 AND zone_id = $2 FOR UPDATE"#,
            character.0,
            zone.0,
        )
        .fetch_optional(&mut *tx)
        .await?;
        let now = match row {
            Some(row) if row.last_operation_us == at.as_microsecond() => return Ok(()),
            Some(row) => EventLeaves {
                escape_count: count(row.escape_count),
                ban_count: count(row.ban_count),
                last_escape_at: time(row.last_escape_us)?,
                banned_after: row.banned_after_run_id.map(EventRunId),
            },
            None => EventLeaves::default(),
        };
        let Some(next) = change(&now) else {
            return Ok(());
        };
        sqlx::query!(
            "INSERT INTO game.character_event_ban
                 (character_id, zone_id, escape_count, ban_count, last_escape_at, banned_after_run_id,
                  last_operation_at)
             VALUES ($1, $2, $3, $4, TIMESTAMPTZ 'epoch' + $5::int8 * INTERVAL '1 microsecond', $6,
                     TIMESTAMPTZ 'epoch' + $7::int8 * INTERVAL '1 microsecond')
             ON CONFLICT (character_id, zone_id) DO UPDATE
             SET escape_count = EXCLUDED.escape_count, ban_count = EXCLUDED.ban_count,
                 last_escape_at = EXCLUDED.last_escape_at,
                 banned_after_run_id = EXCLUDED.banned_after_run_id,
                 last_operation_at = EXCLUDED.last_operation_at",
            character.0,
            zone.0,
            stored(next.escape_count),
            stored(next.ban_count),
            next.last_escape_at.map(Timestamp::as_microsecond),
            next.banned_after.map(|run| run.0),
            at.as_microsecond(),
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await.map_err(DbError::commit)
    }

    /// The GM of the account `gm` bars `character` from the next `events` events, because of `reason`, at `at`:
    /// written in one transaction with the GM's check ([`verify_in`]: a full GM with an active account, the
    /// target no GM). A ban that stands already keeps the larger number of events left (ours, guessed): the larger
    /// ban stands whole, with its GM, time and reason, a new one at least as large replacing it. Its time is the
    /// one an occurrence's start is compared with ([`crate::EventRunRepo::close`]), so an older larger ban is still
    /// counted down by an occurrence that was running when the smaller order came (review db-3). The caller names
    /// a reason; the table refuses an empty one. The answer is the number of events left as stored, which a standing
    /// larger ban makes more than `events` (review auth-web-3).
    ///
    /// # Errors
    /// [`DbError`]; the inner refusal when the order is not carried out (nothing written).
    pub async fn ban_by_count(
        &self,
        gm: AccountId,
        character: CharacterId,
        events: NonZeroU8,
        reason: &str,
        at: Timestamp,
    ) -> Result<Result<u8, PunishmentRefusal>, DbError> {
        let mut tx = self.pool.begin().await?;
        if let Err(refusal) = verify_in(
            &mut tx,
            gm,
            Some(PunishmentOwner::Character(character)),
            true,
        )
        .await?
        {
            return Ok(Err(refusal));
        }
        let left = sqlx::query_scalar!(
            "INSERT INTO game.character_event_ban_by_count AS stood
                 (character_id, events_left, given_by_account_id, given_at, reason)
             VALUES ($1, $2, $3, TIMESTAMPTZ 'epoch' + $4::int8 * INTERVAL '1 microsecond', $5)
             ON CONFLICT (character_id) DO UPDATE
             SET events_left = GREATEST(stood.events_left, EXCLUDED.events_left),
                 given_by_account_id = CASE WHEN EXCLUDED.events_left >= stood.events_left
                                            THEN EXCLUDED.given_by_account_id
                                            ELSE stood.given_by_account_id END,
                 given_at = CASE WHEN EXCLUDED.events_left >= stood.events_left
                                 THEN EXCLUDED.given_at ELSE stood.given_at END,
                 reason = CASE WHEN EXCLUDED.events_left >= stood.events_left
                               THEN EXCLUDED.reason ELSE stood.reason END
             RETURNING events_left",
            character.0,
            i16::from(events.get()),
            gm.0,
            at.as_microsecond(),
            reason.trim(),
        )
        .fetch_one(&mut *tx)
        .await?;
        // A commit whose answer was lost is told apart (`DbError::CommitUnknown`).
        tx.commit().await.map_err(DbError::commit)?;
        // The table holds what a `u8` order gave, counted down; a number that does not fit is the largest.
        Ok(Ok(u8::try_from(left).unwrap_or(u8::MAX)))
    }

    /// Those of `characters` that a GM's ban still bars from events, with the events left, by character.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn banned_by_count(
        &self,
        characters: &[CharacterId],
    ) -> Result<Vec<(CharacterId, u8)>, DbError> {
        let ids: Vec<i64> = characters.iter().map(|character| character.0).collect();
        let rows = sqlx::query!(
            "SELECT character_id, events_left FROM game.character_event_ban_by_count
             WHERE character_id = ANY($1) ORDER BY character_id",
            &ids[..],
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| {
                (
                    CharacterId(row.character_id),
                    u8::try_from(row.events_left).unwrap_or(u8::MAX),
                )
            })
            .collect())
    }
}

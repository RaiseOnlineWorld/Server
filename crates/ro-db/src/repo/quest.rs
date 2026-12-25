//! The quests of a character (`game.quest_progress`, Phase 5 Task 8; `docs/data/tables/quest_progress.md`).
//!
//! **Who writes what.** A row says for ever that a quest was finished (K228 (1)), so each writer has its
//! own part of it:
//! - the character save ([`save`]) inserts an accepted quest, raises its counters and reopens a finished
//!   one that was taken again. It never changes `count`, never sets `completed` and never deletes;
//! - a quest job ([`run_job`]) abandons one quest or resets several, in a transaction of its own;
//! - an accept that gives items and the turn-in are written by the item transaction that moves the items
//!   (Phase 5 Tasks 9b and 11, [`super::quest_txn`]).
//!
//! **The quest part of a save never fails the save.** Each row stands in a savepoint: a row that breaks a
//! constraint (two open quests of one hash, a quest number the build never had) is left out and is not
//! named in the [`SaveReport`]. A database failure of another kind fails the whole save, as everywhere.
//!
//! **Owed values.** What a turn-in gives beside items (experience, battle points) is stored as owed in
//! the turn-in's transaction and set to 0 in the transaction of the save that names it ([`OwedMark`]). That
//! save holds the experience in its own counter. The battle points it does not hold: they are paid out of
//! the row here, in the same transaction (Phase 6 Task 12), so a save that runs twice, is replaced or is
//! dropped neither pays them twice nor loses them.
//! `count` names the completion, so a repeated or late save never clears a newer one.
//!
//! Every job here may run twice with the same result, so the writer repeats one whose commit answer was
//! lost.

use jiff::Timestamp;
use ro_util::{AccountId, CharacterId, QuestHash, QuestId};
use sqlx::PgPool;

use super::timestamp;
use crate::DbError;

/// Number of kill counters of a row (`task1` to `task5`).
pub const QUEST_COUNTERS: usize = 5;

/// `completed` of an accepted quest.
const OPEN: i32 = 0;
/// `completed` of a finished quest.
const FINISHED: i32 = 1;

/// What a completion gave that no character save holds yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OwedPoints {
    /// `owed_experience`, not negative.
    pub experience: i64,
    /// `owed_battle_points`, not negative.
    pub battle_points: i64,
}

impl OwedPoints {
    /// Whether nothing is owed.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// A stored row. A finished quest has `count` 1 or more, and every row with `count` 1 or more has its
/// `completed_at`; the load refuses a row that breaks this.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestRow {
    /// `quest_id`.
    pub quest: QuestId,
    /// `quest_hash`: the hash the quest had when its row was made.
    pub hash: QuestHash,
    /// `completed` = 1.
    pub completed: bool,
    /// `task1` to `task5`.
    pub tasks: [i32; QUEST_COUNTERS],
    /// `accepted_at`.
    pub accepted_at: Timestamp,
    /// `completed_at`: the last completion.
    pub completed_at: Option<Timestamp>,
    /// `count`: the completions.
    pub count: i32,
    /// `repeatable_at`.
    pub repeatable_at: Option<Timestamp>,
    /// `expires_at`.
    pub expires_at: Option<Timestamp>,
    /// `owed_experience`, `owed_battle_points`.
    pub owed: OwedPoints,
}

/// An accepted quest as a save writes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenQuestRow {
    /// `quest_id`.
    pub quest: QuestId,
    /// `quest_hash` of a new row; an existing row keeps its own.
    pub hash: QuestHash,
    /// `task1` to `task5`, not negative.
    pub tasks: [i32; QUEST_COUNTERS],
    /// `accepted_at`: names this acceptance.
    pub accepted_at: Timestamp,
    /// `expires_at`.
    pub expires_at: Option<Timestamp>,
    /// The completions memory knows of: the row must have the same.
    pub count: i32,
}

/// The completion `count` of `quest`, whose owed values the save holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OwedMark {
    /// `quest_id`.
    pub quest: QuestId,
    /// `count` after the completion.
    pub count: i32,
}

/// The quest part of a character save.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct QuestSave {
    /// The accepted quests that changed since the last confirmed save.
    pub rows: Vec<OpenQuestRow>,
    /// The completions whose experience the save holds and whose battle points it pays.
    pub owed: Vec<OwedMark>,
}

impl QuestSave {
    /// Whether the save has no quest part.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty() && self.owed.is_empty()
    }
}

/// Which owed values of a completion are 0 in the database now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OwedCleared {
    /// The completion.
    pub mark: OwedMark,
    /// `owed_experience` is 0.
    pub experience: bool,
    /// `owed_battle_points` is 0.
    pub battle_points: bool,
}

/// What a committed save wrote of its quest part.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SaveReport {
    /// The quests of [`QuestSave::rows`] whose row holds the save's state.
    pub quests: Vec<QuestId>,
    /// What became of [`QuestSave::owed`]; a completion the database does not have is missing.
    pub owed: Vec<OwedCleared>,
}

/// A quest and the completions memory knows of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuestCount {
    /// `quest_id`.
    pub quest: QuestId,
    /// `count`; 0 also for a quest without a row.
    pub count: i32,
}

/// What a quest job does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuestChange {
    /// The accepted quest ends without a reward. A row that was never finished is deleted, any other one
    /// is finished again as before.
    Abandon(QuestCount),
    /// [`Self::Abandon`] of a quest of the wheel (Phase 5 Task 14): the next spin waits until then.
    AbandonWheel(QuestCount, Timestamp),
    /// A spin of the wheel (Phase 5 Task 14).
    Spin(super::quest_txn::WheelSpin),
    /// The rows are deleted, finished ones too: the only way a finished quest is forgotten (a GM's reset,
    /// the daily reset). Refused whole while one of them is owed something.
    Reset(Vec<QuestCount>),
    /// The daily reset with its day ([`super::quest_reset`], Phase 5 Task 13), refused as [`Self::Reset`].
    Daily(super::quest_reset::DailyQuestReset),
}

/// A quest job of a character.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestJobRecord {
    /// The character.
    pub character: CharacterId,
    /// What it does.
    pub change: QuestChange,
}

/// Why a quest job wrote nothing.
#[derive(Debug, thiserror::Error)]
pub enum QuestJobError {
    /// The database holds another number of completions than memory.
    #[error("quest {0:?} has another number of completions in the database")]
    Conflict(QuestId),
    /// A quest of the reset is owed experience or battle points: they come first.
    #[error("quest {0:?} is still owed its points")]
    Owed(QuestId),
    /// The repository has no quests.
    #[error("the repository keeps no quests")]
    NoQuests,
    /// The database failed.
    #[error(transparent)]
    Db(#[from] DbError),
}

impl From<sqlx::Error> for QuestJobError {
    fn from(error: sqlx::Error) -> Self {
        Self::Db(DbError::from(error))
    }
}

/// What a job needs to know of a stored row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct StoredState {
    /// `completed` = 1.
    pub(super) completed: bool,
    /// `count`.
    pub(super) count: i32,
    /// An owed value is above 0.
    pub(super) owed: bool,
}

/// What an abandon does with the row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AbandonStep {
    /// The row says already that the quest is not accepted, or there is none.
    Keep,
    /// The quest was never finished: its row goes.
    Delete,
    /// The quest was finished before: the row says so again.
    Close,
}

/// Judges an abandon against the stored row; one rule for both repositories.
pub(super) fn abandon_step(
    stored: Option<StoredState>,
    known: QuestCount,
) -> Result<AbandonStep, QuestJobError> {
    match stored {
        // Accepted and abandoned between two saves.
        None if known.count == 0 => Ok(AbandonStep::Keep),
        Some(row) if row.count == known.count => Ok(match (row.completed, row.count) {
            (true, _) => AbandonStep::Keep,
            (false, 0) => AbandonStep::Delete,
            (false, _) => AbandonStep::Close,
        }),
        _ => Err(QuestJobError::Conflict(known.quest)),
    }
}

/// Judges one quest of a reset; whether it has a row to delete.
pub(super) fn reset_step(
    stored: Option<StoredState>,
    known: QuestCount,
) -> Result<bool, QuestJobError> {
    match stored {
        // Never saved, or deleted by the first run of a repeated job.
        None => Ok(false),
        Some(row) if row.count != known.count => Err(QuestJobError::Conflict(known.quest)),
        Some(row) if row.owed => Err(QuestJobError::Owed(known.quest)),
        Some(_) => Ok(true),
    }
}

/// Checks what every row must keep ([`QuestRow`]).
pub(super) fn checked(row: QuestRow) -> Result<QuestRow, DbError> {
    if row.completed && row.count < 1 {
        return Err(DbError::StoredValue("quest_progress.count"));
    }
    if row.count > 0 && row.completed_at.is_none() {
        return Err(DbError::StoredValue("quest_progress.completed_at"));
    }
    Ok(row)
}

/// Every quest row of `character`, by quest.
///
/// # Errors
/// Also for a row that breaks the rules of [`QuestRow`]: the entry fails then, because a finished quest
/// that is read as open could be done again.
pub(crate) async fn fetch(
    tx: &mut sqlx::PgConnection,
    character: i64,
) -> Result<Vec<QuestRow>, DbError> {
    let rows = sqlx::query!(
        r#"SELECT quest_id, quest_hash, completed, task1, task2, task3, task4, task5, count,
                  (extract(epoch FROM accepted_at) * 1000000)::bigint AS "accepted_us!",
                  (extract(epoch FROM completed_at) * 1000000)::bigint AS "completed_us?",
                  (extract(epoch FROM repeatable_at) * 1000000)::bigint AS "repeatable_us?",
                  (extract(epoch FROM expires_at) * 1000000)::bigint AS "expires_us?",
                  owed_experience, owed_battle_points
           FROM game.quest_progress WHERE character_id = $1 ORDER BY quest_id"#,
        character
    )
    .fetch_all(&mut *tx)
    .await?;
    rows.into_iter()
        .map(|r| {
            let completed = match r.completed {
                OPEN => false,
                FINISHED => true,
                _ => return Err(DbError::StoredValue("quest_progress.completed")),
            };
            checked(QuestRow {
                quest: QuestId(r.quest_id),
                hash: QuestHash(r.quest_hash),
                completed,
                tasks: [r.task1, r.task2, r.task3, r.task4, r.task5],
                accepted_at: timestamp("accepted_at", r.accepted_us)?,
                completed_at: r
                    .completed_us
                    .map(|us| timestamp("completed_at", us))
                    .transpose()?,
                count: r.count,
                repeatable_at: r
                    .repeatable_us
                    .map(|us| timestamp("repeatable_at", us))
                    .transpose()?,
                expires_at: r
                    .expires_us
                    .map(|us| timestamp("expires_at", us))
                    .transpose()?,
                owed: OwedPoints {
                    experience: r.owed_experience,
                    battle_points: r.owed_battle_points,
                },
            })
        })
        .collect()
}

/// Writes the quest part `quests` of a save of `character`, in the save's transaction and after its
/// character row. `progress` is the awake level under which the save wrote the experience; `None`: a save
/// without progression, which always writes it.
pub(crate) async fn save(
    tx: &mut sqlx::PgConnection,
    character: i64,
    quests: &QuestSave,
    progress: Option<i32>,
) -> Result<SaveReport, DbError> {
    let mut report = SaveReport::default();
    for row in &quests.rows {
        if save_row(&mut *tx, character, row).await? {
            report.quests.push(row.quest);
        }
    }
    for mark in &quests.owed {
        // A turn-in gives both the total and the monthly battle points. The character's row is locked, and
        // no other writer changes what this row owes.
        sqlx::query!(
            "UPDATE game.character AS c SET
                 loyalty = c.loyalty + q.owed_battle_points,
                 loyalty_monthly = c.loyalty_monthly + q.owed_battle_points
             FROM game.quest_progress AS q
             WHERE c.character_id = $1 AND q.character_id = $1 AND q.quest_id = $2 AND q.count = $3
               AND q.owed_battle_points > 0",
            character,
            mark.quest.0,
            mark.count,
        )
        .execute(&mut *tx)
        .await?;
        // The experience is owed no more only where the save wrote it: under its own awake level
        // (`CharacterSnapshot::progress`). The save does not change the level, so its row still says.
        let cleared = sqlx::query!(
            r#"UPDATE game.quest_progress AS q SET
                   owed_experience = CASE WHEN $4::int4 IS NULL OR c.awake_level = $4
                                          THEN 0 ELSE q.owed_experience END,
                   owed_battle_points = 0
               FROM game.character AS c
               WHERE c.character_id = q.character_id
                 AND q.character_id = $1 AND q.quest_id = $2 AND q.count = $3
               RETURNING q.owed_experience, q.owed_battle_points"#,
            character,
            mark.quest.0,
            mark.count,
            progress,
        )
        .fetch_optional(&mut *tx)
        .await?;
        match cleared {
            Some(left) => report.owed.push(OwedCleared {
                mark: *mark,
                experience: left.owed_experience == 0,
                battle_points: left.owed_battle_points == 0,
            }),
            None => tracing::error!(
                character_id = character,
                quest_id = mark.quest.0,
                count = mark.count,
                "the completion whose owed points were given is not in the database"
            ),
        }
    }
    Ok(report)
}

/// Writes one accepted quest in a savepoint of its own; whether the database holds it now. Plain
/// statements instead of a nested sqlx transaction: the save's future must stay `Send` for every
/// lifetime (`migrate.rs`).
async fn save_row(
    tx: &mut sqlx::PgConnection,
    character: i64,
    row: &OpenQuestRow,
) -> Result<bool, DbError> {
    sqlx::query("SAVEPOINT quest_row").execute(&mut *tx).await?;
    match write_row(&mut *tx, character, row).await {
        Ok(written) => {
            sqlx::query("RELEASE SAVEPOINT quest_row")
                .execute(&mut *tx)
                .await?;
            Ok(written)
        }
        Err(error) if breaks_a_constraint(&error) => {
            sqlx::query("ROLLBACK TO SAVEPOINT quest_row")
                .execute(&mut *tx)
                .await?;
            tracing::debug!(character_id = character, quest_id = row.quest.0, %error, "quest row left out of the save");
            Ok(false)
        }
        Err(error) => Err(error.into()),
    }
}

/// SQLSTATE class 23: an integrity constraint.
pub(super) fn breaks_a_constraint(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .and_then(|e| e.code())
        .is_some_and(|code| code.starts_with("23"))
}

/// The two conditional statements of [`save_row`]. The update keeps the hash, the completion and the
/// repeat time of the row. It reopens a finished row only for an acceptance after its completion, and
/// never lowers a counter of the same acceptance.
async fn write_row(
    tx: &mut sqlx::PgConnection,
    character: i64,
    row: &OpenQuestRow,
) -> Result<bool, sqlx::Error> {
    let [t1, t2, t3, t4, t5] = row.tasks;
    let accepted = row.accepted_at.as_microsecond();
    let expires = row.expires_at.map(Timestamp::as_microsecond);
    let updated = sqlx::query!(
        r#"UPDATE game.quest_progress AS q SET
               completed = 0,
               task1 = CASE WHEN n.same THEN GREATEST(q.task1, $5) ELSE $5 END,
               task2 = CASE WHEN n.same THEN GREATEST(q.task2, $6) ELSE $6 END,
               task3 = CASE WHEN n.same THEN GREATEST(q.task3, $7) ELSE $7 END,
               task4 = CASE WHEN n.same THEN GREATEST(q.task4, $8) ELSE $8 END,
               task5 = CASE WHEN n.same THEN GREATEST(q.task5, $9) ELSE $9 END,
               accepted_at = n.accepted_at,
               expires_at = TIMESTAMPTZ 'epoch' + $10::bigint * INTERVAL '1 microsecond'
           FROM (SELECT o.character_id, o.quest_id, t.accepted_at,
                        o.completed = 0 AND o.accepted_at = t.accepted_at AS same
                 FROM game.quest_progress AS o,
                      (SELECT TIMESTAMPTZ 'epoch' + $4::bigint * INTERVAL '1 microsecond'
                              AS accepted_at) AS t
                 WHERE o.character_id = $1 AND o.quest_id = $2) AS n
           WHERE q.character_id = n.character_id AND q.quest_id = n.quest_id AND q.count = $3
             AND ((q.completed = 0 AND q.accepted_at <= n.accepted_at)
                  OR (q.completed = 1 AND q.completed_at < n.accepted_at))"#,
        character,
        row.quest.0,
        row.count,
        accepted,
        t1,
        t2,
        t3,
        t4,
        t5,
        expires,
    )
    .execute(&mut *tx)
    .await?;
    if updated.rows_affected() > 0 {
        return Ok(true);
    }
    if row.count != 0 {
        return Ok(false);
    }
    // Without a target: neither the row's own key nor the open quest of the same hash fails the save.
    let inserted = sqlx::query!(
        r#"INSERT INTO game.quest_progress
               (character_id, quest_id, quest_hash, completed, task1, task2, task3, task4, task5,
                accepted_at, count, expires_at)
           VALUES ($1, $2, $3, 0, $4, $5, $6, $7, $8,
                   TIMESTAMPTZ 'epoch' + $9::bigint * INTERVAL '1 microsecond', 0,
                   TIMESTAMPTZ 'epoch' + $10::bigint * INTERVAL '1 microsecond')
           ON CONFLICT DO NOTHING"#,
        character,
        row.quest.0,
        row.hash.0,
        t1,
        t2,
        t3,
        t4,
        t5,
        accepted,
        expires,
    )
    .execute(&mut *tx)
    .await?;
    Ok(inserted.rows_affected() > 0)
}

/// Whether a living character of `account` other than `character` has an unfinished quest at `at`. One whose
/// time is over does not count: it ends at that character's next entry.
///
/// Its characters are locked first, in a statement of its own: a save that is just being written is waited
/// for, and the count then sees what it wrote.
pub(super) async fn others_have_open(
    tx: &mut sqlx::PgConnection,
    account: AccountId,
    character: CharacterId,
    at: Timestamp,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT character_id FROM game.character
         WHERE account_id = $1 AND deleted_at IS NULL ORDER BY character_id FOR UPDATE",
        account.0,
    )
    .fetch_all(&mut *tx)
    .await?;
    sqlx::query_scalar!(
        r#"SELECT EXISTS (
               SELECT 1 FROM game.quest_progress AS q
               JOIN game.character AS c USING (character_id)
               WHERE c.account_id = $1 AND c.character_id <> $2 AND c.deleted_at IS NULL
                 AND q.completed = 0
                 AND (q.expires_at IS NULL
                      OR q.expires_at > TIMESTAMPTZ 'epoch' + $3::bigint * INTERVAL '1 microsecond')
           ) AS "open!""#,
        account.0,
        character.0,
        at.as_microsecond(),
    )
    .fetch_one(&mut *tx)
    .await
}

/// The state of a row, locked until the transaction ends.
pub(super) async fn lock(
    tx: &mut sqlx::PgConnection,
    character: i64,
    quest: QuestId,
) -> Result<Option<StoredState>, sqlx::Error> {
    let row = sqlx::query!(
        r#"SELECT completed, count,
                  (owed_experience > 0 OR owed_battle_points > 0) AS "owed!"
           FROM game.quest_progress WHERE character_id = $1 AND quest_id = $2 FOR UPDATE"#,
        character,
        quest.0,
    )
    .fetch_optional(&mut *tx)
    .await?;
    Ok(row.map(|r| StoredState {
        completed: r.completed != OPEN,
        count: r.count,
        owed: r.owed,
    }))
}

pub(super) async fn delete(
    tx: &mut sqlx::PgConnection,
    character: i64,
    known: QuestCount,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "DELETE FROM game.quest_progress WHERE character_id = $1 AND quest_id = $2 AND count = $3",
        character,
        known.quest.0,
        known.count,
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// Ends the accepted quest `known` without a reward ([`AbandonStep`]).
async fn abandon(
    tx: &mut sqlx::PgConnection,
    character: i64,
    known: QuestCount,
) -> Result<(), QuestJobError> {
    let stored = lock(&mut *tx, character, known.quest).await?;
    match abandon_step(stored, known)? {
        AbandonStep::Keep => {}
        AbandonStep::Delete => delete(&mut *tx, character, known).await?,
        AbandonStep::Close => {
            sqlx::query!(
                "UPDATE game.quest_progress SET completed = 1, task1 = 0, task2 = 0,
                        task3 = 0, task4 = 0, task5 = 0, expires_at = NULL
                 WHERE character_id = $1 AND quest_id = $2 AND count = $3",
                character,
                known.quest.0,
                known.count,
            )
            .execute(&mut *tx)
            .await?;
        }
    }
    Ok(())
}

/// Runs `job` in one transaction.
pub(crate) async fn run_job(pool: PgPool, job: QuestJobRecord) -> Result<(), QuestJobError> {
    let character = job.character.0;
    let mut tx = pool.begin().await?;
    match &job.change {
        QuestChange::Abandon(known) => abandon(&mut tx, character, *known).await?,
        QuestChange::AbandonWheel(known, next_spin) => {
            abandon(&mut tx, character, *known).await?;
            super::quest_txn::set_next_spin(&mut tx, character, *next_spin).await?;
        }
        QuestChange::Spin(spin) => {
            if !super::quest_txn::apply_spin(&mut tx, character, spin).await? {
                return Err(QuestJobError::Conflict(spin.row.quest));
            }
        }
        QuestChange::Reset(quests) => {
            for known in quests {
                let stored = lock(&mut tx, character, known.quest).await?;
                if reset_step(stored, *known)? {
                    delete(&mut tx, character, *known).await?;
                }
            }
        }
        QuestChange::Daily(reset) => super::quest_reset::run(&mut tx, character, reset).await?,
    }
    tx.commit().await.map_err(DbError::commit)?;
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test code")]
mod tests {
    use super::*;

    const QUEST: QuestId = QuestId(7);

    fn known(count: i32) -> QuestCount {
        QuestCount {
            quest: QUEST,
            count,
        }
    }

    fn stored(completed: bool, count: i32) -> StoredState {
        StoredState {
            completed,
            count,
            owed: false,
        }
    }

    #[test]
    fn only_a_quest_that_was_never_finished_loses_its_row_when_abandoned() {
        for (row, count, step) in [
            (None, 0, AbandonStep::Keep),
            (Some(stored(false, 0)), 0, AbandonStep::Delete),
            (Some(stored(false, 1)), 1, AbandonStep::Close),
            (Some(stored(false, 4)), 4, AbandonStep::Close),
            (Some(stored(true, 1)), 1, AbandonStep::Keep),
        ] {
            assert_eq!(abandon_step(row, known(count)).unwrap(), step, "{row:?}");
        }
    }

    #[test]
    fn a_job_that_knows_another_count_is_refused() {
        for (row, count) in [
            (None, 1),
            (Some(stored(false, 1)), 0),
            (Some(stored(true, 1)), 0),
            (Some(stored(false, 1)), 2),
        ] {
            let refused = abandon_step(row, known(count));
            assert!(
                matches!(refused, Err(QuestJobError::Conflict(QUEST))),
                "{row:?}: {refused:?}"
            );
        }
        let refused = reset_step(Some(stored(true, 2)), known(1));
        assert!(matches!(refused, Err(QuestJobError::Conflict(QUEST))));
    }

    #[test]
    fn a_reset_waits_for_what_is_owed() {
        let owed = StoredState {
            owed: true,
            ..stored(true, 1)
        };
        assert!(matches!(
            reset_step(Some(owed), known(1)),
            Err(QuestJobError::Owed(QUEST))
        ));
        assert!(reset_step(Some(stored(true, 1)), known(1)).unwrap());
        assert!(!reset_step(None, known(0)).unwrap());
    }
}

//! What an item transaction writes of its character's quests (Phase 5 Tasks 9b, 11), and the wheel
//! (Task 14): an accept that gives items, a turn-in, a spin, and the time of the next spin
//! (`docs/data/tables/quest_progress.md`, `player_event_timing.md`).
//!
//! **A turn-in pays once.** The completion stands in the transaction of its items and gold, and it is
//! written only over the row memory knows: the same number of completions, nothing owed from the last one,
//! and an acceptance the row has not seen finished. Anything else refuses the whole transaction. So a
//! repeated, late or second turn-in changes nothing.
//!
//! The rules are functions of the stored row ([`accept_step`], [`complete_step`], [`spin_step`]), which the
//! in-memory repository asks as well. In Postgres the row is locked between the question and the write;
//! a row that appears meanwhile is met by the primary key.

use jiff::Timestamp;
use ro_util::{QuestHash, QuestId};

use super::quest::{OpenQuestRow, OwedPoints, breaks_a_constraint};
use super::timestamp;
use crate::DbError;

/// `player_event_timing.data_type` of the wheel (`guessed`, our own number: no row of the official server
/// was seen).
const WHEEL_TIMING: i32 = 1;

/// A turn-in as its transaction writes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuestCompletion {
    /// `quest_id`.
    pub quest: QuestId,
    /// `quest_hash` of a new row (an accept no save has written yet); an existing row keeps its own.
    pub hash: QuestHash,
    /// `accepted_at` of the acceptance that ends.
    pub accepted_at: Timestamp,
    /// The completions before this one; the row must have the same.
    pub count: i32,
    /// `completed_at`.
    pub completed_at: Timestamp,
    /// `repeatable_at`.
    pub repeatable_at: Option<Timestamp>,
    /// What the character is owed until a save holds it.
    pub owed: OwedPoints,
    /// The earliest next spin, for a quest of the wheel.
    pub next_spin: Option<Timestamp>,
}

/// What an item transaction writes of a quest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuestWrite {
    /// The quest is accepted with the items the transaction gives.
    Accept(OpenQuestRow),
    /// The quest is finished, for the items and the gold of the transaction.
    Complete(QuestCompletion),
}

/// A spin of the wheel: the quest it gave and the wait it starts, in one transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WheelSpin {
    /// The quest, as accepted.
    pub row: OpenQuestRow,
    /// The next spin memory knows of; the database must know the same.
    pub known_next: Option<Timestamp>,
    /// The earliest next spin after this one.
    pub next_spin: Timestamp,
}

/// The conflict of a quest whose row is another by now.
pub const QUEST_REFUSED: &str = "the quest row is another by now";

/// A stored row as the rules below read it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct StoredQuest {
    pub(super) completed: bool,
    pub(super) count: i32,
    pub(super) accepted_at: Timestamp,
    pub(super) completed_at: Option<Timestamp>,
    /// An owed value is above 0.
    pub(super) owed: bool,
}

impl StoredQuest {
    fn finished_before(&self, accepted_at: Timestamp) -> bool {
        self.completed && self.completed_at.is_some_and(|at| at < accepted_at)
    }
}

/// How a row is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RowStep {
    /// There is none yet.
    Insert,
    /// Over the stored one.
    Update,
}

/// Judges an accept: a new row, or one that was finished before this acceptance. `None` refuses it.
pub(super) fn accept_step(stored: Option<&StoredQuest>, row: &OpenQuestRow) -> Option<RowStep> {
    match stored {
        None => (row.count == 0).then_some(RowStep::Insert),
        Some(old) => (old.count == row.count && old.finished_before(row.accepted_at))
            .then_some(RowStep::Update),
    }
}

/// Judges a completion (module documentation). The accept may not have been saved yet: then there is no
/// row, or the one of the last completion. `None` refuses it.
pub(super) fn complete_step(
    stored: Option<&StoredQuest>,
    done: &QuestCompletion,
) -> Option<RowStep> {
    match stored {
        None => (done.count == 0).then_some(RowStep::Insert),
        Some(old) => {
            let is_this_one = if old.completed {
                old.finished_before(done.accepted_at)
            } else {
                old.accepted_at <= done.accepted_at
            };
            (old.count == done.count && !old.owed && is_this_one).then_some(RowStep::Update)
        }
    }
}

/// What a spin finds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SpinStep {
    /// The same job ran before; its answer was lost.
    Done,
    /// The wait is over, the row can be written.
    Write(RowStep),
}

/// Judges a spin against the stored wait and the stored row; `None` refuses it.
pub(super) fn spin_step(
    next: Option<Timestamp>,
    stored: Option<&StoredQuest>,
    spin: &WheelSpin,
) -> Option<SpinStep> {
    // The column holds whole seconds.
    let seconds = |at: Option<Timestamp>| at.map(Timestamp::as_second);
    let is_written =
        stored.is_some_and(|old| !old.completed && old.accepted_at == spin.row.accepted_at);
    if seconds(next) == seconds(Some(spin.next_spin)) && is_written {
        return Some(SpinStep::Done);
    }
    if seconds(next) != seconds(spin.known_next) {
        return None;
    }
    accept_step(stored, &spin.row).map(SpinStep::Write)
}

/// The row of `quest`, locked until the transaction ends.
async fn lock(
    tx: &mut sqlx::PgConnection,
    character: i64,
    quest: QuestId,
) -> Result<Option<StoredQuest>, DbError> {
    let row = sqlx::query!(
        r#"SELECT completed, count,
                  (extract(epoch FROM accepted_at) * 1000000)::bigint AS "accepted_us!",
                  (extract(epoch FROM completed_at) * 1000000)::bigint AS "completed_us?",
                  (owed_experience > 0 OR owed_battle_points > 0) AS "owed!"
           FROM game.quest_progress WHERE character_id = $1 AND quest_id = $2 FOR UPDATE"#,
        character,
        quest.0,
    )
    .fetch_optional(&mut *tx)
    .await?;
    row.map(|r| {
        Ok(StoredQuest {
            completed: r.completed != 0,
            count: r.count,
            accepted_at: timestamp("accepted_at", r.accepted_us)?,
            completed_at: r
                .completed_us
                .map(|us| timestamp("completed_at", us))
                .transpose()?,
            owed: r.owed,
        })
    })
    .transpose()
}

/// Whether the statement changed its one row. A broken constraint (another open quest of the same hash, a
/// quest number the build never had) is a refusal: trying again would not help.
fn one_row(done: Result<sqlx::postgres::PgQueryResult, sqlx::Error>) -> Result<bool, DbError> {
    match done {
        Ok(done) => Ok(done.rows_affected() == 1),
        Err(error) if breaks_a_constraint(&error) => Ok(false),
        Err(error) => Err(error.into()),
    }
}

/// Writes the accepted quest `row` as `step` says; `false`: refused.
async fn open(
    tx: &mut sqlx::PgConnection,
    character: i64,
    row: &OpenQuestRow,
    step: RowStep,
) -> Result<bool, DbError> {
    let [t1, t2, t3, t4, t5] = row.tasks;
    let accepted = row.accepted_at.as_microsecond();
    let expires = row.expires_at.map(Timestamp::as_microsecond);
    let done = match step {
        RowStep::Insert => {
            sqlx::query!(
                "INSERT INTO game.quest_progress
                     (character_id, quest_id, quest_hash, completed, task1, task2, task3, task4,
                      task5, accepted_at, count, expires_at)
                 VALUES ($1, $2, $3, 0, $4, $5, $6, $7, $8,
                         TIMESTAMPTZ 'epoch' + $9::bigint * INTERVAL '1 microsecond', 0,
                         TIMESTAMPTZ 'epoch' + $10::bigint * INTERVAL '1 microsecond')",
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
            .await
        }
        RowStep::Update => {
            sqlx::query!(
                "UPDATE game.quest_progress
                 SET completed = 0, task1 = $4, task2 = $5, task3 = $6, task4 = $7, task5 = $8,
                     accepted_at = TIMESTAMPTZ 'epoch' + $9::bigint * INTERVAL '1 microsecond',
                     expires_at = TIMESTAMPTZ 'epoch' + $10::bigint * INTERVAL '1 microsecond'
                 WHERE character_id = $1 AND quest_id = $2 AND count = $3",
                character,
                row.quest.0,
                row.count,
                t1,
                t2,
                t3,
                t4,
                t5,
                accepted,
                expires,
            )
            .execute(&mut *tx)
            .await
        }
    };
    one_row(done)
}

/// Writes the completion `done` as `step` says; `false`: refused.
async fn finish(
    tx: &mut sqlx::PgConnection,
    character: i64,
    done: &QuestCompletion,
    step: RowStep,
) -> Result<bool, DbError> {
    let accepted = done.accepted_at.as_microsecond();
    let completed = done.completed_at.as_microsecond();
    let repeatable = done.repeatable_at.map(Timestamp::as_microsecond);
    let written = match step {
        RowStep::Insert => {
            sqlx::query!(
                "INSERT INTO game.quest_progress
                     (character_id, quest_id, quest_hash, completed, task1, task2, task3, task4,
                      task5, accepted_at, completed_at, count, repeatable_at,
                      owed_experience, owed_battle_points)
                 VALUES ($1, $2, $3, 1, 0, 0, 0, 0, 0,
                         TIMESTAMPTZ 'epoch' + $4::bigint * INTERVAL '1 microsecond',
                         TIMESTAMPTZ 'epoch' + $5::bigint * INTERVAL '1 microsecond', 1,
                         TIMESTAMPTZ 'epoch' + $6::bigint * INTERVAL '1 microsecond', $7, $8)",
                character,
                done.quest.0,
                done.hash.0,
                accepted,
                completed,
                repeatable,
                done.owed.experience,
                done.owed.battle_points,
            )
            .execute(&mut *tx)
            .await
        }
        RowStep::Update => {
            sqlx::query!(
                "UPDATE game.quest_progress
                 SET completed = 1, count = count + 1,
                     task1 = 0, task2 = 0, task3 = 0, task4 = 0, task5 = 0,
                     accepted_at = TIMESTAMPTZ 'epoch' + $4::bigint * INTERVAL '1 microsecond',
                     completed_at = TIMESTAMPTZ 'epoch' + $5::bigint * INTERVAL '1 microsecond',
                     repeatable_at = TIMESTAMPTZ 'epoch' + $6::bigint * INTERVAL '1 microsecond',
                     expires_at = NULL, owed_experience = $7, owed_battle_points = $8
                 WHERE character_id = $1 AND quest_id = $2 AND count = $3
                   AND owed_experience = 0 AND owed_battle_points = 0",
                character,
                done.quest.0,
                done.count,
                accepted,
                completed,
                repeatable,
                done.owed.experience,
                done.owed.battle_points,
            )
            .execute(&mut *tx)
            .await
        }
    };
    one_row(written)
}

/// Writes `write` in the caller's transaction; `false`: refused ([`QUEST_REFUSED`]), and the caller must
/// roll back.
pub(super) async fn apply(
    tx: &mut sqlx::PgConnection,
    character: i64,
    write: &QuestWrite,
) -> Result<bool, DbError> {
    match write {
        QuestWrite::Accept(row) => {
            let stored = lock(&mut *tx, character, row.quest).await?;
            match accept_step(stored.as_ref(), row) {
                Some(step) => open(&mut *tx, character, row, step).await,
                None => Ok(false),
            }
        }
        QuestWrite::Complete(done) => {
            let stored = lock(&mut *tx, character, done.quest).await?;
            let Some(step) = complete_step(stored.as_ref(), done) else {
                return Ok(false);
            };
            if !finish(&mut *tx, character, done, step).await? {
                return Ok(false);
            }
            if let Some(next) = done.next_spin {
                set_next_spin(&mut *tx, character, next).await?;
            }
            Ok(true)
        }
    }
}

/// Writes the spin `spin` in the caller's transaction; `false`: refused, and the caller must roll back. It
/// may run twice with the same result.
pub(super) async fn apply_spin(
    tx: &mut sqlx::PgConnection,
    character: i64,
    spin: &WheelSpin,
) -> Result<bool, DbError> {
    let stored = lock(&mut *tx, character, spin.row.quest).await?;
    let next = next_spin(&mut *tx, character).await?;
    let step = match spin_step(next, stored.as_ref(), spin) {
        None => return Ok(false),
        Some(SpinStep::Done) => return Ok(true),
        Some(SpinStep::Write(step)) => step,
    };
    if !open(&mut *tx, character, &spin.row, step).await? {
        return Ok(false);
    }
    set_next_spin(&mut *tx, character, spin.next_spin).await?;
    Ok(true)
}

/// The earliest next spin of `character`; `None` before the first one.
pub(super) async fn next_spin(
    tx: &mut sqlx::PgConnection,
    character: i64,
) -> Result<Option<Timestamp>, DbError> {
    let stored = sqlx::query_scalar!(
        "SELECT dynamic_wheel_time FROM game.player_event_timing
         WHERE character_id = $1 AND data_type = $2",
        character,
        WHEEL_TIMING,
    )
    .fetch_optional(&mut *tx)
    .await?;
    stored
        .map(|seconds| {
            Timestamp::from_second(i64::from(seconds))
                .map_err(|_| DbError::StoredValue("dynamic_wheel_time"))
        })
        .transpose()
}

/// Writes the earliest next spin of `character`.
pub(super) async fn set_next_spin(
    tx: &mut sqlx::PgConnection,
    character: i64,
    at: Timestamp,
) -> Result<(), DbError> {
    // Rise's column is an int32: Unix seconds until 2038.
    let seconds =
        i32::try_from(at.as_second()).map_err(|_| DbError::StoredValue("dynamic_wheel_time"))?;
    sqlx::query!(
        "INSERT INTO game.player_event_timing
             (data_type, character_id, dynamic_wheel_time, random_anti_defence_time)
         VALUES ($2, $1, $3, 0)
         ON CONFLICT (character_id, data_type) WHERE character_id IS NOT NULL
         DO UPDATE SET dynamic_wheel_time = excluded.dynamic_wheel_time",
        character,
        WHEEL_TIMING,
        seconds,
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test code")]
mod tests {
    use super::*;

    const QUEST: QuestId = QuestId(7);

    fn at(second: i64) -> Timestamp {
        Timestamp::from_second(second).unwrap()
    }

    fn row(accepted: i64, count: i32) -> OpenQuestRow {
        OpenQuestRow {
            quest: QUEST,
            hash: QuestHash(7),
            tasks: [0; 5],
            accepted_at: at(accepted),
            expires_at: None,
            count,
        }
    }

    fn done(accepted: i64, count: i32) -> QuestCompletion {
        QuestCompletion {
            quest: QUEST,
            hash: QuestHash(7),
            accepted_at: at(accepted),
            count,
            completed_at: at(accepted + 100),
            repeatable_at: None,
            owed: OwedPoints::default(),
            next_spin: None,
        }
    }

    /// Accepted at second 10, or finished at second 20.
    fn stored(completed: bool, count: i32) -> StoredQuest {
        StoredQuest {
            completed,
            count,
            accepted_at: at(10),
            completed_at: (count > 0).then(|| at(20)),
            owed: false,
        }
    }

    #[test]
    fn an_accept_writes_a_new_row_or_over_a_finished_one() {
        for (old, accepted, count, step) in [
            (None, 30, 0, Some(RowStep::Insert)),
            (None, 30, 1, None),
            (Some(stored(true, 1)), 30, 1, Some(RowStep::Update)),
            (Some(stored(true, 1)), 20, 1, None),
            (Some(stored(true, 2)), 30, 1, None),
            (Some(stored(false, 0)), 30, 0, None),
        ] {
            let judged = accept_step(old.as_ref(), &row(accepted, count));
            assert_eq!(judged, step, "{old:?} {accepted} {count}");
        }
    }

    #[test]
    fn a_completion_needs_the_row_memory_knows() {
        let owed = StoredQuest {
            owed: true,
            ..stored(true, 1)
        };
        for (old, accepted, count, step) in [
            // The accept was never saved.
            (None, 10, 0, Some(RowStep::Insert)),
            (Some(stored(true, 1)), 30, 1, Some(RowStep::Update)),
            // It was.
            (Some(stored(false, 0)), 10, 0, Some(RowStep::Update)),
            (Some(stored(false, 1)), 30, 1, Some(RowStep::Update)),
            // The same turn-in once more: finished by the first one.
            (Some(stored(true, 1)), 10, 0, None),
            (Some(stored(true, 1)), 10, 1, None),
            (None, 10, 1, None),
            (Some(stored(false, 0)), 9, 0, None),
            // The points of the last completion are not saved yet.
            (Some(owed), 30, 1, None),
        ] {
            let judged = complete_step(old.as_ref(), &done(accepted, count));
            assert_eq!(judged, step, "{old:?} {accepted} {count}");
        }
    }

    #[test]
    fn a_spin_may_run_twice_and_never_early() {
        let spin = WheelSpin {
            row: row(30, 0),
            known_next: Some(at(25)),
            next_spin: at(1_000),
        };
        let written = StoredQuest {
            accepted_at: at(30),
            ..stored(false, 0)
        };
        for (next, old, step) in [
            (Some(25), None, Some(SpinStep::Write(RowStep::Insert))),
            (Some(1_000), Some(written), Some(SpinStep::Done)),
            // Another spin was written meanwhile, or the row is not this one.
            (Some(1_000), None, None),
            (Some(900), Some(written), None),
            (None, None, None),
            (Some(25), Some(written), None),
        ] {
            assert_eq!(
                spin_step(next.map(at), old.as_ref(), &spin),
                step,
                "{next:?}"
            );
        }
    }
}

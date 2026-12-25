//! The daily quest reset (`game.character_quest_reset`, `game.account_quest_reset`, Phase 5 Task 13): when a
//! character and its account had their last one, and the job that does the next.
//!
//! The day of the reset is written in the transaction that deletes the rows, so neither can be there without
//! the other: a crash gives no second reset and loses none. The job may run twice with the same result
//! ([`super::quest`]).

use jiff::Timestamp;
use ro_util::{AccountId, QuestId};

use super::quest::{QuestCount, QuestJobError, delete, lock, reset_step};
use super::timestamp;
use crate::DbError;

/// The last daily resets a character has to do with; `None`: there was none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct QuestResets {
    /// `character_quest_reset.reset_at`.
    pub character: Option<Timestamp>,
    /// `account_quest_reset.reset_at`.
    pub account: Option<Timestamp>,
}

/// A daily reset of a character.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DailyQuestReset {
    /// The character's rows to delete. Refused whole while one of them is owed something.
    pub quests: Vec<QuestCount>,
    /// When it was done: the new `reset_at` of the scopes below.
    pub at: Timestamp,
    /// It is the reset of the character.
    pub character: bool,
    /// It is the reset of the account as well.
    pub account: Option<AccountQuestReset>,
}

/// The part of a daily reset that concerns every character of an account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountQuestReset {
    /// The account.
    pub account: AccountId,
    /// The quests of the account it clears.
    pub quests: Vec<QuestId>,
    /// Rows from then on stay: the start of the day.
    pub before: Timestamp,
}

/// The last resets of `character` and its `account`.
pub(crate) async fn fetch(
    tx: &mut sqlx::PgConnection,
    character: i64,
    account: i64,
) -> Result<QuestResets, DbError> {
    let row = sqlx::query!(
        r#"SELECT (SELECT (extract(epoch FROM reset_at) * 1000000)::bigint
                   FROM game.character_quest_reset WHERE character_id = $1) AS "character_us?",
                  (SELECT (extract(epoch FROM reset_at) * 1000000)::bigint
                   FROM game.account_quest_reset WHERE account_id = $2) AS "account_us?""#,
        character,
        account,
    )
    .fetch_one(&mut *tx)
    .await?;
    let read = |us: Option<i64>| us.map(|us| timestamp("reset_at", us)).transpose();
    Ok(QuestResets {
        character: read(row.character_us)?,
        account: read(row.account_us)?,
    })
}

/// Carries out `reset` for `character` in the transaction `tx`.
pub(super) async fn run(
    tx: &mut sqlx::PgConnection,
    character: i64,
    reset: &DailyQuestReset,
) -> Result<(), QuestJobError> {
    for known in &reset.quests {
        let stored = lock(&mut *tx, character, known.quest).await?;
        if reset_step(stored, *known)? {
            delete(&mut *tx, character, *known).await?;
        }
    }
    let at = reset.at.as_microsecond();
    if reset.character {
        sqlx::query!(
            "INSERT INTO game.character_quest_reset (character_id, reset_at)
             VALUES ($1, TIMESTAMPTZ 'epoch' + $2::bigint * INTERVAL '1 microsecond')
             ON CONFLICT (character_id) DO UPDATE SET reset_at = EXCLUDED.reset_at",
            character,
            at,
        )
        .execute(&mut *tx)
        .await?;
    }
    if let Some(shared) = &reset.account {
        let quests: Vec<i32> = shared.quests.iter().map(|quest| quest.0).collect();
        // The other characters are not in the game: one character of an account plays at a time, and its
        // last save is behind it. A row that is still owed points stays; its next login gives them.
        sqlx::query!(
            "DELETE FROM game.quest_progress AS q USING game.character AS c
             WHERE c.character_id = q.character_id AND c.account_id = $1 AND c.character_id <> $2
               AND q.quest_id = ANY($3)
               AND GREATEST(q.accepted_at, q.completed_at)
                   < TIMESTAMPTZ 'epoch' + $4::bigint * INTERVAL '1 microsecond'
               AND q.owed_experience = 0 AND q.owed_battle_points = 0",
            shared.account.0,
            character,
            &quests[..],
            shared.before.as_microsecond(),
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!(
            "INSERT INTO game.account_quest_reset (account_id, reset_at)
             VALUES ($1, TIMESTAMPTZ 'epoch' + $2::bigint * INTERVAL '1 microsecond')
             ON CONFLICT (account_id) DO UPDATE SET reset_at = EXCLUDED.reset_at",
            shared.account.0,
            at,
        )
        .execute(&mut *tx)
        .await?;
    }
    Ok(())
}

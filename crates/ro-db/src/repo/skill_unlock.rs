//! The quest skills a character has unlocked (`game.character_skill_quest`, Phase 5 Task 16;
//! `docs/data/tables/character_skill_quest.md`): read with the character's entry, written only by item
//! transactions: the one that takes the price, a change of class, the scroll that moves the skills to
//! another nation. No save names this table, so a late save cannot change it.
//!
//! A row names a skill, and a skill belongs to one class of one nation (`content.skill_quest`). So the rows
//! of every class and nation the character ever had stand side by side, and which of them are open now
//! follows from its present class and nation (K232).

use jiff::Timestamp;

use crate::DbError;

/// How a skill was unlocked (`unlock_source`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SkillUnlockSource {
    /// Paid with item group 1 of its skill quest.
    PrimaryCost,
    /// Paid with item group 2.
    SecondaryCost,
    /// Given free at a change of class, for skills that were open in the class before (K232 (2)).
    ClassChange,
}

impl SkillUnlockSource {
    /// The stored value; a smaller one says more: a paid row is never made a free one.
    pub const fn code(self) -> i16 {
        match self {
            Self::PrimaryCost => 1,
            Self::SecondaryCost => 2,
            Self::ClassChange => 3,
        }
    }

    fn of_stored(code: i16) -> Result<Self, DbError> {
        [Self::PrimaryCost, Self::SecondaryCost, Self::ClassChange]
            .into_iter()
            .find(|source| source.code() == code)
            .ok_or(DbError::StoredValue("unlock_source"))
    }
}

/// An unlocked skill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkillUnlock {
    /// `magic_id`.
    pub magic: i32,
    /// `unlock_source`.
    pub source: SkillUnlockSource,
}

/// A skill of one nation that becomes its counterpart of the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkillMove {
    /// The unlocked skill; its row goes.
    pub from: i32,
    /// Its counterpart, which takes over when and how it was unlocked.
    pub to: i32,
}

/// What an item transaction changes of its character's unlocked skills.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkillUnlockChange {
    /// One skill, paid by the transaction's items and gold.
    Open(SkillUnlock),
    /// Skills given free at a change of class.
    Give(Vec<i32>),
    /// The skills of the old nation move to the new one (the Skill Recovery Scroll, K232 (1)). It must
    /// name **every** row of the old nation, whatever its class: the free rows of a class stand for the
    /// paid ones of another, so a row left behind would be worth its price a second time.
    Move(Vec<SkillMove>),
}

/// The conflict of a skill that is unlocked already: nothing is paid twice.
pub const SKILL_UNLOCKED: &str = "the skill is unlocked already";
/// The conflict of a move of a skill that is not unlocked.
pub const SKILL_NOT_UNLOCKED: &str = "the skill to move is not unlocked";

/// The unlocked skills of `character`, of every class and nation, by number.
pub(crate) async fn fetch(
    tx: &mut sqlx::PgConnection,
    character: i64,
) -> Result<Vec<SkillUnlock>, DbError> {
    let rows = sqlx::query!(
        "SELECT magic_id, unlock_source FROM game.character_skill_quest
         WHERE character_id = $1 ORDER BY magic_id",
        character
    )
    .fetch_all(&mut *tx)
    .await?;
    rows.into_iter()
        .map(|row| {
            Ok(SkillUnlock {
                magic: row.magic_id,
                source: SkillUnlockSource::of_stored(row.unlock_source)?,
            })
        })
        .collect()
}

/// Carries out `change` for `character` at `at`; the conflict that refuses it, if any.
pub(crate) async fn apply(
    tx: &mut sqlx::PgConnection,
    character: i64,
    change: &SkillUnlockChange,
    at: Timestamp,
) -> Result<Result<(), &'static str>, sqlx::Error> {
    match change {
        SkillUnlockChange::Open(unlock) => {
            if !insert(&mut *tx, character, *unlock, at).await? {
                return Ok(Err(SKILL_UNLOCKED));
            }
        }
        SkillUnlockChange::Give(skills) => {
            for magic in skills {
                let unlock = SkillUnlock {
                    magic: *magic,
                    source: SkillUnlockSource::ClassChange,
                };
                if !insert(&mut *tx, character, unlock, at).await? {
                    return Ok(Err(SKILL_UNLOCKED));
                }
            }
        }
        SkillUnlockChange::Move(moves) => {
            for step in moves {
                // One statement: the row goes and its counterpart takes its place. A counterpart that is
                // unlocked already stays, paid when either of the two was.
                let moved = sqlx::query!(
                    "WITH gone AS (
                         DELETE FROM game.character_skill_quest
                         WHERE character_id = $1 AND magic_id = $2
                         RETURNING unlocked_at, unlock_source
                     )
                     INSERT INTO game.character_skill_quest AS s
                         (character_id, magic_id, unlocked_at, unlock_source)
                     SELECT $1, $3, unlocked_at, unlock_source FROM gone
                     ON CONFLICT (character_id, magic_id) DO UPDATE
                         SET unlock_source = LEAST(s.unlock_source, excluded.unlock_source)",
                    character,
                    step.from,
                    step.to,
                )
                .execute(&mut *tx)
                .await?;
                if moved.rows_affected() != 1 {
                    return Ok(Err(SKILL_NOT_UNLOCKED));
                }
            }
        }
    }
    Ok(Ok(()))
}

/// Inserts one row; `false` when the skill was unlocked before.
async fn insert(
    tx: &mut sqlx::PgConnection,
    character: i64,
    unlock: SkillUnlock,
    at: Timestamp,
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query!(
        "INSERT INTO game.character_skill_quest (character_id, magic_id, unlocked_at, unlock_source)
         VALUES ($1, $2, TIMESTAMPTZ 'epoch' + $3::bigint * INTERVAL '1 microsecond', $4)
         ON CONFLICT (character_id, magic_id) DO NOTHING",
        character,
        unlock.magic,
        at.as_microsecond(),
        unlock.source.code(),
    )
    .execute(&mut *tx)
    .await?;
    Ok(done.rows_affected() > 0)
}

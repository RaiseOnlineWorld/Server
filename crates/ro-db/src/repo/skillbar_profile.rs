//! The skill bar profiles of the H menu's Save/Load window (`game.character_skillbar_profile`, game 1010, K414 (5); `docs/data/tables/character_skillbar_profile.md`): up to four saved bars per character, written
//! by the clan socket's `character-shortcuts` when the window asks (K171: a save is rare and must last), never from
//! the tick.
//!
//! A save replaces the whole profile; a save without a shortcut leaves the profile unsaved. The table's checks and
//! the magic foreign key refuse a bad row, and the whole save with it ([`ProfileError`]).

use ro_util::CharacterId;
use sqlx::PgPool;

use super::character::CharacterShortcut;
use super::violated_constraint;
use crate::DbError;

/// The magic foreign key: a shortcut names a skill the build does not have.
const MAGIC_KEY: &str = "character_skillbar_profile_magic_id_fkey";

/// One saved profile of a character.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredProfile {
    /// The profile, 1 to 4.
    pub profile: i16,
    /// Its shortcuts, by bar and slot.
    pub shortcuts: Vec<CharacterShortcut>,
}

/// Why a profile was not written; nothing changed.
#[derive(Debug, thiserror::Error)]
pub enum ProfileError {
    /// A shortcut names a skill that is not in `content.magic`.
    #[error("a shortcut names an unknown skill")]
    UnknownSkill,
    /// The database failed (a profile, bar or slot out of range among them: the caller checks them first).
    #[error(transparent)]
    Db(#[from] DbError),
}

impl From<sqlx::Error> for ProfileError {
    fn from(error: sqlx::Error) -> Self {
        match violated_constraint(&error) {
            Some(MAGIC_KEY) => Self::UnknownSkill,
            _ => Self::Db(DbError::Query(error)),
        }
    }
}

/// The skill bar profiles in Postgres.
#[derive(Debug, Clone)]
pub struct PgSkillBarProfiles {
    pool: PgPool,
}

impl PgSkillBarProfiles {
    /// The profiles of `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Every saved profile of `character`, by profile.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn load(&self, character: CharacterId) -> Result<Vec<StoredProfile>, DbError> {
        let rows = sqlx::query!(
            "SELECT profile, bar, slot, magic_id FROM game.character_skillbar_profile
             WHERE character_id = $1 ORDER BY profile, bar, slot",
            character.0,
        )
        .fetch_all(&self.pool)
        .await?;
        let mut profiles: Vec<StoredProfile> = Vec::new();
        for row in rows {
            let shortcut = CharacterShortcut {
                bar: row.bar,
                slot: row.slot,
                magic_id: row.magic_id,
            };
            match profiles.last_mut() {
                Some(last) if last.profile == row.profile => last.shortcuts.push(shortcut),
                _ => profiles.push(StoredProfile {
                    profile: row.profile,
                    shortcuts: vec![shortcut],
                }),
            }
        }
        Ok(profiles)
    }

    /// Stores `shortcuts` as the profile `profile` of `character`, in place of what it held, in one transaction.
    ///
    /// # Errors
    /// [`ProfileError`].
    pub async fn save(
        &self,
        character: CharacterId,
        profile: i16,
        shortcuts: &[CharacterShortcut],
    ) -> Result<(), ProfileError> {
        let mut tx = self.pool.begin().await.map_err(DbError::from)?;
        sqlx::query!(
            "DELETE FROM game.character_skillbar_profile WHERE character_id = $1 AND profile = $2",
            character.0,
            profile,
        )
        .execute(&mut *tx)
        .await?;
        if !shortcuts.is_empty() {
            let bars: Vec<i16> = shortcuts.iter().map(|s| s.bar).collect();
            let slots: Vec<i16> = shortcuts.iter().map(|s| s.slot).collect();
            let magic_ids: Vec<i32> = shortcuts.iter().map(|s| s.magic_id).collect();
            sqlx::query!(
                r#"INSERT INTO game.character_skillbar_profile (character_id, profile, bar, slot, magic_id)
                   SELECT $1, $2, b, s, m FROM unnest($3::int2[], $4::int2[], $5::int4[]) AS t(b, s, m)"#,
                character.0,
                profile,
                &bars[..],
                &slots[..],
                &magic_ids[..],
            )
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await.map_err(DbError::commit)?;
        Ok(())
    }

    /// Removes the profile `profile` of `character`; removing one that is not saved is no error.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn remove(&self, character: CharacterId, profile: i16) -> Result<(), DbError> {
        sqlx::query!(
            "DELETE FROM game.character_skillbar_profile WHERE character_id = $1 AND profile = $2",
            character.0,
            profile,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}

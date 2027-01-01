//! The stat presets of the H menu's Save/Load window (`game.character_stat_preset`, game 1011, K415 (3);
//! `docs/data/tables/character_stat_preset.md`): up to four saved allocations per character, written by the clan
//! socket's `character-shortcuts` (`action` `stats`) when the window asks (K171: a save is rare and must last), never
//! from the tick.
//!
//! A save replaces the preset. The table's checks refuse a value below 0 or a profile outside 1 to 4 (the caller
//! checks them first).

use ro_util::CharacterId;
use sqlx::PgPool;

use crate::DbError;

/// One saved preset of a character: the five values as the client sent them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredPreset {
    /// The preset, 1 to 4.
    pub profile: i16,
    /// `str`.
    pub strength: i16,
    /// `sta`.
    pub stamina: i16,
    /// `dex`.
    pub dexterity: i16,
    /// `cha`.
    pub charisma: i16,
    /// `int`.
    pub intelligence: i16,
}

/// The stat presets in Postgres.
#[derive(Debug, Clone)]
pub struct PgStatPresets {
    pool: PgPool,
}

impl PgStatPresets {
    /// The presets of `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Every saved preset of `character`, by profile.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn load(&self, character: CharacterId) -> Result<Vec<StoredPreset>, DbError> {
        let rows = sqlx::query!(
            "SELECT profile, strength, stamina, dexterity, charisma, intelligence
             FROM game.character_stat_preset WHERE character_id = $1 ORDER BY profile",
            character.0,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| StoredPreset {
                profile: row.profile,
                strength: row.strength,
                stamina: row.stamina,
                dexterity: row.dexterity,
                charisma: row.charisma,
                intelligence: row.intelligence,
            })
            .collect())
    }

    /// Stores `preset` for `character`, in place of the preset of its profile.
    ///
    /// # Errors
    /// [`DbError`] (a value out of the table's checks among them).
    pub async fn save(&self, character: CharacterId, preset: StoredPreset) -> Result<(), DbError> {
        sqlx::query!(
            "INSERT INTO game.character_stat_preset
                 (character_id, profile, strength, stamina, dexterity, charisma, intelligence, saved_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, now())
             ON CONFLICT (character_id, profile) DO UPDATE SET
                 strength = EXCLUDED.strength, stamina = EXCLUDED.stamina, dexterity = EXCLUDED.dexterity,
                 charisma = EXCLUDED.charisma, intelligence = EXCLUDED.intelligence, saved_at = EXCLUDED.saved_at",
            character.0,
            preset.profile,
            preset.strength,
            preset.stamina,
            preset.dexterity,
            preset.charisma,
            preset.intelligence,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Removes the preset `profile` of `character`; removing one that is not saved is no error.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn remove(&self, character: CharacterId, profile: i16) -> Result<(), DbError> {
        sqlx::query!(
            "DELETE FROM game.character_stat_preset WHERE character_id = $1 AND profile = $2",
            character.0,
            profile,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}

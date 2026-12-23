//! The professions of a character (`game.character_profession`, Rise `PlayerCraftInfo` of
//! `PlayerControllerNative.PlayerCraftArrayDb`; `docs/data/tables/character_profession.md`; plan Phase 4
//! Task 32): read with the character's entry and replaced by its saves, in the save's transaction.

use jiff::Timestamp;

use super::timestamp;
use crate::DbError;

/// One profession of a character: its experience (`cXP`) and the end of its crafting cooldown
/// (`TimeDuration`, K207 (5)).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CharacterProfession {
    /// The profession (`CraftSytemType` value).
    pub crafting_type: i16,
    /// The experience, not negative.
    pub experience: i64,
    /// When the crafting cooldown ends; `None` = no cooldown.
    pub cooldown_ends_at: Option<Timestamp>,
}

/// The professions of `character`, ordered by profession.
pub(crate) async fn fetch(
    tx: &mut sqlx::PgConnection,
    character: i64,
) -> Result<Vec<CharacterProfession>, DbError> {
    let rows = sqlx::query!(
        r#"SELECT crafting_type, experience,
                  (extract(epoch FROM cooldown_ends_at) * 1000000)::bigint AS "cooldown_us?"
           FROM game.character_profession WHERE character_id = $1 ORDER BY crafting_type"#,
        character
    )
    .fetch_all(&mut *tx)
    .await?;
    rows.into_iter()
        .map(|r| {
            Ok(CharacterProfession {
                crafting_type: r.crafting_type,
                experience: r.experience,
                cooldown_ends_at: r
                    .cooldown_us
                    .map(|us| timestamp("cooldown_ends_at", us))
                    .transpose()?,
            })
        })
        .collect()
}

/// Replaces the professions of `character`: every row goes, the given ones are written (the primary key
/// refuses a profession given twice, and the whole save with it).
pub(crate) async fn replace(
    tx: &mut sqlx::PgConnection,
    character: i64,
    professions: &[CharacterProfession],
) -> Result<(), DbError> {
    sqlx::query!(
        "DELETE FROM game.character_profession WHERE character_id = $1",
        character
    )
    .execute(&mut *tx)
    .await?;
    if professions.is_empty() {
        return Ok(());
    }
    let types: Vec<i16> = professions.iter().map(|p| p.crafting_type).collect();
    let experience: Vec<i64> = professions.iter().map(|p| p.experience).collect();
    let cooldowns: Vec<Option<i64>> = professions
        .iter()
        .map(|p| p.cooldown_ends_at.map(|at| at.as_microsecond()))
        .collect();
    sqlx::query!(
        r#"INSERT INTO game.character_profession
               (character_id, crafting_type, experience, cooldown_ends_at)
           SELECT $1, t, x, TIMESTAMPTZ 'epoch' + c * INTERVAL '1 microsecond'
           FROM unnest($2::int2[], $3::int8[], $4::int8[]) AS u(t, x, c)"#,
        character,
        &types[..],
        &experience[..],
        &cooldowns[..] as &[Option<i64>],
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

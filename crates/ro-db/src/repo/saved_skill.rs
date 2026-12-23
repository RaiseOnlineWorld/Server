//! The saved buffs of a character (`game.character_saved_skill`, Rise
//! `PlayerControllerNative.m_savedMagicMapDb`; `docs/data/tables/character_saved_skill.md`; plan
//! Phase 3 Task 28): read with the character's entry and replaced by its final save, in the save's
//! transaction.

use jiff::Timestamp;

use super::timestamp;
use crate::DbError;

/// One saved buff: the skill and the instant it ends (`expires_at`; that the stored instant is the
/// end, so that time runs while the character is offline, is the table's guessed reading).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SavedSkill {
    /// The skill (`content.magic.magic_id`).
    pub magic_id: i32,
    /// When the buff ends.
    pub expires_at: Timestamp,
}

/// The saved buffs of `character`, ordered by skill.
pub(crate) async fn fetch(
    tx: &mut sqlx::PgConnection,
    character: i64,
) -> Result<Vec<SavedSkill>, DbError> {
    let rows = sqlx::query!(
        r#"SELECT magic_id,
                  (extract(epoch FROM expires_at) * 1000000)::bigint AS "expires_us!"
           FROM game.character_saved_skill WHERE character_id = $1 ORDER BY magic_id"#,
        character
    )
    .fetch_all(&mut *tx)
    .await?;
    rows.into_iter()
        .map(|r| {
            Ok(SavedSkill {
                magic_id: r.magic_id,
                expires_at: timestamp("expires_at", r.expires_us)?,
            })
        })
        .collect()
}

/// Replaces the saved buffs of `character`: every row goes, the given ones are written (the magic
/// foreign key and the primary key refuse a bad row, and the whole save with it).
pub(crate) async fn replace(
    tx: &mut sqlx::PgConnection,
    character: i64,
    saved: &[SavedSkill],
) -> Result<(), DbError> {
    sqlx::query!(
        "DELETE FROM game.character_saved_skill WHERE character_id = $1",
        character
    )
    .execute(&mut *tx)
    .await?;
    if saved.is_empty() {
        return Ok(());
    }
    let magic_ids: Vec<i32> = saved.iter().map(|s| s.magic_id).collect();
    let expires: Vec<i64> = saved
        .iter()
        .map(|s| s.expires_at.as_microsecond())
        .collect();
    sqlx::query!(
        r#"INSERT INTO game.character_saved_skill (character_id, magic_id, expires_at)
           SELECT $1, m, TIMESTAMPTZ 'epoch' + e * INTERVAL '1 microsecond'
           FROM unnest($2::int4[], $3::int8[]) AS t(m, e)"#,
        character,
        &magic_ids[..],
        &expires[..],
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

//! The player helper's time (`game.character_helper`, Phase 4 Task 33, K211;
//! `docs/data/tables/character_helper.md`).
//!
//! Two writers, two sets of columns: the item transaction that uses a Magic Puppet or a Power Up up adds
//! to what was bought ([`charge`]), the character save writes what was used and the rest of the row
//! ([`store`]). So a save built before a purchase never takes it back, whether the server learnt the
//! outcome of the purchase or not, and a purchase is counted exactly when its item is gone.

use jiff::Timestamp;

use super::timestamp;
use crate::DbError;

/// The stored time of a character; all zero without a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CharacterHelper {
    /// `magic_puppet_bought_seconds`.
    pub magic_puppet_bought_s: i64,
    /// `power_up_bought_seconds`.
    pub power_up_bought_s: i64,
    /// What the save writes.
    pub spent: CharacterHelperSave,
}

/// The part of the row a character save writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CharacterHelperSave {
    /// `period_started_at`.
    pub period_started_at: Option<Timestamp>,
    /// `magic_puppet_used_seconds`: clamped to what was bought.
    pub magic_puppet_used_s: i64,
    /// `power_up_used_seconds`: clamped to what was bought.
    pub power_up_used_s: i64,
    /// `free_left_seconds`.
    pub free_left_s: i32,
    /// `magic_puppet_day_left_seconds`.
    pub magic_puppet_day_left_s: i32,
    /// `power_up_day_left_seconds`.
    pub power_up_day_left_s: i32,
    /// `used_today_seconds`.
    pub used_today_s: i32,
}

/// The time an item transaction adds for the item it uses up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HelperCharge {
    /// Seconds of Magic Puppet time, not negative.
    pub magic_puppet_s: i64,
    /// Seconds of Power Up time, not negative.
    pub power_up_s: i64,
}

/// The time of `character`.
pub(crate) async fn fetch(
    tx: &mut sqlx::PgConnection,
    character: i64,
) -> Result<CharacterHelper, DbError> {
    let row = sqlx::query!(
        r#"SELECT (extract(epoch FROM period_started_at) * 1000000)::bigint AS "started_us?",
                  magic_puppet_bought_seconds, magic_puppet_used_seconds,
                  power_up_bought_seconds, power_up_used_seconds,
                  free_left_seconds, magic_puppet_day_left_seconds,
                  power_up_day_left_seconds, used_today_seconds
           FROM game.character_helper WHERE character_id = $1"#,
        character
    )
    .fetch_optional(&mut *tx)
    .await?;
    let Some(r) = row else {
        return Ok(CharacterHelper::default());
    };
    Ok(CharacterHelper {
        magic_puppet_bought_s: r.magic_puppet_bought_seconds,
        power_up_bought_s: r.power_up_bought_seconds,
        spent: CharacterHelperSave {
            period_started_at: r
                .started_us
                .map(|us| timestamp("period_started_at", us))
                .transpose()?,
            magic_puppet_used_s: r.magic_puppet_used_seconds,
            power_up_used_s: r.power_up_used_seconds,
            free_left_s: r.free_left_seconds,
            magic_puppet_day_left_s: r.magic_puppet_day_left_seconds,
            power_up_day_left_s: r.power_up_day_left_seconds,
            used_today_s: r.used_today_seconds,
        },
    })
}

/// Logs a save that spent more than was bought; the row takes what was bought.
pub(crate) fn note_clamped(character: i64, clamped: bool) {
    if clamped {
        tracing::error!(
            character_id = character,
            "helper time used beyond what was bought; the save was clamped"
        );
    }
}

/// Writes `save` for `character` (in the save's transaction). What was used never passes what was
/// bought: it is clamped and logged, so the save itself never fails for it.
pub(crate) async fn store(
    tx: &mut sqlx::PgConnection,
    character: i64,
    save: &CharacterHelperSave,
) -> Result<(), DbError> {
    sqlx::query!(
        "INSERT INTO game.character_helper (character_id) VALUES ($1) ON CONFLICT DO NOTHING",
        character
    )
    .execute(&mut *tx)
    .await?;
    let clamped = sqlx::query_scalar!(
        r#"UPDATE game.character_helper SET
               period_started_at = TIMESTAMPTZ 'epoch' + $2::int8 * INTERVAL '1 microsecond',
               magic_puppet_used_seconds = GREATEST(0, LEAST($3::int8, magic_puppet_bought_seconds)),
               power_up_used_seconds = GREATEST(0, LEAST($4::int8, power_up_bought_seconds)),
               free_left_seconds = $5, magic_puppet_day_left_seconds = $6,
               power_up_day_left_seconds = $7, used_today_seconds = $8
           WHERE character_id = $1
           RETURNING ($3 > magic_puppet_bought_seconds OR $4 > power_up_bought_seconds) AS "clamped!""#,
        character,
        save.period_started_at.map(Timestamp::as_microsecond),
        save.magic_puppet_used_s,
        save.power_up_used_s,
        save.free_left_s,
        save.magic_puppet_day_left_s,
        save.power_up_day_left_s,
        save.used_today_s,
    )
    .fetch_one(&mut *tx)
    .await?;
    note_clamped(character, clamped);
    Ok(())
}

/// Adds `charge` to what `character` bought (in the item transaction's own transaction).
pub(crate) async fn charge(
    tx: &mut sqlx::PgConnection,
    character: i64,
    charge: HelperCharge,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO game.character_helper AS h
             (character_id, magic_puppet_bought_seconds, power_up_bought_seconds)
         VALUES ($1, $2, $3)
         ON CONFLICT (character_id) DO UPDATE SET
             magic_puppet_bought_seconds =
                 h.magic_puppet_bought_seconds + excluded.magic_puppet_bought_seconds,
             power_up_bought_seconds = h.power_up_bought_seconds + excluded.power_up_bought_seconds",
        character,
        charge.magic_puppet_s,
        charge.power_up_s,
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

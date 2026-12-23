//! What the server knows better than the imported skills (K52: the import never writes these tables): the
//! effect rows the build lacks (`content.magic_effect_row_copy`, K244 (2)) and the chances that stand in for
//! `content.magic.success_rate` (`content.magic_server_setting`, K244 (1)). Every one is `guessed`.

use sqlx::PgConnection;

use super::invalid_text;
use crate::ContentError;
use crate::magic::{MagicBase, MagicId, RawSuccessRate};
use crate::magic_effect::EffectRows;

/// Gives each skill of `content.magic_effect_row_copy` the effect row it lacks: the one of the skill it
/// names. A row of its own wins; a copy whose source is not there adds nothing.
pub(super) async fn copy_missing_rows(
    conn: &mut PgConnection,
    effects: &mut EffectRows,
) -> Result<(), ContentError> {
    /// `effect_type` of `content.magic_type_2`.
    const ARROW: i16 = 2;
    /// `effect_type` of `content.magic_type_3`.
    const VITAL: i16 = 3;
    /// `effect_type` of `content.magic_type_4`.
    const BUFF: i16 = 4;
    for r in sqlx::query!(
        "SELECT magic_id, effect_type, copied_from_magic_id FROM content.magic_effect_row_copy \
         ORDER BY magic_id, effect_type"
    )
    .fetch_all(conn)
    .await?
    {
        let (skill, twin) = (MagicId(r.magic_id), MagicId(r.copied_from_magic_id));
        match r.effect_type {
            ARROW => add_copy(&mut effects.arrow, skill, twin, |row| &mut row.magic_id),
            VITAL => add_copy(&mut effects.vital, skill, twin, |row| &mut row.magic_id),
            BUFF => add_copy(&mut effects.buff, skill, twin, |row| &mut row.magic_id),
            other => {
                return Err(invalid_text(
                    "magic_effect_row_copy",
                    "effect_type",
                    &other.to_string(),
                ));
            }
        }
    }
    Ok(())
}

/// Adds to `rows` the row of `twin` under the number of `skill`, unless `skill` has one.
fn add_copy<T: Copy>(
    rows: &mut Vec<T>,
    skill: MagicId,
    twin: MagicId,
    id: impl Fn(&mut T) -> &mut MagicId,
) {
    let row_of = |wanted: MagicId| {
        rows.iter().copied().find(|row| {
            let mut row = *row;
            *id(&mut row) == wanted
        })
    };
    if row_of(skill).is_some() {
        return;
    }
    if let Some(mut row) = row_of(twin) {
        *id(&mut row) = skill;
        rows.push(row);
    }
}

/// Puts the chances of `content.magic_server_setting` in the place of the imported ones.
pub(super) async fn set_success_rates(
    conn: &mut PgConnection,
    bases: &mut [MagicBase],
) -> Result<(), ContentError> {
    for r in sqlx::query!(
        "SELECT magic_id, success_rate_percent AS \"success_rate_percent!\" \
         FROM content.magic_server_setting WHERE success_rate_percent IS NOT NULL ORDER BY magic_id"
    )
    .fetch_all(conn)
    .await?
    {
        let skill = bases.iter_mut().find(|b| b.magic_id.0 == r.magic_id);
        if let Some(base) = skill {
            base.success_rate = RawSuccessRate(r.success_rate_percent);
        }
    }
    Ok(())
}

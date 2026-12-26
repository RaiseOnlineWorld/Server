//! Loading the mechanic settings (`content.mechanic_setting`, D-7), the shield defence share per
//! class (`content.class_reduce`) and the bonus limits (`content.bonus_max_limit`).

use sqlx::PgConnection;

use super::enum_value;
use crate::ContentError;
use crate::character::{BonusLimitTable, ClassReduceTable};
use crate::mechanic::{EventSettingKey, EventSettings, MechanicRow, MechanicSettings};

/// Every row of `content.mechanic_setting`, checked against [`crate::MechanicKey`] and
/// [`EventSettingKey`]: a missing key,
/// an unknown key, a wrong unit or a value outside its range stops the boot.
pub(super) async fn read_mechanics(
    conn: &mut PgConnection,
) -> Result<(MechanicSettings, EventSettings), ContentError> {
    let rows: Vec<MechanicRow> = sqlx::query!(
        "SELECT setting_key, value::text AS \"value!\", unit, status \
         FROM content.mechanic_setting ORDER BY setting_key"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| MechanicRow {
        key: r.setting_key,
        value: r.value,
        unit: r.unit,
        status: r.status,
    })
    .collect();
    let (events, mechanics): (Vec<MechanicRow>, Vec<MechanicRow>) = rows
        .into_iter()
        .partition(|row| EventSettingKey::parse(&row.key).is_some());
    let refused = |(key, problem)| ContentError::MechanicSetting { key, problem };
    Ok((
        MechanicSettings::from_rows(&mechanics).map_err(refused)?,
        EventSettings::from_rows(&events).map_err(refused)?,
    ))
}

/// `content.class_reduce`, keyed by `CharacterClass` (`class_reduce.md` 2c).
pub(super) async fn read_class_reduce(
    conn: &mut PgConnection,
) -> Result<ClassReduceTable, ContentError> {
    let rows = sqlx::query!(
        "SELECT class_type, shield_defense_rate_percent FROM content.class_reduce \
         ORDER BY class_type"
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        out.push((
            enum_value("class_reduce", "class_type", r.class_type)?,
            r.shield_defense_rate_percent,
        ));
    }
    Ok(ClassReduceTable::new(out))
}

/// `content.bonus_max_limit`.
pub(super) async fn read_bonus_limits(
    conn: &mut PgConnection,
) -> Result<BonusLimitTable, ContentError> {
    let rows =
        sqlx::query!("SELECT limit_type, value FROM content.bonus_max_limit ORDER BY limit_type")
            .fetch_all(&mut *conn)
            .await?;
    Ok(BonusLimitTable::new(
        rows.into_iter().map(|r| (r.limit_type, r.value)),
    ))
}

//! Loading the premium kinds and their experience bands.

use sqlx::PgConnection;

use super::unsigned;
use crate::premium::{PremiumExpBand, PremiumKind, PremiumRow, PremiumTable};
use crate::{ContentError, InvalidValue};

const TABLE: &str = "premium_type";

/// A stored whole percent as the `u16` the client's bodies read it in.
fn percent(table: &'static str, column: &'static str, value: i32) -> Result<u16, ContentError> {
    u16::try_from(value).map_err(|_| ContentError::InvalidValue {
        table,
        column,
        value: InvalidValue::Number(i64::from(value)),
    })
}

/// A stored premium kind as the byte the wire carries.
fn kind(table: &'static str, value: i16) -> Result<PremiumKind, ContentError> {
    u8::try_from(value)
        .map(PremiumKind)
        .map_err(|_| ContentError::InvalidValue {
            table,
            column: "premium_type",
            value: InvalidValue::Number(i64::from(value)),
        })
}

/// Two bands of one kind that share a level but not the percent: the lookup would silently take the
/// first. It cannot come from the client's rows; a changed band, or a client build that numbers its
/// rows anew under one, can.
fn check_bands(bands: &[PremiumExpBand]) -> Result<(), ContentError> {
    for (index, band) in bands.iter().enumerate() {
        let clash = bands.iter().skip(index.saturating_add(1)).any(|other| {
            other.kind == band.kind
                && other.percent != band.percent
                && other.minimum_level <= band.maximum_level
                && band.minimum_level <= other.maximum_level
        });
        if clash {
            return Err(ContentError::InvalidValue {
                table: "premium_exp",
                column: "minimum_level",
                value: InvalidValue::Text(format!(
                    "levels {} to {} of premium {} in two bands",
                    band.minimum_level, band.maximum_level, band.kind.0
                )),
            });
        }
    }
    Ok(())
}

/// An override that changes no imported row: the decided value would be lost without a word, so the
/// server does not start (K189: the decided values survive every import).
async fn check_overrides(conn: &mut PgConnection) -> Result<(), ContentError> {
    let stray = sqlx::query!(
        r#"SELECT 'premium_type' AS "table!", 'premium_type' AS "key!", o.premium_type::int AS "id!"
           FROM content.premium_type_override AS o
           WHERE NOT EXISTS (SELECT FROM content.premium_type AS p WHERE p.premium_type = o.premium_type)
           UNION ALL
           SELECT 'premium_exp', 'premium_exp_id', o.premium_exp_id
           FROM content.premium_exp_override AS o
           WHERE NOT EXISTS
               (SELECT FROM content.premium_exp AS p WHERE p.premium_exp_id = o.premium_exp_id)
           ORDER BY 1 DESC, 3
           LIMIT 1"#
    )
    .fetch_optional(&mut *conn)
    .await?;
    match stray {
        None => Ok(()),
        Some(row) => Err(ContentError::OverrideWithoutRow {
            table: row.table,
            key: row.key,
            id: row.id,
        }),
    }
}

/// `content.premium_type` and `content.premium_exp`, each value replaced by the one of its override
/// table where that has one (K52, K189). A negative value is refused: it would turn a
/// bonus into a loss or a discount into a surcharge.
pub(super) async fn read_premiums(conn: &mut PgConnection) -> Result<PremiumTable, ContentError> {
    /// The value of a percent column of row `r`.
    macro_rules! pct {
        ($r:ident, $column:ident) => {
            percent(TABLE, stringify!($column), $r.$column)?
        };
    }
    /// The value of a count or duration column of row `r`.
    macro_rules! count {
        ($r:ident, $column:ident) => {
            unsigned(TABLE, stringify!($column), $r.$column)?
        };
    }
    check_overrides(conn).await?;
    let stored = sqlx::query!(
        r#"SELECT p.premium_type AS "premium_type!",
           COALESCE(o.experience_restore_percent, p.experience_restore_percent) AS "experience_restore_percent!",
           COALESCE(o.noah_percent, p.noah_percent) AS "noah_percent!",
           COALESCE(o.drop_percent, p.drop_percent) AS "drop_percent!",
           COALESCE(o.bonus_loyalty, p.bonus_loyalty) AS "bonus_loyalty!",
           COALESCE(o.repair_discount_percent, p.repair_discount_percent) AS "repair_discount_percent!",
           COALESCE(o.item_sell_percent, p.item_sell_percent) AS "item_sell_percent!",
           COALESCE(o.upgrade_cost_discount_percent, p.upgrade_cost_discount_percent) AS "upgrade_cost_discount_percent!",
           COALESCE(o.teleport_cost_discount_percent, p.teleport_cost_discount_percent) AS "teleport_cost_discount_percent!",
           COALESCE(o.rune_cost_discount_percent, p.rune_cost_discount_percent) AS "rune_cost_discount_percent!",
           COALESCE(o.crafting_cost_discount_percent, p.crafting_cost_discount_percent) AS "crafting_cost_discount_percent!",
           COALESCE(o.free_stat_redistribution, p.free_stat_redistribution) AS "free_stat_redistribution!",
           COALESCE(o.free_skill_redistribution, p.free_skill_redistribution) AS "free_skill_redistribution!",
           COALESCE(o.maximum_weight_bonus_percent, p.maximum_weight_bonus_percent) AS "maximum_weight_bonus_percent!",
           COALESCE(o.auction_house_usage_limit, p.auction_house_usage_limit) AS "auction_house_usage_limit!",
           COALESCE(o.auction_house_expiration_hours, p.auction_house_expiration_hours) AS "auction_house_expiration_hours!",
           COALESCE(o.daily_row_assistant_gift_hours, p.daily_row_assistant_gift_hours) AS "daily_row_assistant_gift_hours!",
           COALESCE(o.solace_item_bonus_percent, p.solace_item_bonus_percent) AS "solace_item_bonus_percent!",
           COALESCE(o.crafting_mix_speed_bonus_percent, p.crafting_mix_speed_bonus_percent) AS "crafting_mix_speed_bonus_percent!",
           COALESCE(o.crafting_mix_experience_bonus_percent, p.crafting_mix_experience_bonus_percent) AS "crafting_mix_experience_bonus_percent!",
           COALESCE(o.gathering_turn_rate_bonus_percent, p.gathering_turn_rate_bonus_percent) AS "gathering_turn_rate_bonus_percent!",
           COALESCE(o.gathering_experience_percent_bonus, p.gathering_experience_percent_bonus) AS "gathering_experience_percent_bonus!",
           COALESCE(o.gathering_different_tick_rate_seconds, p.gathering_different_tick_rate_seconds) AS "gathering_different_tick_rate_seconds!",
           COALESCE(o.gathering_teleport_skill_tick_rate_seconds, p.gathering_teleport_skill_tick_rate_seconds) AS "gathering_teleport_skill_tick_rate_seconds!",
           COALESCE(o.gathering_channel_change_tick_rate_seconds, p.gathering_channel_change_tick_rate_seconds) AS "gathering_channel_change_tick_rate_seconds!",
           COALESCE(o.crafting_cooldown_reduce_percent, p.crafting_cooldown_reduce_percent) AS "crafting_cooldown_reduce_percent!",
           COALESCE(o.fishing_speed_rate_bonus_percent, p.fishing_speed_rate_bonus_percent) AS "fishing_speed_rate_bonus_percent!",
           COALESCE(o.fishing_experience_bonus_percent, p.fishing_experience_bonus_percent) AS "fishing_experience_bonus_percent!",
           COALESCE(o.fishing_success_rate_bonus_percent, p.fishing_success_rate_bonus_percent) AS "fishing_success_rate_bonus_percent!",
           COALESCE(o.gathering_double_drop_rate_bonus_percent, p.gathering_double_drop_rate_bonus_percent) AS "gathering_double_drop_rate_bonus_percent!",
           COALESCE(o.gathering_double_experience_rate_bonus_percent, p.gathering_double_experience_rate_bonus_percent) AS "gathering_double_experience_rate_bonus_percent!",
           COALESCE(o.crafting_double_experience_rate_bonus_percent, p.crafting_double_experience_rate_bonus_percent) AS "crafting_double_experience_rate_bonus_percent!"
           FROM content.premium_type AS p
           LEFT JOIN content.premium_type_override AS o USING (premium_type)
           ORDER BY p.premium_type"#
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut rows = Vec::with_capacity(stored.len());
    for r in stored {
        if r.bonus_loyalty < 0 {
            return Err(ContentError::InvalidValue {
                table: TABLE,
                column: "bonus_loyalty",
                value: InvalidValue::Number(r.bonus_loyalty),
            });
        }
        let row = PremiumRow {
            experience_restore_percent: pct!(r, experience_restore_percent),
            noah_percent: pct!(r, noah_percent),
            drop_percent: pct!(r, drop_percent),
            bonus_loyalty: r.bonus_loyalty,
            repair_discount_percent: pct!(r, repair_discount_percent),
            item_sell_percent: pct!(r, item_sell_percent),
            upgrade_cost_discount_percent: pct!(r, upgrade_cost_discount_percent),
            teleport_cost_discount_percent: pct!(r, teleport_cost_discount_percent),
            rune_cost_discount_percent: pct!(r, rune_cost_discount_percent),
            crafting_cost_discount_percent: pct!(r, crafting_cost_discount_percent),
            free_stat_redistribution: r.free_stat_redistribution == 1,
            free_skill_redistribution: r.free_skill_redistribution == 1,
            maximum_weight_bonus_percent: pct!(r, maximum_weight_bonus_percent),
            auction_house_usage_limit: count!(r, auction_house_usage_limit),
            auction_house_expiration_hours: count!(r, auction_house_expiration_hours),
            daily_row_assistant_gift_hours: count!(r, daily_row_assistant_gift_hours),
            solace_item_bonus_percent: pct!(r, solace_item_bonus_percent),
            crafting_mix_speed_bonus_percent: pct!(r, crafting_mix_speed_bonus_percent),
            crafting_mix_experience_bonus_percent: pct!(r, crafting_mix_experience_bonus_percent),
            gathering_turn_rate_bonus_percent: pct!(r, gathering_turn_rate_bonus_percent),
            gathering_experience_percent_bonus: pct!(r, gathering_experience_percent_bonus),
            gathering_different_tick_rate_seconds: count!(r, gathering_different_tick_rate_seconds),
            gathering_teleport_skill_tick_rate_seconds: count!(
                r,
                gathering_teleport_skill_tick_rate_seconds
            ),
            gathering_channel_change_tick_rate_seconds: count!(
                r,
                gathering_channel_change_tick_rate_seconds
            ),
            crafting_cooldown_reduce_percent: pct!(r, crafting_cooldown_reduce_percent),
            fishing_speed_rate_bonus_percent: pct!(r, fishing_speed_rate_bonus_percent),
            fishing_experience_bonus_percent: pct!(r, fishing_experience_bonus_percent),
            fishing_success_rate_bonus_percent: pct!(r, fishing_success_rate_bonus_percent),
            gathering_double_drop_rate_bonus_percent: pct!(
                r,
                gathering_double_drop_rate_bonus_percent
            ),
            gathering_double_experience_rate_bonus_percent: pct!(
                r,
                gathering_double_experience_rate_bonus_percent
            ),
            crafting_double_experience_rate_bonus_percent: pct!(
                r,
                crafting_double_experience_rate_bonus_percent
            ),
        };
        rows.push((kind(TABLE, r.premium_type)?, row));
    }
    let bands = sqlx::query!(
        r#"SELECT COALESCE(o.premium_type, p.premium_type) AS "premium_type!",
                  COALESCE(o.minimum_level, p.minimum_level) AS "minimum_level!",
                  COALESCE(o.maximum_level, p.maximum_level) AS "maximum_level!",
                  COALESCE(o.percent, p.percent) AS "percent!"
           FROM content.premium_exp AS p
           LEFT JOIN content.premium_exp_override AS o USING (premium_exp_id)
           ORDER BY p.premium_exp_id"#
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| {
        Ok(PremiumExpBand {
            kind: kind("premium_exp", r.premium_type)?,
            minimum_level: i32::from(r.minimum_level),
            maximum_level: i32::from(r.maximum_level),
            percent: percent("premium_exp", "percent", r.percent)?,
        })
    })
    .collect::<Result<Vec<_>, ContentError>>()?;
    check_bands(&bands)?;
    Ok(PremiumTable::new(rows, bands))
}

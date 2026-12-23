//! Loading the awake levels with their requirements and bonuses (Phase 4 Task 27, [`crate::awake`]).

use std::collections::BTreeMap;

use ro_util::ItemId;
use sqlx::PgConnection;

use crate::ContentError;
use crate::awake::{AwakeBonus, AwakeBonusList, AwakeRequirement, AwakeRow, AwakeTable};

use super::{enum_value, invalid_text};

const BONUS: &str = "awake_level_bonus";

pub(super) async fn read_awake(conn: &mut PgConnection) -> Result<AwakeTable, ContentError> {
    let levels = sqlx::query!(
        "SELECT awake_level, main_character_level, is_active FROM content.awake_level \
         ORDER BY awake_level"
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut rows: BTreeMap<i32, AwakeRow> = levels
        .into_iter()
        .map(|r| {
            (
                r.awake_level,
                AwakeRow {
                    main_character_level: r.main_character_level,
                    is_active: r.is_active,
                    required: Vec::new(),
                    bonuses: BTreeMap::new(),
                },
            )
        })
        .collect();
    // The foreign keys of both child tables name `content.awake_level`, so every child finds its row.
    let required = sqlx::query!(
        "SELECT awake_level, item_id, amount FROM content.awake_level_required_item \
         ORDER BY awake_level, position"
    )
    .fetch_all(&mut *conn)
    .await?;
    for r in required {
        if let Some(row) = rows.get_mut(&r.awake_level) {
            row.required.push(AwakeRequirement {
                item: ItemId(r.item_id),
                amount: r.amount,
            });
        }
    }
    let bonuses = sqlx::query!(
        "SELECT awake_level, bonus_list, bonus_type, bonus_value FROM content.awake_level_bonus \
         ORDER BY awake_level, bonus_list, position"
    )
    .fetch_all(&mut *conn)
    .await?;
    for r in bonuses {
        let list = AwakeBonusList::parse(&r.bonus_list)
            .ok_or_else(|| invalid_text(BONUS, "bonus_list", &r.bonus_list))?;
        let bonus = AwakeBonus {
            kind: enum_value(BONUS, "bonus_type", r.bonus_type)?,
            value: r.bonus_value,
        };
        if let Some(row) = rows.get_mut(&r.awake_level) {
            row.bonuses.entry(list).or_default().push(bonus);
        }
    }
    Ok(AwakeTable::new(rows))
}

//! Loading the spin board (Phase 7 Task 28, [`crate::spin_board`]). The rows are read as they are stored;
//! [`SpinBoardTable`] checks them.

use ro_util::ItemId;
use sqlx::PgConnection;

use crate::spin_board::{PrizeKind, SpinBoardTable, SpinGroupRow, SpinItemRow};
use crate::{ContentError, ItemTable};

/// Every wheel with what lies on it.
pub(super) async fn read_spin_board(
    conn: &mut PgConnection,
    items: &ItemTable,
) -> Result<SpinBoardTable, ContentError> {
    let groups = sqlx::query!(
        "SELECT group_type, group_name, price_type, price, required_empty_weight, requires_premium, \
             required_level, daily_spin_limit, is_enabled \
         FROM content.spin_board_group ORDER BY group_type"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| SpinGroupRow {
        group_type: r.group_type,
        group_name: r.group_name,
        price_type: r.price_type,
        price: r.price,
        required_empty_weight: r.required_empty_weight,
        requires_premium: r.requires_premium,
        required_level: r.required_level,
        daily_spin_limit: r.daily_spin_limit,
        is_enabled: r.is_enabled,
    })
    .collect();
    let rows: Vec<SpinItemRow> = sqlx::query!(
        "SELECT group_type, item_number, item_id, item_count, duration, drop_weight \
         FROM content.spin_board_item ORDER BY group_type, item_number"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| SpinItemRow {
        group_type: r.group_type,
        item_number: r.item_number,
        item: ItemId(r.item_id),
        item_count: r.item_count,
        duration: r.duration,
        drop_weight: r.drop_weight,
    })
    .collect();
    Ok(SpinBoardTable::new(groups, &rows, |item| {
        let def = items.get(item)?;
        if def.is_pseudo() {
            return Some(PrizeKind::Amount);
        }
        items.is_reachable(item).then(|| PrizeKind::Item {
            per_slot: def.stack_limit().unwrap_or(1),
        })
    })?)
}

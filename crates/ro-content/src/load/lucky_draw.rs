//! Loading the lucky draws (Phase 7 Task 30a, [`crate::lucky_draw`]). The rows are read as they are stored;
//! [`LuckyDrawTable`] checks them.

use ro_util::ItemId;
use sqlx::PgConnection;

use crate::lucky_draw::{
    COIN_ITEM, LuckyDrawCostRow, LuckyDrawId, LuckyDrawRewardRow, LuckyDrawRow, LuckyDrawTable,
};
use crate::{ContentError, ItemTable};

/// Every lucky draw with its price and its prizes.
pub(super) async fn read_lucky_draws(
    conn: &mut PgConnection,
    items: &ItemTable,
) -> Result<LuckyDrawTable, ContentError> {
    let draws = sqlx::query!(
        "SELECT lucky_draw_id, title, schedule_number, ticket_cooldown_seconds, minimum_participants, \
             maximum_participants, maximum_tickets_per_player, duration_minutes, is_enabled \
         FROM content.lucky_draw ORDER BY lucky_draw_id"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| LuckyDrawRow {
        draw: LuckyDrawId(r.lucky_draw_id),
        title: r.title,
        schedule_number: r.schedule_number,
        ticket_cooldown_seconds: r.ticket_cooldown_seconds,
        minimum_participants: r.minimum_participants,
        maximum_participants: r.maximum_participants,
        maximum_tickets_per_player: r.maximum_tickets_per_player,
        duration_minutes: r.duration_minutes,
        is_enabled: r.is_enabled,
    })
    .collect();
    let costs: Vec<LuckyDrawCostRow> = sqlx::query!(
        "SELECT lucky_draw_id, line_number, item_id, item_count \
         FROM content.lucky_draw_cost ORDER BY lucky_draw_id, line_number"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| LuckyDrawCostRow {
        draw: LuckyDrawId(r.lucky_draw_id),
        line_number: r.line_number,
        item: ItemId(r.item_id),
        item_count: r.item_count,
    })
    .collect();
    let rewards: Vec<LuckyDrawRewardRow> = sqlx::query!(
        "SELECT lucky_draw_id, group_number, line_number, item_id, item_count \
         FROM content.lucky_draw_reward ORDER BY lucky_draw_id, group_number, line_number"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| LuckyDrawRewardRow {
        draw: LuckyDrawId(r.lucky_draw_id),
        group_number: r.group_number,
        line_number: r.line_number,
        item: ItemId(r.item_id),
        item_count: r.item_count,
    })
    .collect();
    Ok(LuckyDrawTable::new(draws, &costs, &rewards, |item| {
        // What cannot be given back or won would be left out of the payout of a round that is over.
        item == COIN_ITEM
            || (items.is_reachable(item)
                && items
                    .get(item)
                    .is_some_and(|def| !def.is_pseudo() && def.item.duration >= 0))
    })?)
}

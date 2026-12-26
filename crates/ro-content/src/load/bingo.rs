//! Loading the bingo (Phase 7 Task 29, [`crate::bingo`]). The rows are read as they are stored, times as Unix
//! seconds; [`BingoTable`] checks them. `content.bingo_number_source` is not read yet: nothing drops a chip by it.

use ro_util::{EventId, ItemId};
use sqlx::PgConnection;

use crate::bingo::{BingoEventRow, BingoRewardRow, BingoRows, BingoTable};
use crate::{ContentError, ItemTable};

/// Every bingo event with its rewards.
pub(super) async fn read_bingo(
    conn: &mut PgConnection,
    items: &ItemTable,
) -> Result<BingoTable, ContentError> {
    let events = sqlx::query!(
        r#"SELECT bingo_event_id, event_id,
               extract(epoch FROM starts_at)::bigint AS starts_at_seconds,
               extract(epoch FROM ends_at)::bigint AS ends_at_seconds,
               number_max, draw_ticket_price, chip_item_id, background_r, background_g, background_b, is_enabled
           FROM content.bingo_event ORDER BY bingo_event_id"#
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| BingoEventRow {
        id: r.bingo_event_id,
        event: r.event_id.map(EventId),
        starts_at_s: r.starts_at_seconds,
        ends_at_s: r.ends_at_seconds,
        number_max: r.number_max,
        draw_ticket_price: r.draw_ticket_price,
        chip: ItemId(r.chip_item_id),
        background: [r.background_r, r.background_g, r.background_b],
        is_enabled: r.is_enabled,
    })
    .collect();
    let rewards = sqlx::query!(
        "SELECT bingo_event_id, row_number, line_number, item_id, item_count, duration, flag, drop_rate \
         FROM content.bingo_reward ORDER BY bingo_event_id, row_number, line_number"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| BingoRewardRow {
        event: r.bingo_event_id,
        row: r.row_number,
        line: r.line_number,
        item: ItemId(r.item_id),
        count: r.item_count,
        duration: r.duration,
        flag: r.flag,
        drop_rate: r.drop_rate,
    })
    .collect();
    BingoTable::new(BingoRows { events, rewards }, items)
}

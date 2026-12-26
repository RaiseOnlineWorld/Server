//! Loading the daily sign-in (Phase 7 Task 27, [`crate::sign_in`]). The rows are read as they are
//! stored, times as Unix seconds; [`SignInTable`] checks them.

use ro_util::ItemId;
use sqlx::PgConnection;

use crate::sign_in::{SignInEventRow, SignInRewardRow, SignInRows, SignInTable};
use crate::{ContentError, ItemTable};

/// Every sign-in event with its gifts.
pub(super) async fn read_sign_ins(
    conn: &mut PgConnection,
    items: &ItemTable,
) -> Result<SignInTable, ContentError> {
    let events = sqlx::query!(
        r#"SELECT sign_in_event_id, event_name, event_hash,
               extract(epoch FROM starts_at)::bigint AS starts_at_seconds,
               extract(epoch FROM completes_at)::bigint AS completes_at_seconds, is_enabled
           FROM content.sign_in_event ORDER BY sign_in_event_id"#
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| SignInEventRow {
        event: r.sign_in_event_id,
        name: r.event_name,
        event_hash: r.event_hash,
        starts_at_s: r.starts_at_seconds,
        completes_at_s: r.completes_at_seconds,
        is_enabled: r.is_enabled,
    })
    .collect();
    let rewards = sqlx::query!(
        "SELECT sign_in_event_id, reward_index, item_id, item_count, duration, \
             unused_expiry_minutes \
         FROM content.sign_in_reward ORDER BY sign_in_event_id, reward_index"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| SignInRewardRow {
        event: r.sign_in_event_id,
        index: r.reward_index,
        item: ItemId(r.item_id),
        count: r.item_count,
        duration: r.duration,
        unused_expiry_minutes: r.unused_expiry_minutes,
    })
    .collect();
    SignInTable::new(SignInRows { events, rewards }, items)
}

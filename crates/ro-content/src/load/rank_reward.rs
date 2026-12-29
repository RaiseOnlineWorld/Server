//! Loading the items of the first places of a ranking (Phase 7 Task 25, P9-480, [`crate::rank_reward`]).

use ro_util::ItemId;
use sqlx::PgConnection;

use crate::ContentError;
use crate::rank_reward::{RankRewardRow, RankRewardTable};

/// Every row; those the server cannot pay are listed by the table.
pub(super) async fn read_rank_rewards(
    conn: &mut PgConnection,
) -> Result<RankRewardTable, ContentError> {
    let rows = sqlx::query!(
        "SELECT rank_reward_id, ranking_index, zone_id, nation, player_job, item_id, item_duration, \
                item_count, rune_type, item_flag, item_expiration_time, drop_rate \
         FROM content.rank_reward ORDER BY rank_reward_id"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| RankRewardRow {
        id: r.rank_reward_id,
        ranking_index: r.ranking_index,
        zone_id: r.zone_id,
        nation: r.nation,
        player_job: r.player_job,
        item: ItemId(r.item_id),
        duration: r.item_duration,
        count: r.item_count,
        rune_type: r.rune_type,
        flag: r.item_flag,
        expiration_time: r.item_expiration_time,
        drop_rate: r.drop_rate,
    })
    .collect();
    Ok(RankRewardTable::new(rows))
}

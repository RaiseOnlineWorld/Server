//! The items of the first places of a ranking (`content.rank_reward`, the client's `RANK_REWARDS`;
//! `docs/data/tables/rank_reward.md`). The end of a season of the battle points pays them (Phase 7 Task 25,
//! P9-480).
//!
//! **Which rows belong to a place** is the client's rule (`GetRankingRewardInfo`, evidence E-11): every row of
//! the place's `ranking_index` whose nation is not 1 or 2 or equals the player's, whose class is 0 or equal and
//! whose zone is 0 or equal.
//!
//! **Rows the server cannot pay** are kept out and listed ([`RankRewardTable::unpaid`]): a class other than 0
//! (the enum of `player_job` is not resolved), a rune other than 0 (`rune_type` is guessed), a chance other
//! than [`CERTAIN_BASIS_POINTS`] (the scale of `drop_rate` is guessed: 10000 in every row is read as
//! "always"), a place below 1, a number of pieces below 1 or a trade flag the catalog does not know. The 10
//! rows of the client pay all.

use ro_protocol::enums::{ItemFlag, Nation};
use ro_util::{ItemId, ZoneId};

use crate::event::reward::CERTAIN_BASIS_POINTS;

/// `content.rank_reward` as stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RankRewardRow {
    /// `rank_reward_id`.
    pub id: i32,
    /// `ranking_index`: the place, from 1.
    pub ranking_index: i32,
    /// `zone_id`: 0 = every zone.
    pub zone_id: i32,
    /// `nation`: 1 or 2 = only that nation, any other value = both.
    pub nation: i32,
    /// `player_job`: 0 = every class.
    pub player_job: i32,
    /// `item_id`.
    pub item: ItemId,
    /// `item_duration`: the `duration` of the created item.
    pub duration: i32,
    /// `item_count`.
    pub count: i32,
    /// `rune_type`.
    pub rune_type: i32,
    /// `item_flag`.
    pub flag: i32,
    /// `item_expiration_time`: 0 = never, below 10,000,000 = minutes after the receipt, else Unix seconds.
    pub expiration_time: i32,
    /// `drop_rate`.
    pub drop_rate: i32,
}

/// One item a place gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RankReward {
    /// The row.
    pub id: i32,
    /// The place, from 1.
    pub place: u16,
    /// Its zone; `None` = every zone.
    pub zone: Option<ZoneId>,
    /// Its nation; `None` = both.
    pub nation: Option<Nation>,
    /// The item.
    pub item: ItemId,
    /// Pieces, above 0.
    pub count: u32,
    /// `duration` of the created item.
    pub duration: i32,
    /// 0 = never, below 10,000,000 = minutes after the receipt, else Unix seconds.
    pub expiration_time: i32,
    /// The trade restriction of the created item.
    pub flag: ItemFlag,
}

/// Why a row is not paid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum UnpaidRankReward {
    /// A class other than 0: the enum of `player_job` is not resolved.
    #[error("player_job {0} names a class of an unresolved enum")]
    Class(i32),
    /// A rune other than 0: what `rune_type` gives is guessed.
    #[error("rune_type {0} is not resolved")]
    Rune(i32),
    /// A chance other than always: the scale of `drop_rate` is guessed.
    #[error("drop_rate {0} is no certain chance")]
    Chance(i32),
    /// A place below 1.
    #[error("ranking_index {0} is no place")]
    Place(i32),
    /// No piece.
    #[error("item_count {0} is below 1")]
    Count(i32),
    /// A trade flag the catalog does not know.
    #[error("item_flag {0} is no ItemFlag")]
    Flag(i32),
}

/// The rows of `content.rank_reward` the server pays, and those it cannot.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RankRewardTable {
    rewards: Vec<RankReward>,
    unpaid: Vec<(i32, UnpaidRankReward)>,
}

fn reward(row: &RankRewardRow) -> Result<RankReward, UnpaidRankReward> {
    if row.player_job != 0 {
        return Err(UnpaidRankReward::Class(row.player_job));
    }
    if row.rune_type != 0 {
        return Err(UnpaidRankReward::Rune(row.rune_type));
    }
    if row.drop_rate != i32::from(CERTAIN_BASIS_POINTS) {
        return Err(UnpaidRankReward::Chance(row.drop_rate));
    }
    let place = u16::try_from(row.ranking_index)
        .ok()
        .filter(|place| *place >= 1)
        .ok_or(UnpaidRankReward::Place(row.ranking_index))?;
    let count = u32::try_from(row.count)
        .ok()
        .filter(|count| *count >= 1)
        .ok_or(UnpaidRankReward::Count(row.count))?;
    let flag = u8::try_from(row.flag)
        .ok()
        .and_then(|byte| ItemFlag::try_from(byte).ok())
        .ok_or(UnpaidRankReward::Flag(row.flag))?;
    let nation = u8::try_from(row.nation)
        .ok()
        .and_then(|byte| Nation::try_from(byte).ok())
        .filter(|nation| matches!(nation, Nation::Karus | Nation::Elmorad));
    Ok(RankReward {
        id: row.id,
        place,
        zone: (row.zone_id != 0).then_some(ZoneId(row.zone_id)),
        nation,
        item: row.item,
        count,
        duration: row.duration,
        expiration_time: row.expiration_time,
        flag,
    })
}

impl RankRewardTable {
    /// The table of `rows`, in the order of their ids.
    pub fn new(mut rows: Vec<RankRewardRow>) -> Self {
        rows.sort_by_key(|row| row.id);
        let mut table = Self::default();
        for row in &rows {
            match reward(row) {
                Ok(reward) => table.rewards.push(reward),
                Err(why) => table.unpaid.push((row.id, why)),
            }
        }
        table
    }

    /// What the place `place` of a ranking of `zone` gets, for a player of `nation` (evidence E-11).
    pub fn for_place(
        &self,
        zone: ZoneId,
        nation: Nation,
        place: usize,
    ) -> impl Iterator<Item = &RankReward> + '_ {
        self.rewards.iter().filter(move |reward| {
            usize::from(reward.place) == place
                && reward.zone.is_none_or(|own| own == zone)
                && reward.nation.is_none_or(|own| own == nation)
        })
    }

    /// The rows the server pays.
    pub fn len(&self) -> usize {
        self.rewards.len()
    }

    /// Whether it pays none.
    pub fn is_empty(&self) -> bool {
        self.rewards.is_empty()
    }

    /// The rows it cannot pay, by id, with the reason.
    pub fn unpaid(&self) -> &[(i32, UnpaidRankReward)] {
        &self.unpaid
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEATH_VALLEY: i32 = 6000;

    fn row(id: i32, place: i32, nation: i32) -> RankRewardRow {
        RankRewardRow {
            id,
            ranking_index: place,
            zone_id: DEATH_VALLEY,
            nation,
            player_job: 0,
            item: ItemId(389_000_000 + id),
            duration: 1,
            count: 1,
            rune_type: 0,
            flag: 0,
            expiration_time: 0,
            drop_rate: 10_000,
        }
    }

    fn ids<'a>(rewards: impl Iterator<Item = &'a RankReward>) -> Vec<i32> {
        rewards.map(|reward| reward.id).collect()
    }

    #[test]
    fn a_place_gets_the_rows_of_its_index_nation_and_zone() {
        let table = RankRewardTable::new(vec![
            row(14, 1, 1),
            row(12, 1, 0),
            row(13, 1, 2),
            row(15, 2, 0),
            RankRewardRow {
                zone_id: 0,
                ..row(16, 1, 3)
            },
            RankRewardRow {
                zone_id: 21,
                ..row(17, 1, 0)
            },
        ]);
        assert_eq!(table.len(), 6, "vacuum guard: every row is payable");
        let zone = ZoneId(DEATH_VALLEY);
        assert_eq!(ids(table.for_place(zone, Nation::Karus, 1)), [12, 14, 16]);
        assert_eq!(ids(table.for_place(zone, Nation::Elmorad, 1)), [12, 13, 16]);
        assert_eq!(ids(table.for_place(zone, Nation::Karus, 2)), [15]);
        assert_eq!(ids(table.for_place(zone, Nation::Karus, 3)), [] as [i32; 0]);
        assert_eq!(ids(table.for_place(ZoneId(21), Nation::Karus, 1)), [16, 17]);
    }

    #[test]
    fn rows_of_unresolved_columns_are_listed_and_not_paid() {
        let table = RankRewardTable::new(vec![
            row(12, 1, 0),
            RankRewardRow {
                player_job: 101,
                ..row(13, 1, 0)
            },
            RankRewardRow {
                rune_type: 2,
                ..row(14, 1, 0)
            },
            RankRewardRow {
                drop_rate: 5_000,
                ..row(15, 1, 0)
            },
            RankRewardRow {
                count: 0,
                ..row(16, 1, 0)
            },
            row(17, 0, 0),
            RankRewardRow {
                flag: 999,
                ..row(18, 1, 0)
            },
        ]);
        assert_eq!(
            ids(table.for_place(ZoneId(DEATH_VALLEY), Nation::Karus, 1)),
            [12]
        );
        assert_eq!(
            table.unpaid(),
            [
                (13, UnpaidRankReward::Class(101)),
                (14, UnpaidRankReward::Rune(2)),
                (15, UnpaidRankReward::Chance(5_000)),
                (16, UnpaidRankReward::Count(0)),
                (17, UnpaidRankReward::Place(0)),
                (18, UnpaidRankReward::Flag(999)),
            ]
        );
    }
}

//! The rank rewards of the end of a season (Phase 7 Task 25, P9-480): the places of each nation get the items
//! of `content.rank_reward` ([`ro_content::rank_reward`]), parked in the transaction that ends the season
//! ([`ro_db::RankingRepo::close_season`], `RewardSource::Ranking` with the number of the season) and delivered
//! like every waiting reward: at once to who is online, at the next entry to the others ([`crate::reward`]).
//!
//! Which ranking the client's rows belong to: they all name zone 6000 (Death Valley), whose window shows the
//! ranking of the zone ([`crate::zone_ranking`]); the plan (Task 25) gives them to the season of the battle points,
//! and the user confirmed it (K385 (1); `docs/phase-8/guessed-values.md`, P9-480).
//!
//! **A nation change late in the season** (WP-2.6): a character whose nation changed in the last
//! [`NATION_CHANGE_WITHOUT_PRIZE`] of the season keeps its place but wins nothing ([`with_prize`]; official, F 21676
//! and F 30766). The time of a nation change is not stored yet (schema proposal in the notes of p11-fw2): the season's
//! end asks with nothing known until then.

use jiff::{SignedDuration, Timestamp};
use ro_content::rank_reward::RankRewardTable;
use ro_content::{ItemTable, Nation};
use ro_db::{SeasonPlace, SeasonPrize};
use ro_util::{CharacterId, ZoneId};

use crate::helper::rules::DEATH_VALLEY;
use crate::reward::lines::{Promise, numbered};

/// The zone whose rank rewards the season pays (K385 (1), module documentation).
pub const SEASON_REWARD_ZONE: ZoneId = DEATH_VALLEY;

/// How long before the end of a season a nation change costs the season's prize: 5 days (official, F 30766,
/// 2026-04-01; it was 3 days in 2025, F 21676).
pub const NATION_CHANGE_WITHOUT_PRIZE: SignedDuration = SignedDuration::from_hours(5 * 24);

/// The places of `places` that are paid: those whose character did not change the nation in the last `window` before
/// `season_end`. `changed_at` names when a character's nation last changed; `None` = never, or not known.
///
/// A change after `season_end` (the season is closed late, and the game ran on meanwhile) costs the prize as well
/// (`guessed`): only the last change is stored, so it may hide a change inside the window.
pub fn with_prize(
    places: &[SeasonPlace],
    season_end: Timestamp,
    window: SignedDuration,
    changed_at: impl Fn(CharacterId) -> Option<Timestamp>,
) -> Vec<SeasonPlace> {
    let from = season_end.checked_sub(window).ok();
    places
        .iter()
        .filter(|place| {
            let late = changed_at(place.character)
                .zip(from)
                .is_some_and(|(at, from)| at >= from);
            !late
        })
        .copied()
        .collect()
}

/// What the places `places` get; a place without a row, or whose rows cannot be paid, gets nothing.
pub fn season_prizes(
    table: &RankRewardTable,
    items: &ItemTable,
    places: &[SeasonPlace],
) -> Vec<SeasonPrize> {
    places
        .iter()
        .filter_map(|place| {
            let nation = u8::try_from(place.nation)
                .ok()
                .and_then(|byte| Nation::try_from(byte).ok())?;
            let number = usize::try_from(place.place).ok()?;
            let promises: Vec<Promise> = table
                .for_place(SEASON_REWARD_ZONE, nation, number)
                .map(|reward| Promise {
                    item: reward.item,
                    amount: reward.count,
                    duration: reward.duration,
                    remaining_rental_time: 0,
                    expiration_time: reward.expiration_time,
                    flag: reward.flag,
                })
                .collect();
            let lines = numbered(&promises, items);
            (!lines.is_empty()).then_some(SeasonPrize {
                character: place.character,
                lines,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::panic, reason = "tests")]

    use ro_content::rank_reward::RankRewardRow;
    use ro_db::RewardContent;
    use ro_util::{CharacterId, ItemId};

    use super::*;
    use crate::loot::GOLD_ITEM;

    fn row(id: i32, place: i32, nation: i32, zone: ZoneId, gold: i32) -> RankRewardRow {
        RankRewardRow {
            id,
            ranking_index: place,
            zone_id: zone.0,
            nation,
            player_job: 0,
            item: GOLD_ITEM,
            duration: 0,
            count: gold,
            rune_type: 0,
            flag: 0,
            expiration_time: 0,
            drop_rate: 10_000,
        }
    }

    fn place(nation: i32, number: i32, character: i64) -> SeasonPlace {
        SeasonPlace {
            nation,
            place: number,
            character: CharacterId(character),
            points: 100,
        }
    }

    fn gold(prize: &SeasonPrize) -> Vec<(i16, i64)> {
        prize
            .lines
            .iter()
            .map(|line| match line.content {
                RewardContent::Gold(amount) => (line.number, amount),
                other => panic!("{other:?}"),
            })
            .collect()
    }

    // Row P9-480.
    #[test]
    fn each_place_gets_the_rows_of_its_index_and_nation() {
        let table = RankRewardTable::new(vec![
            row(12, 1, 0, SEASON_REWARD_ZONE, 500),
            row(13, 1, 2, SEASON_REWARD_ZONE, 70),
            row(14, 2, 0, SEASON_REWARD_ZONE, 300),
            row(15, 1, 0, ZoneId(21), 9),
        ]);
        let items = ItemTable::default();
        let prizes = season_prizes(
            &table,
            &items,
            &[
                place(1, 1, 7),
                place(1, 2, 8),
                place(2, 1, 9),
                place(1, 3, 10),
            ],
        );
        let got: Vec<(CharacterId, Vec<(i16, i64)>)> = prizes
            .iter()
            .map(|prize| (prize.character, gold(prize)))
            .collect();
        assert_eq!(
            got,
            [
                (CharacterId(7), vec![(1, 500)]),
                (CharacterId(8), vec![(1, 300)]),
                (CharacterId(9), vec![(1, 500), (2, 70)]),
            ],
            "place 3 has no row; the row of zone 21 is not the season's"
        );
    }

    /// WP-2.6 (official, F 30766, 2026-04-01): who changed the nation in the last 5 days of the season keeps its
    /// place and wins nothing; a change before, or none, keeps the prize.
    #[test]
    fn a_nation_change_in_the_last_five_days_costs_the_prize() {
        let end = Timestamp::from_second(1_800_000_000).unwrap_or(Timestamp::UNIX_EPOCH);
        let days = |n: i64| SignedDuration::from_hours(24 * n);
        let ago = |by: SignedDuration| end.checked_sub(by).ok();
        let places = [
            place(1, 1, 7),
            place(1, 2, 8),
            place(2, 1, 9),
            place(2, 2, 10),
        ];
        let changed = |character: CharacterId| match character.0 {
            7 => ago(days(5)),
            8 => ago(days(5) + SignedDuration::from_secs(1)),
            9 => ago(days(1)),
            _ => None,
        };
        let paid: Vec<CharacterId> = with_prize(&places, end, NATION_CHANGE_WITHOUT_PRIZE, changed)
            .iter()
            .map(|place| place.character)
            .collect();
        assert_eq!(paid, [CharacterId(8), CharacterId(10)]);
        assert_eq!(NATION_CHANGE_WITHOUT_PRIZE, days(5));
        let table = RankRewardTable::new(vec![row(12, 1, 0, SEASON_REWARD_ZONE, 500)]);
        let kept = with_prize(&places, end, NATION_CHANGE_WITHOUT_PRIZE, changed);
        let prizes = season_prizes(&table, &ItemTable::default(), &kept);
        let winners: Vec<CharacterId> = prizes.iter().map(|prize| prize.character).collect();
        assert_eq!(
            winners,
            Vec::<CharacterId>::new(),
            "places 1 changed late; 8 and 10 hold place 2"
        );
    }

    /// A season closed late: a nation change after its end costs the prize too (guessed), because only the last
    /// change is stored and it may hide one inside the last 5 days.
    #[test]
    fn a_nation_change_after_a_late_closed_end_costs_the_prize() {
        let end = Timestamp::from_second(1_800_000_000).unwrap_or(Timestamp::UNIX_EPOCH);
        let hours = |n: i64| SignedDuration::from_hours(n);
        let places = [place(1, 1, 7), place(1, 2, 8)];
        let changed = |character: CharacterId| match character.0 {
            7 => end.checked_add(hours(1)).ok(),
            8 => end.checked_sub(hours(24 * 6)).ok(),
            _ => None,
        };
        assert!(changed(CharacterId(7)).is_some(), "vacuum guard");
        let paid: Vec<CharacterId> = with_prize(&places, end, NATION_CHANGE_WITHOUT_PRIZE, changed)
            .iter()
            .map(|place| place.character)
            .collect();
        assert_eq!(paid, [CharacterId(8)]);
    }

    #[test]
    fn a_row_that_cannot_be_paid_gives_no_line() {
        let table = RankRewardTable::new(vec![RankRewardRow {
            item: ItemId(1),
            ..row(12, 1, 0, SEASON_REWARD_ZONE, 1)
        }]);
        assert_eq!(table.len(), 1, "vacuum guard: the row is read");
        let prizes = season_prizes(&table, &ItemTable::default(), &[place(1, 1, 7)]);
        assert_eq!(prizes, Vec::<SeasonPrize>::new());
    }
}

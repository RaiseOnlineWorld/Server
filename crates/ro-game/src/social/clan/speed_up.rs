//! The speed-ups of the clan shop (Phase 6 Task 12b, PN 17.0.0 picture 72): each takes its time off a running
//! construction ("Reduces remaining building time by 5 minutes" and so on, the client's item texts).
//!
//! The leader buys them with the clan's Rise Cash; they lie in the Warehouse, in a list of their own that takes
//! no place of a material (`guessed`); the leader and the assistants use them (`guessed`), one at a time as
//! the client asks.
//!
//! **The limit.** The client says "You can decrease the building time {1}% at most": all speed-ups of one
//! construction together take at most that part of its whole time. How much that is, is in no source:
//! [`super::ClanRules::speed_up_percent`] is the one place it stands (`guessed`, K242 (2)). A speed-up that
//! would pass the limit is refused and kept; one that is longer than what is left finishes the building, and
//! only what was left counts.

use jiff::{SignedDuration, Timestamp};
use ro_db::clan::{ClanChange, ClanState};
use ro_util::{CharacterId, ItemId};

use super::rights::ClanRight;
use super::{ClanRules, Clans, Judged, alone};
use crate::social::SocialRefusal;

/// A speed-up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpeedUp {
    /// The item.
    pub item: ItemId,
    /// The seconds it takes off.
    pub seconds: i32,
    /// Its price in the clan's Rise Cash.
    pub cash: i64,
    /// How the shop names it, as the client's item table does.
    pub name: &'static str,
}

const fn speed_up(item: i32, minutes: i32, cash: i64, name: &'static str) -> SpeedUp {
    SpeedUp {
        item: ItemId(item),
        seconds: minutes * 60,
        cash,
        name,
    }
}

/// Every speed-up, the shortest first (items and texts: client build 2026-12-04; prices: PN 17.0.0).
pub const SPEED_UPS: [SpeedUp; 8] = [
    speed_up(607_020_000, 5, 50, "5m Speed-Up"),
    speed_up(607_030_000, 10, 100, "10m Speed-Up"),
    speed_up(607_040_000, 30, 270, "30m Speed-Up"),
    speed_up(607_050_000, 60, 500, "1h Speed-Up"),
    speed_up(607_060_000, 120, 900, "2h Speed-Up"),
    speed_up(607_070_000, 240, 1_600, "4h Speed-Up"),
    speed_up(607_080_000, 480, 2_800, "8h Speed-Up"),
    speed_up(607_090_000, 1_440, 7_500, "1d Speed-Up"),
];

/// The speed-up `item` is.
pub fn speed_up_of(item: ItemId) -> Option<&'static SpeedUp> {
    SPEED_UPS.iter().find(|known| known.item == item)
}

/// The seconds all speed-ups together may take off a construction of `total_s`.
pub fn most_seconds(rules: &ClanRules, total_s: i32) -> i64 {
    i64::from(total_s.max(0)).saturating_mul(rules.speed_up_percent) / 100
}

/// `sped_s` seconds as the percent of a construction of `total_s` that the client shows.
pub fn percent_taken(sped_s: i32, total_s: i32) -> i32 {
    let percent = i64::from(sped_s)
        .saturating_mul(100)
        .checked_div(i64::from(total_s))
        .unwrap_or(0);
    i32::try_from(percent).unwrap_or(0)
}

impl<R> Clans<R> {
    pub(super) fn use_speed_up(
        &self,
        by: CharacterId,
        building_id: i32,
        item: ItemId,
        at: Timestamp,
    ) -> Result<Judged, SocialRefusal> {
        let state = self.with_right(by, ClanRight::Buildings)?;
        let known = speed_up_of(item).ok_or(SocialRefusal::Invalid)?;
        let row = state
            .buildings
            .iter()
            .find(|row| row.building_id == building_id)
            .ok_or(SocialRefusal::NothingBuilt)?;
        let ends_at = row
            .upgrade_ends_at
            .filter(|end| *end > at)
            .ok_or(SocialRefusal::NothingBuilt)?;
        if !has_one(state, item) {
            return Err(SocialRefusal::ClanLacksMaterials);
        }
        // The whole time the construction started with (P9-423); one started before it was kept reads the
        // price list, as before.
        let total_s = match row.upgrade_total_seconds {
            Some(total) => total,
            None => {
                self.price(building_id, row.level.saturating_add(1))
                    .ok_or(SocialRefusal::Invalid)?
                    .upgrade_seconds
            }
        };
        // A begun second counts whole, so that nothing is left of a finished building.
        let left_s = ends_at
            .as_millisecond()
            .saturating_sub(at.as_millisecond())
            .saturating_add(999)
            / 1_000;
        let seconds = known.seconds.min(i32::try_from(left_s).unwrap_or(i32::MAX));
        let sum = i64::from(row.sped_up_seconds).saturating_add(i64::from(seconds));
        if sum > most_seconds(&self.rules, total_s) {
            return Err(SocialRefusal::SpeedUpLimit);
        }
        let change = ClanChange::SpeedUp {
            clan: state.clan.id,
            by,
            building_id,
            item_id: item.0,
            from: ends_at,
            to: ends_at
                .checked_sub(SignedDuration::from_secs(i64::from(seconds)))
                .map_err(|_| SocialRefusal::Invalid)?,
            seconds,
        };
        Ok(alone(change, at))
    }
}

fn has_one(state: &ClanState, item: ItemId) -> bool {
    let mut materials = state.materials.iter();
    materials.any(|held| held.item_id == item.0 && held.amount > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_limit_is_a_part_of_the_whole_time() {
        let rules = |speed_up_percent| ClanRules {
            speed_up_percent,
            ..ClanRules::default()
        };
        assert_eq!(most_seconds(&rules(50), 7_201), 3_600);
        assert_eq!(most_seconds(&rules(100), 60), 60);
        assert_eq!(most_seconds(&rules(0), 60), 0);
        assert_eq!(most_seconds(&rules(50), -5), 0);
        assert_eq!(percent_taken(3_600, 7_200), 50);
        assert_eq!(percent_taken(1, 7_200), 0);
        assert_eq!(percent_taken(1, 0), 0, "nothing is being built");
    }

    #[test]
    fn the_eight_speed_ups_are_those_of_the_patch_notes() {
        let sold = SPEED_UPS.map(|known| (known.seconds / 60, known.cash));
        let expected = [
            (5, 50),
            (10, 100),
            (30, 270),
            (60, 500),
            (120, 900),
            (240, 1_600),
            (480, 2_800),
            (1_440, 7_500),
        ];
        assert_eq!(sold, expected);
        assert_eq!(speed_up_of(ItemId(607_010_000)), None, "the blueprint");
    }
}

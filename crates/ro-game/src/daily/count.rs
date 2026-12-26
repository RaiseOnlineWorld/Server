//! Counters that start again every game day (Phase 7 plan, Tasks 7, 10 and 25; review I13).
//!
//! **Days only move forward.** A counter starts again only when today is later than the day it was written
//! on. So a clock that steps back opens nothing, and a reset minute that the operator moves can bring the
//! next new day sooner or later, but never the same day twice. The minutes are UTC (19:00 for the daily
//! resets, 09:00 for dungeon entries), so a player's own country, with or without summer time, changes
//! nothing.
//!
//! The price of that rule: a counter written while the clock was far ahead stays closed until that day
//! comes. [`DayCount::is_ahead_of`] tells such a counter, for a log line and the operator's command.

use crate::game_day::GameDay;

/// A count and the game day it belongs to. The default is a count of 0 on day 0, which every later day resets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DayCount<T = u32> {
    /// The day of the last change.
    pub day: GameDay,
    /// The count on that day.
    pub count: T,
}

impl<T: Copy + Default> DayCount<T> {
    /// The count that holds on `today`: zero when `today` is later than the stored day, else the stored
    /// count, also when the stored day lies ahead.
    pub fn on(&self, today: GameDay) -> T {
        if today > self.day {
            T::default()
        } else {
            self.count
        }
    }

    /// This counter with `count` written on `today`. The day never goes back.
    #[must_use]
    pub fn written(&self, today: GameDay, count: T) -> Self {
        Self {
            day: self.day.max(today),
            count,
        }
    }

    /// Whether the counter was written on a day that has not come yet: the clock was ahead then, or the
    /// reset minute was moved since.
    pub fn is_ahead_of(&self, today: GameDay) -> bool {
        self.day > today
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::game_day::{DAILY_RESET_MINUTE_UTC, game_day};

    /// 12:00 in Turkey.
    const DUNGEON_RESET_MINUTE_UTC: u16 = 540;

    fn one(day: GameDay) -> DayCount {
        DayCount { day, count: 1 }
    }

    /// The game day of a moment in Turkey.
    fn day(text: &str, reset: u16) -> GameDay {
        game_day(format!("{text}:00+03:00").parse().unwrap(), reset)
    }

    #[test]
    fn a_new_day_starts_at_zero() {
        let stored = one(day("2026-12-22T13:00", DUNGEON_RESET_MINUTE_UTC));
        for (moment, count) in [
            ("2026-12-22T23:59", 1),
            ("2026-12-23T11:59", 1),
            ("2026-12-23T12:00", 0),
        ] {
            let today = day(moment, DUNGEON_RESET_MINUTE_UTC);
            assert_eq!(stored.on(today), count, "{moment}");
        }
    }

    #[test]
    fn a_clock_step_back_opens_nothing() {
        let stored = one(GameDay(10));
        assert_eq!(stored.on(GameDay(9)), 1);
        assert!(stored.is_ahead_of(GameDay(9)));
        assert!(!stored.is_ahead_of(GameDay(10)));
        // A change made on the earlier day keeps the later one.
        assert_eq!(
            stored.written(GameDay(9), 2),
            DayCount {
                day: GameDay(10),
                count: 2
            }
        );
    }

    #[test]
    fn a_reset_minute_moved_later_opens_nothing_twice() {
        // Used after the reset at 12:00; the operator then moves it to 22:00.
        let stored = one(day("2026-12-22T13:00", DUNGEON_RESET_MINUTE_UTC));
        for (moment, count) in [
            ("2026-12-22T14:00", 1),
            ("2026-12-22T22:00", 1),
            ("2026-12-23T21:59", 1),
            ("2026-12-23T22:00", 0),
        ] {
            let today = day(moment, DAILY_RESET_MINUTE_UTC);
            assert_eq!(stored.on(today), count, "{moment}");
        }
    }

    #[test]
    fn a_reset_minute_moved_earlier_begins_the_next_day_sooner_and_once() {
        let stored = one(day("2026-12-22T13:00", DAILY_RESET_MINUTE_UTC));
        let moved = day("2026-12-22T14:00", DUNGEON_RESET_MINUTE_UTC);
        assert_eq!(stored.on(moved), 0);
        let again = stored.written(moved, 1);
        assert_eq!(
            again.on(day("2026-12-23T11:59", DUNGEON_RESET_MINUTE_UTC)),
            1
        );
        assert_eq!(
            again.on(day("2026-12-23T12:00", DUNGEON_RESET_MINUTE_UTC)),
            0
        );
    }
}

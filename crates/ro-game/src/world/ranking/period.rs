//! When a season ends: on one day of every month, at the time of the daily reset (Phase 6 T18 owns the
//! settings `season_reset_day_of_month` and `daily_reset_minute_utc`; the 1st at 22:00 Turkish time, K247 (4)).
//!
//! The day is a day of the event time zone, the minute is counted in UTC like every reset: "the 1st, 1140"
//! is 22:00 on the 1st in Turkey. A month without that day ends its season on its last day.
//!
//! The end of a season is computed once, when it opens, and stored (`ranking_period.ends_at`). A setting
//! that is changed later holds from the next season on; a season is never closed twice, and one whose end
//! passed while the server was down, even by months, is closed once.

use jiff::Timestamp;
use jiff::civil::{Date, Time};
use jiff::tz::Offset;

use crate::world::event::schedule::EventZone;

const SECONDS_PER_MINUTE: i64 = 60;
const SECONDS_PER_DAY: i64 = 24 * 60 * SECONDS_PER_MINUTE;
const MINUTES_PER_DAY: u16 = 24 * 60;
const LONGEST_MONTH: u8 = 31;
const MONTHS_PER_YEAR: i8 = 12;

/// The monthly moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeasonRule {
    day_of_month: i8,
    reset_minute_utc: u16,
    zone: EventZone,
}

/// The times of a season, Unix seconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeasonTimes {
    /// It opened.
    pub started_at: i64,
    /// It ends.
    pub ends_at: i64,
}

impl SeasonRule {
    /// The rule of these settings; `None` for a day outside 1 to 31 or a minute beyond the day.
    pub fn new(day_of_month: u8, reset_minute_utc: u16, zone: EventZone) -> Option<Self> {
        ((1..=LONGEST_MONTH).contains(&day_of_month) && reset_minute_utc < MINUTES_PER_DAY)
            .then_some(Self {
                day_of_month: i8::try_from(day_of_month).ok()?,
                reset_minute_utc,
                zone,
            })
    }

    /// The first reset strictly after `now`; `None` beyond the range of the calendar.
    pub fn next_reset_after(&self, now: i64) -> Option<i64> {
        let local = now.checked_add(self.zone.offset_seconds())?;
        let today = Offset::UTC
            .to_datetime(Timestamp::from_second(local).ok()?)
            .date();
        let (mut year, mut month) = (today.year(), today.month());
        let this_month = self.reset_in(year, month)?;
        if this_month > now {
            return Some(this_month);
        }
        if month == MONTHS_PER_YEAR {
            year = year.checked_add(1)?;
            month = 1;
        } else {
            month += 1;
        }
        self.reset_in(year, month)
    }

    /// The reset of one month.
    fn reset_in(&self, year: i16, month: i8) -> Option<i64> {
        let last_day = Date::new(year, month, 1).ok()?.days_in_month();
        let date = Date::new(year, month, self.day_of_month.min(last_day)).ok()?;
        let midnight = Offset::UTC
            .to_timestamp(date.to_datetime(Time::midnight()))
            .ok()?
            .as_second();
        // The minute of the reset on the local clock.
        let offset = self.zone.offset_seconds();
        let time_of_day = (i64::from(self.reset_minute_utc) * SECONDS_PER_MINUTE + offset)
            .rem_euclid(SECONDS_PER_DAY);
        midnight.checked_add(time_of_day)?.checked_sub(offset)
    }

    /// The season that opens at `now`, after `previous` (or none) was closed, by its time or by a GM. It
    /// never begins before the one it follows, also when the clock stepped back.
    pub fn open(&self, previous: Option<SeasonTimes>, now: i64) -> Option<SeasonTimes> {
        let started_at = previous.map_or(now, |previous| previous.started_at.max(now));
        Some(SeasonTimes {
            started_at,
            ends_at: self.next_reset_after(started_at)?,
        })
    }
}

impl SeasonTimes {
    /// Whether the season is over.
    pub fn is_due(&self, now: i64) -> bool {
        now >= self.ends_at
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    const HOUR: i64 = 3600;
    const DAY: i64 = 24 * HOUR;
    /// 22:00 in Turkey.
    const EVENING: u16 = 1140;

    /// A moment in Turkey.
    fn turkey(year: i16, month: i8, day: i8, hour: i64, minute: i64) -> i64 {
        let midnight = Date::new(year, month, day)
            .unwrap()
            .to_datetime(Time::midnight());
        Offset::UTC.to_timestamp(midnight).unwrap().as_second() + (hour - 3) * HOUR + minute * 60
    }

    fn rule(day_of_month: u8, reset_minute_utc: u16) -> SeasonRule {
        let zone = EventZone::parse("Etc/GMT-3").unwrap();
        SeasonRule::new(day_of_month, reset_minute_utc, zone).unwrap()
    }

    #[test]
    fn the_season_ends_on_the_first_at_ten_in_the_evening() {
        let first = rule(1, EVENING);
        let end = turkey(2027, 1, 1, 22, 0);
        // 1 January 2027, 19:00 UTC.
        assert_eq!(end, 1_798_830_000);
        assert_eq!(
            first.next_reset_after(turkey(2026, 12, 22, 14, 0)),
            Some(end)
        );
        assert_eq!(first.next_reset_after(end - 1), Some(end));
        assert_eq!(first.next_reset_after(end), Some(turkey(2027, 2, 1, 22, 0)));
    }

    #[test]
    fn a_short_month_ends_on_its_last_day() {
        let last = rule(31, EVENING);
        let ends: Vec<i64> = std::iter::successors(Some(turkey(2028, 1, 31, 22, 0)), |end| {
            last.next_reset_after(*end)
        })
        .take(5)
        .collect();
        assert_eq!(
            ends,
            [
                turkey(2028, 1, 31, 22, 0),
                turkey(2028, 2, 29, 22, 0),
                turkey(2028, 3, 31, 22, 0),
                turkey(2028, 4, 30, 22, 0),
                turkey(2028, 5, 31, 22, 0),
            ]
        );
        assert_eq!(
            last.next_reset_after(turkey(2027, 2, 1, 0, 0)),
            Some(turkey(2027, 2, 28, 22, 0))
        );
    }

    #[test]
    fn the_day_is_a_day_of_the_event_zone() {
        // 23:30 UTC is 02:30 of the next day in Turkey: the 1st there, still the last day before in UTC.
        let night = rule(1, 1410);
        let end = turkey(2027, 1, 1, 2, 30);
        assert_eq!(
            night.next_reset_after(turkey(2026, 12, 31, 12, 0)),
            Some(end)
        );
        // Between midnight in Turkey and midnight UTC it is January already.
        assert_eq!(
            night.next_reset_after(turkey(2027, 1, 1, 2, 45)),
            Some(turkey(2027, 2, 1, 2, 30))
        );
    }

    #[test]
    fn settings_outside_their_range_are_no_rule() {
        let zone = EventZone::parse("UTC").unwrap();
        assert_eq!(SeasonRule::new(0, EVENING, zone), None);
        assert_eq!(SeasonRule::new(32, EVENING, zone), None);
        assert_eq!(SeasonRule::new(1, 1440, zone), None);
    }

    #[test]
    fn a_period_end_missed_while_down_closes_once_at_boot() {
        let first = rule(1, EVENING);
        let season = SeasonTimes {
            started_at: turkey(2026, 9, 1, 22, 0),
            ends_at: turkey(2026, 10, 1, 22, 0),
        };
        // Three ends passed.
        let boot = turkey(2026, 12, 22, 14, 0);
        assert!(season.is_due(boot));
        let next = first.open(Some(season), boot).unwrap();
        assert_eq!(
            next,
            SeasonTimes {
                started_at: boot,
                ends_at: turkey(2027, 1, 1, 22, 0)
            }
        );
        assert!(!next.is_due(boot));
    }

    #[test]
    fn period_closes_once_when_the_clock_steps_back() {
        let first = rule(1, EVENING);
        let end = turkey(2027, 1, 1, 22, 0);
        let season = SeasonTimes {
            started_at: end - 31 * DAY,
            ends_at: end,
        };
        let next = first.open(Some(season), end).unwrap();
        assert_eq!(next.ends_at, turkey(2027, 2, 1, 22, 0));
        // An hour back: the new season is not due, and a reset by hand does not end it on the same day.
        assert!(!next.is_due(end - HOUR));
        assert_eq!(first.open(Some(next), end - HOUR), Some(next));
    }

    #[test]
    fn a_changed_setting_holds_from_the_next_season_on() {
        let season = rule(1, EVENING)
            .open(None, turkey(2026, 12, 2, 0, 0))
            .unwrap();
        let end = turkey(2027, 1, 1, 22, 0);
        assert_eq!(season.ends_at, end);
        // The operator moves the day to the 15th: this season keeps its end.
        assert!(!season.is_due(turkey(2026, 12, 15, 22, 0)));
        let next = rule(15, EVENING).open(Some(season), end).unwrap();
        assert_eq!(next.ends_at, turkey(2027, 1, 15, 22, 0));
    }
}

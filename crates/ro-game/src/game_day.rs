//! The server's day (Phase 5 Task 13): the game day changes at the daily reset, not at midnight (K219 (5)).
//! **The one place that computes the day**: the assistant, the daily reset of the quests, the daily sign-in
//! and the daily limits of Phases 6 and 7 ask here, with the reset minute of the settings
//! (`daily_reset_minute_utc`, default [`DAILY_RESET_MINUTE_UTC`]). What has an hour of its own
//! (the dungeon entries, K226 (1)) passes that hour to the same functions.
//!
//! A counter that is worth something keeps the day it was last used on and opens again only on a
//! **later** one ([`GameDay`] is ordered): a clock that steps back opens nothing. A reset hour the
//! operator changes moves the border of the day once and no further, since the day of a moment is never
//! more than one apart from its UTC date, whatever the reset minute is.

use jiff::Timestamp;

use crate::server_zone::ServerZone;

const SECONDS_PER_DAY: i64 = 86_400;
const SECONDS_PER_HOUR: i64 = 3_600;
const SECONDS_PER_MINUTE: i64 = 60;

/// The daily reset, in minutes after midnight UTC: 22:00 Turkish time (UTC+3, K219 (5)). The default of the
/// setting `daily_reset_minute_utc` (P9-355, [`crate::quest::rules::QuestSettings`]), which the instance
/// passes to the functions here.
pub const DAILY_RESET_MINUTE_UTC: u16 = 1_140;

/// A game day, in days since 1970-01-01: the UTC date on which it begins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct GameDay(pub i32);

impl GameDay {
    /// The moment the day begins, when every day begins `reset_minute_utc` minutes after midnight UTC.
    pub fn starts_at(self, reset_minute_utc: u16) -> Timestamp {
        let start = i64::from(self.0)
            .saturating_mul(SECONDS_PER_DAY)
            .saturating_add(i64::from(reset_minute_utc).saturating_mul(SECONDS_PER_MINUTE));
        // Only a day outside the calendar has no such moment; no `Timestamp` lies in one.
        Timestamp::from_second(start).unwrap_or(if self.0 < 0 {
            Timestamp::MIN
        } else {
            Timestamp::MAX
        })
    }
}

/// The game day `now` lies in, when a day begins `reset_minute_utc` minutes after midnight UTC.
pub fn game_day(now: Timestamp, reset_minute_utc: u16) -> GameDay {
    let reset = i64::from(reset_minute_utc).saturating_mul(SECONDS_PER_MINUTE);
    let day = now
        .as_second()
        .saturating_sub(reset)
        .div_euclid(SECONDS_PER_DAY);
    // A `Timestamp` spans the years -9999 to 9999, which are far fewer days than an `i32` holds.
    GameDay(i32::try_from(day).unwrap_or(i32::MAX))
}

/// Whether a daily reset last done at `last` is due at `now`. After a clock that stepped back it is not:
/// the day is done. A `last` more than a day ahead was written by a clock that ran ahead: it counts as
/// due, so that it does not stop the resets of all the days up to it.
pub fn is_reset_due(last: Option<Timestamp>, now: Timestamp, reset_minute_utc: u16) -> bool {
    let today = game_day(now, reset_minute_utc);
    last.is_none_or(|last| {
        let last = game_day(last, reset_minute_utc);
        last < today || last.0 > today.0.saturating_add(1)
    })
}

/// The hour of the day in the server's zone `zone`, 0 to 23: the zone of the setting `server_utc_offset_hours`
/// (UTC+3 on the official server, "Server Time UTC+3" in the client's windows; P9-294).
pub fn server_hour(now: Timestamp, zone: ServerZone) -> u8 {
    let hour = zone
        .wire_s(now.as_second())
        .rem_euclid(SECONDS_PER_DAY)
        .div_euclid(SECONDS_PER_HOUR);
    u8::try_from(hour).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use super::*;

    fn at(text: &str) -> Timestamp {
        text.parse().unwrap()
    }

    fn day(text: &str, reset: u16) -> i32 {
        game_day(at(text), reset).0
    }

    #[test]
    fn the_game_day_changes_at_22_turkish_time() {
        // 2026-12-22 is day 20,809 after 1970-01-01.
        for (text, expected) in [
            ("2026-12-22T21:59:59.999+03:00", 20_808),
            ("2026-12-22T22:00:00+03:00", 20_809),
            ("2026-12-23T21:59:59+03:00", 20_809),
            ("2026-12-23T22:00:00+03:00", 20_810),
        ] {
            assert_eq!(day(text, DAILY_RESET_MINUTE_UTC), expected, "{text}");
        }
        assert_eq!(
            GameDay(20_809).starts_at(DAILY_RESET_MINUTE_UTC),
            at("2026-12-22T22:00:00+03:00")
        );
    }

    #[test]
    fn a_time_before_1970_lies_in_the_day_that_began_before_it() {
        assert_eq!(day("1970-01-01T00:00:00Z", 0), 0);
        assert_eq!(day("1969-12-31T23:59:59Z", 0), -1);
        assert_eq!(day("1970-01-01T00:00:00Z", DAILY_RESET_MINUTE_UTC), -1);
        assert_eq!(GameDay(-1).starts_at(0), at("1969-12-31T00:00:00Z"));
    }

    /// Whatever the operator sets, and however often, a moment has one of two days: its UTC date or
    /// the one before. So the days an operator can open by changing the hour never add up.
    #[test]
    fn a_changed_reset_minute_moves_the_day_by_one_at_most() {
        let mut seen = std::collections::BTreeSet::new();
        for reset in 0..1_440 {
            seen.insert(day("2026-12-22T12:00:00Z", reset));
        }
        assert_eq!(seen.into_iter().collect::<Vec<_>>(), [20_808, 20_809]);
    }

    #[test]
    fn a_reset_is_due_once_a_day_and_never_after_a_step_back() {
        let due =
            |last: &str, now: &str| is_reset_due(Some(at(last)), at(now), DAILY_RESET_MINUTE_UTC);
        let done = "2026-12-22T22:00:01+03:00";
        for (now, expected) in [
            ("2026-12-22T22:00:02+03:00", false),
            ("2026-12-23T21:59:59+03:00", false),
            ("2026-12-23T22:00:00+03:00", true),
            // Three days offline are one reset.
            ("2026-12-26T12:00:00+03:00", true),
            // The clock stepped back over the reset, and passes it again.
            ("2026-12-22T21:59:00+03:00", false),
            ("2026-12-22T22:00:00+03:00", false),
            // The one that did it ran two days ahead.
            ("2026-12-20T21:00:00+03:00", true),
        ] {
            assert_eq!(due(done, now), expected, "{now}");
        }
        assert!(is_reset_due(None, at(done), DAILY_RESET_MINUTE_UTC));
    }

    #[test]
    fn the_hour_is_the_one_of_the_servers_zone() {
        for (text, hour) in [
            ("2026-12-22T00:00:00+03:00", 0),
            ("2026-12-22T06:59:59+03:00", 6),
            ("2026-12-22T23:59:59+03:00", 23),
            ("2026-12-22T21:00:00Z", 0),
            ("1969-12-31T23:00:00Z", 2),
        ] {
            assert_eq!(server_hour(at(text), ServerZone::default()), hour, "{text}");
        }
    }

    /// P9-294: the hour follows the server's zone of the settings (`server_utc_offset_hours`), not a constant.
    #[test]
    fn the_hour_is_that_of_the_configured_zone() {
        let zone = |hours| ServerZone::from_hours(hours).unwrap();
        let noon = at("2026-12-22T12:00:00Z");
        assert_eq!(server_hour(noon, zone(0)), 12);
        assert_eq!(server_hour(noon, zone(3)), 15);
        assert_eq!(server_hour(noon, zone(-5)), 7);
        assert_eq!(server_hour(noon, zone(14)), 2);
    }
}

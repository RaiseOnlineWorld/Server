//! The server's local time on the wire. The official server writes the end of a timed thing (an item, a
//! binding, a registered animal, a premium) in its local time, UTC+3, as if that were UTC, and only
//! `Client_UpdateServerTime` in real UTC (recordings of 2026-12-04 to 2026-12-22,
//! `docs/phase-4/wire-times.md`). The client compares a premium's end with the PC's own clock, very likely
//! its local time, so a real UTC end would run out 3 hours early for a player in Turkey.
//!
//! **One place.** Memory, the database and every check of the server hold real UTC. The offset is added
//! where a record is written, by [`ServerZone`] and by nothing else; it is a setting of the server
//! (`server_utc_offset_hours`), carried by the player ([`crate::player::Player::server_zone`]).
//!
//! Not shifted, because no recording dates them: the end of a rune (`RuinExpirationTime`) and the craft
//! cooldown (`TimeDuration`).

use ro_protocol::facts;

const SECONDS_PER_HOUR: i64 = 3600;
/// The offsets that exist, in hours (UTC-12 to UTC+14).
const HOURS: std::ops::RangeInclusive<i8> = -12..=14;

/// How far the server's local time is ahead of UTC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerZone {
    ahead_s: i64,
}

impl Default for ServerZone {
    /// The official server's zone, UTC+3.
    fn default() -> Self {
        Self {
            ahead_s: facts::UDP_DATE_TIME_SERVER_LOCAL_OFFSET_S,
        }
    }
}

impl ServerZone {
    /// The zone `hours` ahead of UTC; `None` for an offset that does not exist.
    pub fn from_hours(hours: i8) -> Option<Self> {
        HOURS.contains(&hours).then(|| Self {
            ahead_s: i64::from(hours).saturating_mul(SECONDS_PER_HOUR),
        })
    }

    /// The moment `utc_s` (Unix seconds) as the wire carries it: the local clock read as if it were UTC.
    pub const fn wire_s(self, utc_s: i64) -> i64 {
        utc_s.saturating_add(self.ahead_s)
    }

    /// The moment `utc_ms` (Unix milliseconds) as the wire carries it, like [`Self::wire_s`]: the quest dates
    /// keep their milliseconds (Phase 5, `docs/phase-5/re-turn-in-answers.md`).
    pub const fn wire_ms(self, utc_ms: i64) -> i64 {
        utc_ms.saturating_add(self.ahead_s.saturating_mul(1_000))
    }

    /// The end `utc_s` (Unix seconds) in the client's `i32`: an end beyond the field is its last second, as
    /// "never" may be stored, and no record fails for it.
    pub fn wire_end(self, utc_s: i64) -> i32 {
        i32::try_from(self.wire_s(utc_s)).unwrap_or(i32::MAX)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_official_zone_is_three_hours_ahead() {
        assert_eq!(ServerZone::default().wire_s(1_000), 11_800);
        assert_eq!(ServerZone::from_hours(3), Some(ServerZone::default()));
        assert_eq!(ServerZone::default().wire_ms(1_000), 10_801_000);
    }

    #[test]
    fn only_offsets_that_exist_are_taken() {
        for hours in [-12, 0, 14] {
            let zone = ServerZone::from_hours(hours).unwrap();
            assert_eq!(zone.wire_s(0), i64::from(hours) * 3600);
        }
        for hours in [i8::MIN, -13, 15, i8::MAX] {
            assert_eq!(ServerZone::from_hours(hours), None, "{hours}");
        }
    }

    #[test]
    fn an_end_beyond_the_field_is_its_last_second() {
        let last = i64::from(i32::MAX);
        let zone = ServerZone::default();
        assert_eq!(zone.wire_end(last - 10_801), i32::MAX - 1);
        for end in [last - 10_800, last - 10_799, last, i64::MAX] {
            assert_eq!(zone.wire_end(end), i32::MAX, "{end}");
        }
    }
}

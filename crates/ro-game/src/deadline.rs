//! Game deadlines (final review A I-3): every `Instant + Duration` of the game goes through here.
//!
//! `Instant + Duration` panics when the sum leaves the clock's range, and `Duration * u32` panics
//! when the product overflows; a panic in a tick closes the instance with every player in it. The
//! durations come from content columns (an `f32` cast time read as seconds reaches about 1.8e19 s),
//! stored rows and settings, so a value no tick can reach ends as a refusal or a capped wait, never
//! as a panic:
//!
//! - [`deadline`]: `now + after`, or `None`. The caller refuses what it planned (a cast, a buff, an
//!   over-time slot), so nothing is charged.
//! - [`lock_until`]: the end of a lock where a refusal is no answer (a cooldown, a freeze, a release
//!   floor, a record's life): a wait beyond [`LONGEST_WAIT`] holds [`LONGEST_WAIT`], which for a
//!   player never ends.
//! - [`scaled`]: `d × percent / 100`, or `None`.

use std::time::{Duration, Instant};

/// The percent base of [`scaled`].
const PERCENT: u32 = 100;

/// The longest wait a lock holds: `u32::MAX` seconds (about 136 years), the range of the widest
/// duration column of the content (`MAGIC_TYPE4.Duration`, `MAGIC_TYPE7`/`MAGIC_TYPE9`
/// `duration_seconds`, whole seconds in a `u32`). Every clock the server runs on (Windows, Linux)
/// holds it after any reading.
pub const LONGEST_WAIT: Duration = Duration::from_secs(u32::MAX as u64);

/// `now + after`, or `None` when the sum leaves the clock's range.
pub fn deadline(now: Instant, after: Duration) -> Option<Instant> {
    now.checked_add(after)
}

/// The end of a lock of `after` from `now`: `after` capped at [`LONGEST_WAIT`]. A clock that cannot
/// hold even that (none the server runs on) ends the lock at `now`, with an `error` line.
pub fn lock_until(now: Instant, after: Duration) -> Instant {
    now.checked_add(after.min(LONGEST_WAIT)).unwrap_or_else(|| {
        tracing::error!(
            after_s = after.as_secs(),
            "the clock cannot hold the longest wait: the lock ends now"
        );
        now
    })
}

/// `d × percent / 100`, or `None` when the product overflows.
pub fn scaled(d: Duration, percent: u32) -> Option<Duration> {
    d.checked_mul(percent).map(|product| product / PERCENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_deadline_beyond_the_clock_is_none() {
        let now = Instant::now();
        assert_eq!(deadline(now, Duration::MAX), None);
        assert_eq!(
            deadline(now, Duration::from_secs(5)),
            now.checked_add(Duration::from_secs(5))
        );
    }

    #[test]
    fn a_lock_beyond_the_longest_wait_holds_the_longest_wait() {
        let now = Instant::now();
        assert!(
            now.checked_add(LONGEST_WAIT).is_some(),
            "the clock holds the longest wait"
        );
        assert_eq!(
            lock_until(now, Duration::MAX).duration_since(now),
            LONGEST_WAIT
        );
        assert_eq!(
            lock_until(now, Duration::from_millis(1500)).duration_since(now),
            Duration::from_millis(1500)
        );
    }

    #[test]
    fn a_scaled_duration_that_overflows_is_none() {
        assert_eq!(scaled(Duration::MAX, 50), None);
        assert_eq!(
            scaled(Duration::from_secs(2), 90),
            Some(Duration::from_millis(1800))
        );
    }
}

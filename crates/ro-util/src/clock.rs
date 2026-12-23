//! The injected clock (R-ARCH-8): production code never reads the system time directly.

use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// A source of monotonic and wall-clock time.
pub trait Clock: Send + Sync + 'static {
    /// Monotonic time.
    fn now(&self) -> Instant;
    /// Wall-clock time as milliseconds since the Unix epoch.
    fn unix_millis(&self) -> i64;
}

/// The real clock. The only place that reads the system time.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }

    fn unix_millis(&self) -> i64 {
        match SystemTime::now().duration_since(UNIX_EPOCH) {
            Ok(d) => i64::try_from(d.as_millis()).unwrap_or(i64::MAX),
            // The system clock is set before the epoch.
            Err(_) => 0,
        }
    }
}

/// A clock that only moves when [`ManualClock::advance`] is called. For tests.
#[derive(Debug)]
pub struct ManualClock {
    start: Instant,
    start_unix_millis: i64,
    unix_millis: AtomicI64,
}

impl ManualClock {
    /// Creates a clock whose wall-clock time starts at `start_unix_millis`.
    pub fn new(start_unix_millis: i64) -> Self {
        Self {
            start: Instant::now(),
            start_unix_millis,
            unix_millis: AtomicI64::new(start_unix_millis),
        }
    }

    /// Moves both the monotonic and the wall-clock time forward by `d`.
    pub fn advance(&self, d: Duration) {
        let millis = i64::try_from(d.as_millis()).unwrap_or(i64::MAX);
        self.unix_millis
            .update(Ordering::SeqCst, Ordering::SeqCst, |cur| {
                cur.saturating_add(millis)
            });
    }
}

impl Clock for ManualClock {
    fn now(&self) -> Instant {
        let elapsed = self
            .unix_millis
            .load(Ordering::SeqCst)
            .saturating_sub(self.start_unix_millis);
        let elapsed = Duration::from_millis(u64::try_from(elapsed).unwrap_or(0));
        self.start.checked_add(elapsed).unwrap_or(self.start)
    }

    fn unix_millis(&self) -> i64 {
        self.unix_millis.load(Ordering::SeqCst)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_clock_advances() {
        let c = ManualClock::new(1_000);
        c.advance(Duration::from_millis(250));
        assert_eq!(c.unix_millis(), 1_250);
    }

    #[test]
    fn manual_clock_moves_monotonic_time_too() {
        let c = ManualClock::new(0);
        let before = c.now();
        c.advance(Duration::from_secs(2));
        assert_eq!(c.now().duration_since(before), Duration::from_secs(2));
    }

    #[test]
    fn manual_clock_saturates_instead_of_overflowing() {
        let c = ManualClock::new(i64::MAX - 1);
        c.advance(Duration::from_secs(10));
        assert_eq!(c.unix_millis(), i64::MAX);
    }

    #[test]
    fn system_clock_reports_a_plausible_time() {
        // 2020-01-01T00:00:00Z in milliseconds.
        assert!(SystemClock.unix_millis() > 1_577_836_800_000);
    }
}

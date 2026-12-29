//! The bad packets of a live connection (P9-593): a datagram that does not parse, or whose header could
//! not have been written by a correct sender, is dropped and counted; the connection goes on. It closes
//! only when bad packets keep coming faster than a quota, period after period.
//!
//! This is the engine's model (RE `docs/phase-9/re-p9-593-malformed-datagram-handling.md`): UE 5.8 hands
//! such packets to `FDDoSDetection` (`EscalateQuotaBadPacketsPerSec`, `CooloffTime`) and to the
//! connection's fault recovery (`EscalateQuotaFaultsPerPeriod`, `EscalationCountTolerance`), which
//! disconnect only once the fault rate crosses its quota. The engine's values come from its config, which
//! the client does not ship; ours are guessed and registered (`docs/phase-8/guessed-values.md`).
//!
//! A datagram that fails the session id, client id or sequence window check is not a bad packet of this
//! connection: anybody can send one from the player's address, so it is dropped without a count.

use std::time::{Duration, Instant};

/// Most bad packets one period may hold before it counts as over the quota (the engine's
/// `EscalateQuotaBadPacketsPerSec`). 16, guessed: a correct client sends none.
pub const BAD_PACKETS_PER_PERIOD: u32 = 16;
/// The length of one period ([`BAD_PACKETS_PER_PERIOD`] is per second in the engine). 1 s, guessed.
pub const BAD_PACKET_PERIOD: Duration = Duration::from_secs(1);
/// How many periods over the quota close the connection (the engine's `EscalationCountTolerance`). 3,
/// guessed.
pub const BAD_PERIOD_TOLERANCE: u32 = 3;
/// After this long without a period over the quota, the count of such periods starts again (the engine's
/// `CooloffTime`). 10 s, guessed.
pub const BAD_PACKET_COOLOFF: Duration = Duration::from_secs(10);

/// The bad packets of one connection.
#[derive(Debug, Clone, Default)]
pub(crate) struct BadPackets {
    /// When the running period began.
    period_start: Option<Instant>,
    /// Bad packets in the running period.
    in_period: u32,
    /// Periods over the quota since the last cool-off.
    strikes: u32,
    /// When the last period went over the quota.
    last_strike: Option<Instant>,
    /// Every bad packet of the connection.
    total: u64,
}

impl BadPackets {
    /// Counts one bad packet at `now`; `true` when the connection must close: the quota was crossed in
    /// [`BAD_PERIOD_TOLERANCE`] periods, each within [`BAD_PACKET_COOLOFF`] of the one before.
    pub(crate) fn note(&mut self, now: Instant) -> bool {
        self.total = self.total.saturating_add(1);
        let is_new_period = self
            .period_start
            .is_none_or(|start| now.saturating_duration_since(start) >= BAD_PACKET_PERIOD);
        if is_new_period {
            self.period_start = Some(now);
            self.in_period = 0;
        }
        self.in_period = self.in_period.saturating_add(1);
        if self.in_period == BAD_PACKETS_PER_PERIOD.saturating_add(1) {
            let is_cooled_off = self
                .last_strike
                .is_none_or(|last| now.saturating_duration_since(last) >= BAD_PACKET_COOLOFF);
            self.strikes = if is_cooled_off {
                1
            } else {
                self.strikes.saturating_add(1)
            };
            self.last_strike = Some(now);
        }
        self.strikes >= BAD_PERIOD_TOLERANCE
    }

    /// Every bad packet of the connection.
    pub(crate) fn total(&self) -> u64 {
        self.total
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sends `count` bad packets at `at`; whether the last one closes.
    fn burst(bad: &mut BadPackets, at: Instant, count: u32) -> bool {
        let mut closes = false;
        for _ in 0..count {
            closes = bad.note(at);
        }
        closes
    }

    #[test]
    fn the_quota_crossed_in_enough_periods_closes() {
        let start = Instant::now();
        let mut bad = BadPackets::default();
        let over = BAD_PACKETS_PER_PERIOD + 1;
        for period in 0..BAD_PERIOD_TOLERANCE - 1 {
            let at = start + BAD_PACKET_PERIOD * period;
            assert!(!burst(&mut bad, at, over), "period {period}");
        }
        let last = start + BAD_PACKET_PERIOD * (BAD_PERIOD_TOLERANCE - 1);
        assert!(!burst(&mut bad, last, BAD_PACKETS_PER_PERIOD));
        assert!(bad.note(last));
        assert_eq!(
            bad.total(),
            u64::from(over) * u64::from(BAD_PERIOD_TOLERANCE)
        );
    }

    #[test]
    fn the_quota_itself_never_closes() {
        let start = Instant::now();
        let mut bad = BadPackets::default();
        for period in 0..10 * BAD_PERIOD_TOLERANCE {
            let at = start + BAD_PACKET_PERIOD * period;
            assert!(!burst(&mut bad, at, BAD_PACKETS_PER_PERIOD), "{period}");
        }
    }

    #[test]
    fn periods_over_the_quota_far_apart_cool_off() {
        let start = Instant::now();
        let mut bad = BadPackets::default();
        let over = BAD_PACKETS_PER_PERIOD + 1;
        for strike in 0..10 * BAD_PERIOD_TOLERANCE {
            let at = start + BAD_PACKET_COOLOFF * strike;
            assert!(!burst(&mut bad, at, over), "{strike}");
        }
    }
}

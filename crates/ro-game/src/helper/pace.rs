//! The pace of a player's helper requests: the official cooldown between two starts or stops
//! ([`SWITCH_COOLDOWN`]), one answer a tick, and one log line a second. A changed client can put hundreds
//! of calls into one datagram, and every change is told to all who see the player.

use std::time::{Duration, Instant};

use super::rules::SWITCH_COOLDOWN;
use crate::violation::ViolationKind;

/// What the pace of a player needs to know. It lives with the player's stay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HelperPace {
    /// When the client's last start or stop was carried out; a stop of the server is not one.
    switched_at: Option<Instant>,
    /// The ticks of the last judged start or stop, status request and refused item.
    answered: Option<u64>,
    status: Option<u64>,
    refused: Option<u64>,
    /// When a flood and when another violation was last logged; between two lines of a kind it is counted
    /// only.
    flood_logged_at: Option<Instant>,
    other_logged_at: Option<Instant>,
    /// The text of the answer the client gets at the end of the tick.
    pub(crate) answer: Option<&'static str>,
    /// Whether the client gets the status at the end of the tick.
    pub(crate) status_due: bool,
    /// Whether the client and the observers were last told that the helper runs.
    pub(crate) told: bool,
    /// The part of a second that ran before the last stop and is not counted yet.
    part: Duration,
}

impl HelperPace {
    /// Whether `tick` has not answered a start or stop yet; from now on it has.
    pub fn first_answer(&mut self, tick: u64) -> bool {
        self.answered.replace(tick) != Some(tick)
    }

    /// Whether `tick` has not answered a status request yet; from now on it has.
    pub fn first_status(&mut self, tick: u64) -> bool {
        self.status.replace(tick) != Some(tick)
    }

    /// Whether `tick` has not refused an item yet; from now on it has.
    pub fn first_refusal(&mut self, tick: u64) -> bool {
        self.refused.replace(tick) != Some(tick)
    }

    /// Whether the client may start or stop the helper at `now`: its last start or stop was
    /// [`SWITCH_COOLDOWN`] ago or more.
    pub fn may_switch(&self, now: Instant) -> bool {
        self.switched_at
            .is_none_or(|last| now.saturating_duration_since(last) >= SWITCH_COOLDOWN)
    }

    /// The client's start or stop was carried out at `now`.
    pub fn switched(&mut self, now: Instant) {
        self.switched_at = Some(now);
    }

    /// Whether a violation of `kind` at `now` is logged: none of it was for `interval`. From now on one
    /// was. A flood does not keep the others out of the log.
    pub fn may_log(&mut self, kind: ViolationKind, now: Instant, interval: Duration) -> bool {
        let logged_at = match kind {
            ViolationKind::FloodRate => &mut self.flood_logged_at,
            _ => &mut self.other_logged_at,
        };
        let due = logged_at.is_none_or(|last| now.saturating_duration_since(last) >= interval);
        if due {
            *logged_at = Some(now);
        }
        due
    }

    /// The helper starts at `now`: where its uncounted time begins, the part of a second left from the
    /// last run included.
    pub fn started(&mut self, now: Instant) -> Instant {
        let part = std::mem::take(&mut self.part);
        now.checked_sub(part).unwrap_or(now)
    }

    /// The helper stops at `now`, its time counted up to `counted_until`.
    pub fn stopped(&mut self, now: Instant, counted_until: Instant) {
        self.part = now.saturating_duration_since(counted_until);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_switch_waits_ten_seconds_after_the_last_one() {
        let (mut pace, start) = (HelperPace::default(), Instant::now());
        assert!(pace.may_switch(start), "never switched");
        pace.switched(start);
        let at = |ms| start + Duration::from_millis(ms);
        let allowed: Vec<bool> = [0, 1, 9_999, 10_000, 10_001]
            .into_iter()
            .map(|ms| pace.may_switch(at(ms)))
            .collect();
        assert_eq!(allowed, [false, false, false, true, true]);
        // A run that starts and stops without the client's start or stop (the server's own) is not noted:
        // the next switch is judged by the client's last one.
        let counted = pace.started(at(5_000));
        pace.stopped(at(6_000), counted);
        assert!(pace.may_switch(at(10_000)));
        assert!(!pace.may_switch(at(9_999)));
    }

    #[test]
    fn a_violation_is_logged_once_an_interval() {
        let (mut pace, start) = (HelperPace::default(), Instant::now());
        let second = Duration::from_secs(1);
        let logged: Vec<bool> = [0, 1, 999, 1000, 1001]
            .into_iter()
            .map(|ms| {
                pace.may_log(
                    ViolationKind::FloodRate,
                    start + Duration::from_millis(ms),
                    second,
                )
            })
            .collect();
        assert_eq!(logged, [true, false, false, true, false]);
        // A flood that was just logged does not hide another kind.
        let other = ViolationKind::UnexpectedMessage;
        assert!(pace.may_log(other, start, second));
        assert!(!pace.may_log(other, start, second));
    }
}

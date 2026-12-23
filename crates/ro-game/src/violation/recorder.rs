//! The one place an instance records the violations of its players (R-SEC-3; Phase 4 Task 20, I-5).
//!
//! A changed client can put hundreds of refused requests into one datagram. Every violation is counted
//! in `ro_violations_total{kind}`, but of one player and kind only the first of a second
//! ([`LOG_INTERVAL`]) is logged as it is; the rest of that second becomes one line with their number,
//! their highest severity and what the last one was.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use ro_util::CharacterId;

use super::{Severity, Violation, ViolationCounters, ViolationKind};
use crate::movement::SpeedMeasure;

/// How long the repeats of a logged violation are counted instead of logged.
pub const LOG_INTERVAL: Duration = Duration::from_secs(1);

/// The violations that followed a logged one inside its interval.
#[derive(Debug, Clone, Copy)]
struct Repeats {
    logged_at: Instant,
    count: u64,
    severity: Severity,
    last: &'static str,
}

/// Counts every violation of an instance and logs what [the module](self) says.
#[derive(Debug)]
pub struct ViolationRecorder {
    counters: ViolationCounters,
    /// By player and kind; an entry lasts one interval. `None`: a violation that names no player.
    recent: HashMap<(Option<CharacterId>, ViolationKind), Repeats>,
}

impl ViolationRecorder {
    /// A recorder over `counters`.
    pub fn new(counters: ViolationCounters) -> Self {
        Self {
            counters,
            recent: HashMap::new(),
        }
    }

    /// Records `violation`, which happened at `now`.
    pub fn record(&mut self, violation: &Violation, now: Instant) {
        if self.is_first(violation, now) {
            violation.record(&self.counters);
        } else {
            violation.count(&self.counters);
        }
    }

    /// Records a refused move at `now`; its line carries the speed check's `measure`.
    pub fn record_move(
        &mut self,
        violation: &Violation,
        measure: Option<&SpeedMeasure>,
        now: Instant,
    ) {
        if self.is_first(violation, now) {
            violation.record_move(&self.counters, measure);
        } else {
            violation.count(&self.counters);
        }
    }

    /// Logs the number of the repeats whose interval is over at `now`. Once per tick.
    pub fn flush(&mut self, now: Instant) {
        self.recent.retain(|(character, kind), repeats| {
            let lasts = now.saturating_duration_since(repeats.logged_at) < LOG_INTERVAL;
            if !lasts {
                repeats.log(*character, *kind);
            }
            lasts
        });
    }

    /// Whether `violation` is logged; a repeat is noted.
    fn is_first(&mut self, violation: &Violation, now: Instant) -> bool {
        let key = (violation.context.character, violation.kind);
        if let Some(repeats) = self.recent.get_mut(&key) {
            if now.saturating_duration_since(repeats.logged_at) < LOG_INTERVAL {
                repeats.count = repeats.count.saturating_add(1);
                repeats.severity = repeats.severity.max(violation.severity);
                repeats.last = violation.context.detail;
                return false;
            }
            repeats.log(key.0, key.1);
        }
        self.recent.insert(
            key,
            Repeats {
                logged_at: now,
                count: 0,
                severity: violation.severity,
                last: violation.context.detail,
            },
        );
        true
    }
}

impl Repeats {
    fn log(&self, character: Option<CharacterId>, kind: ViolationKind) {
        if self.count == 0 {
            return;
        }
        tracing::warn!(
            kind = kind.as_str(),
            severity = self.severity.as_str(),
            character_id = character.map(|c| c.0),
            count = self.count,
            last = self.last,
            "violations repeated"
        );
    }
}

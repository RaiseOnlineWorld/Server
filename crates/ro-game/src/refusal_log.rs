//! The record of the client requests the server refuses on purpose (Phase 8 Task 2, K219 (7),
//! [`ro_protocol::refusal`]): every one is counted, and each connection logs the first of a record and
//! then at most one line per [`REFUSAL_LOG_INTERVAL`] with the number of repeats since.
//!
//! `ro_refused_calls_total{level}` counts all of them. A refusal above
//! [`RefusalLevel::Expected`] is also a violation, `ro_violations_total{kind="refused_call"}`.

use crate::violation::{ViolationCounters, ViolationKind};
use ro_protocol::refusal::{Answer, Refusal, RefusalLevel};
use ro_util::CharacterId;
use ro_util::source_places::{LogGate, REPEATED_LINE_INTERVAL};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// The shortest time between two log lines about one record from one connection. Guessed
/// (`docs/phase-8/guessed-values.md`).
pub const REFUSAL_LOG_INTERVAL: Duration = REPEATED_LINE_INTERVAL;

/// What one connection logged about its refused requests. Its keys are the record ids of the generated
/// table, so a client cannot make it grow past that table.
#[derive(Debug, Default)]
pub struct RefusalLog {
    logged: HashMap<&'static str, LogGate>,
}

impl RefusalLog {
    /// Counts one refused request of `character` and logs it when its interval is over: `warn` for a
    /// violation, `debug` for a request the unmodified client sends by itself.
    pub fn record(
        &mut self,
        refusal: &'static Refusal,
        character: CharacterId,
        now: Instant,
        counters: &ViolationCounters,
    ) {
        counters.refused_call(refusal.level);
        let Some(repeats) = self.due(refusal.record, now) else {
            return;
        };
        let answer = match refusal.answer {
            Answer::None => "none",
            Answer::Record(id) => id,
        };
        if refusal.level == RefusalLevel::Expected {
            tracing::debug!(
                character_id = character.0,
                record = refusal.record,
                answer,
                decision = refusal.decision,
                repeats,
                "client request refused"
            );
        } else {
            tracing::warn!(
                kind = ViolationKind::RefusedCall.as_str(),
                severity = refusal.level.as_str(),
                character_id = character.0,
                record = refusal.record,
                answer,
                decision = refusal.decision,
                repeats,
                "client request refused"
            );
        }
    }

    /// The repeats since the last line about `record` when a new line is due; `None` inside the
    /// interval, where the request is counted as a repeat.
    fn due(&mut self, record: &'static str, now: Instant) -> Option<u64> {
        let gate = self.logged.entry(record).or_default();
        gate.due(now, REFUSAL_LOG_INTERVAL)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One line at the first request, one after each full interval with the repeats in between; every
    /// record and every connection has its own.
    #[test]
    fn a_repeated_refused_call_logs_once_per_interval() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut log = RefusalLog::default();
        assert_eq!(log.due("rpc:C.A", at(0)), Some(0));
        assert_eq!(log.due("rpc:C.A", at(1)), None);
        assert_eq!(log.due("rpc:C.A", at(59_999)), None);
        assert_eq!(log.due("rpc:C.B", at(59_999)), Some(0), "another record");
        assert_eq!(log.due("rpc:C.A", at(60_000)), Some(2));
        assert_eq!(log.due("rpc:C.A", at(119_999)), None);
        assert_eq!(log.due("rpc:C.A", at(120_000)), Some(1));
        assert_eq!(log.logged.len(), 2);
        assert_eq!(
            RefusalLog::default().due("rpc:C.A", at(1)),
            Some(0),
            "another connection"
        );
    }
}

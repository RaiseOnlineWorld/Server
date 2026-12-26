//! The log of one connection's violations (Phase 8 Task 4): every one is counted, and a kind with its
//! detail (and its opcode, so that each unknown opcode shows once) writes at most one line per
//! [`VIOLATION_LOG_INTERVAL`] with the number of repeats since. Without it a client could write as many
//! lines as it may send messages, and fill the disk.
//!
//! The zone endpoints use it: one log per logged-in connection, and one per endpoint for everything that
//! has not logged in, because a stranger opens connections at will. An instance limits the lines of its
//! players with the same period, by player and kind ([`crate::violation::ViolationRecorder`]).

use crate::refusal_log::REFUSAL_LOG_INTERVAL;
use crate::violation::{Violation, ViolationCounters, ViolationKind};
use ro_util::source_places::LogGate;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// The shortest time between two lines about the same violation: that of the refused requests.
pub(crate) const VIOLATION_LOG_INTERVAL: Duration = REFUSAL_LOG_INTERVAL;

/// What was logged. The keys are our own texts and one byte, so a client cannot make it grow.
#[derive(Debug, Default)]
pub(crate) struct ViolationLog {
    logged: HashMap<(ViolationKind, &'static str, Option<u8>), LogGate>,
}

impl ViolationLog {
    /// Counts `violation` and logs it when its line is due.
    pub(crate) fn record(
        &mut self,
        violation: &Violation,
        now: Instant,
        counters: &ViolationCounters,
    ) {
        let context = &violation.context;
        let key = (violation.kind, context.detail, context.opcode);
        let gate = self.logged.entry(key).or_default();
        match gate.due(now, VIOLATION_LOG_INTERVAL) {
            Some(repeats) => violation.record_after(repeats, counters),
            None => violation.count(counters),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use super::*;
    use crate::violation::{Severity, ViolationContext};
    use metrics_exporter_prometheus::PrometheusBuilder;
    use std::io;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct Lines(Arc<Mutex<Vec<u8>>>);

    impl io::Write for Lines {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn violation(opcode: u8) -> Violation {
        Violation {
            kind: ViolationKind::UnknownOpcode,
            severity: Severity::Low,
            context: ViolationContext {
                character: None,
                opcode: Some(opcode),
                detail: "test",
            },
        }
    }

    /// Fifty violations a second for two minutes write two lines, not six thousand; all are counted.
    #[test]
    fn a_repeated_violation_writes_one_line_a_minute() {
        let recorder = PrometheusBuilder::new().build_recorder();
        let handle = recorder.handle();
        let counters = metrics::with_local_recorder(&recorder, ViolationCounters::register);
        let lines = Lines::default();
        let writer = lines.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer(move || writer.clone())
            .finish();
        let start = Instant::now();
        let mut log = ViolationLog::default();
        tracing::subscriber::with_default(subscriber, || {
            for n in 0..6_000_u64 {
                let now = start + Duration::from_millis(n * 20);
                log.record(&violation(1), now, &counters);
            }
            log.record(&violation(2), start, &counters);
        });
        let text = String::from_utf8(lines.0.lock().unwrap().clone()).unwrap();
        assert_eq!(text.lines().count(), 3, "two and the other opcode: {text}");
        assert!(text.contains("repeats=2999"), "{text}");
        assert!(
            handle
                .render()
                .contains("ro_violations_total{kind=\"unknown_opcode\"} 6001"),
            "{}",
            handle.render()
        );
    }
}

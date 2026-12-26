//! The violations an endpoint sees on a connection that has logged in go to the player's instance, where
//! they count (Phase 8 Task 19, `instance/policy.rs`).
//!
//! **Only after the login.** A report needs the [`AdmissionId`] that World gave for a login that
//! succeeded, so there is no way to send one for a stranger, whatever character a stranger names.

use crate::instance::InstanceInput;
use crate::violation::{Severity, Violation, ViolationKind};
use crate::violation_policy::CAUSE_GAP;
use crate::world::AdmissionId;
use ro_util::CharacterId;
use std::collections::HashMap;
use std::time::Instant;
use tokio::sync::mpsc;

/// What was reported of one connection.
#[derive(Debug, Default)]
pub(super) struct ViolationReports {
    /// By kind and severity, so a mild violation hides no serious one.
    last: HashMap<(ViolationKind, Severity), Instant>,
}

impl ViolationReports {
    /// Reports `violation` of `character`, admitted as `admission`, to its instance `tx`. At most one of a
    /// kind in [`CAUSE_GAP`], because no more count: a flood does not fill the queue it is about. Never
    /// waits; a full queue drops the report.
    pub(super) fn send(
        &mut self,
        tx: &mpsc::Sender<InstanceInput>,
        (character, admission): (CharacterId, AdmissionId),
        violation: &Violation,
        now: Instant,
    ) {
        // `Low` never has a consequence.
        if violation.severity == Severity::Low {
            return;
        }
        let last = self.last.get(&(violation.kind, violation.severity));
        if last.is_some_and(|last| now.saturating_duration_since(*last) < CAUSE_GAP) {
            return;
        }
        self.last.insert((violation.kind, violation.severity), now);
        let _ = tx.try_send(InstanceInput::Violation {
            character,
            admission,
            violation: *violation,
            at: now,
        });
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use super::*;
    use crate::violation::ViolationContext;
    use std::time::Duration;

    #[test]
    fn a_flood_sends_one_report_a_second_and_hides_nothing_worse() {
        let (tx, mut rx) = mpsc::channel(16);
        let who = (CharacterId(1), AdmissionId::new(1));
        let violation = |severity| Violation {
            kind: ViolationKind::MalformedPacket,
            severity,
            context: ViolationContext::default(),
        };
        let start = Instant::now();
        let mut reports = ViolationReports::default();
        for ms in 0..2_000 {
            let now = start + Duration::from_millis(ms);
            reports.send(&tx, who, &violation(Severity::Medium), now);
            reports.send(&tx, who, &violation(Severity::Low), now);
        }
        reports.send(&tx, who, &violation(Severity::High), start);
        let mut got = Vec::new();
        while let Ok(InstanceInput::Violation { violation, .. }) = rx.try_recv() {
            got.push(violation.severity);
        }
        assert_eq!(got, [Severity::Medium, Severity::Medium, Severity::High]);
    }
}

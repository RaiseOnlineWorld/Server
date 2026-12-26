//! Client violations the side services record (R-SEC-3): ro-social has its own kinds (it does not
//! depend on ro-game, R-ARCH-5). A violation is counted in `ro_social_violations_total{kind}` and
//! logged at `debug` with the socket id and a fixed detail, never a client value (R-SEC-1).
//!
//! **Reports (P9-288, Phase 8 plan Task 19: "a violation seen elsewhere arrives as a message").** A
//! violation of a socket whose character the server knows, a bound chat socket or a session-verified clan
//! socket, is also handed to the server wiring as a [`SocialReport`]; the wiring gives it to the player's
//! instance, whose rules judge it like the zone endpoints' reports. A violation of a socket without a
//! known character is never reported: a stranger could name anybody there.

use std::fmt::Display;

use tokio::sync::mpsc;

/// The counter of the side services' client violations, by kind.
pub const VIOLATIONS_TOTAL: &str = "ro_social_violations_total";

/// Most reports that wait for the server wiring (ours). A full queue drops the newest report; the
/// violation is counted and logged anyway, and the rules count one cause once a second at most.
pub const REPORT_QUEUE: usize = 256;

/// A client violation of a side-service socket.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SocialViolation {
    /// A chat event of a socket that is not bound to a character.
    Unbound,
    /// The client's registration or claim disagrees with the identity the server found.
    BindingMismatch,
    /// Chat lines over the rate.
    Flood,
    /// A payload that breaks its shape or bounds.
    Malformed,
    /// A chat type the service does not take.
    UnexpectedType,
    /// An event the server refuses on purpose above the level `expected` (K219 (7), [`crate::refused`]):
    /// counted and logged only, as the zone's refused calls, never reported to the rules.
    RefusedEvent,
}

impl SocialViolation {
    /// The `kind` label.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unbound => "unbound",
            Self::BindingMismatch => "binding_mismatch",
            Self::Flood => "flood",
            Self::Malformed => "malformed",
            Self::UnexpectedType => "unexpected_type",
            Self::RefusedEvent => "refused_event",
        }
    }

    /// Counts the violation and logs it at `debug`. `detail` is ours or a shape, never a value.
    pub(crate) fn record(self, service: &'static str, sid: &impl Display, detail: &str) {
        metrics::counter!(VIOLATIONS_TOTAL, "kind" => self.as_str()).increment(1);
        tracing::debug!(service, %sid, kind = self.as_str(), detail, "client violation");
    }

    /// [`Self::record`] of the socket of `character`, as the server found it, and the report of it.
    pub(crate) fn record_of(
        self,
        service: &'static str,
        sid: &impl Display,
        detail: &'static str,
        character: i64,
        reports: &Reports,
    ) {
        self.record(service, sid, detail);
        reports.send(SocialReport {
            character,
            violation: self,
            service,
            detail,
        });
    }
}

/// A violation of a socket whose character the server knows (P9-288).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SocialReport {
    /// The character of the socket (`PlayerId`): the one the server bound or verified it to, never the
    /// client's claim.
    pub character: i64,
    /// What it was.
    pub violation: SocialViolation,
    /// The side service: `chat` or `clan`.
    pub service: &'static str,
    /// The fixed description of the check that failed.
    pub detail: &'static str,
}

/// Where the side services put their reports. Without a receiver they go nowhere.
#[derive(Debug, Clone, Default)]
pub(crate) struct Reports {
    tx: Option<mpsc::Sender<SocialReport>>,
}

impl Reports {
    /// The reports and their receiver.
    pub(crate) fn channel() -> (Self, mpsc::Receiver<SocialReport>) {
        let (tx, rx) = mpsc::channel(REPORT_QUEUE);
        (Self { tx: Some(tx) }, rx)
    }

    /// Hands `report` on without waiting: a socket handler never waits for the server.
    fn send(&self, report: SocialReport) {
        if let Some(tx) = &self.tx
            && tx.try_send(report).is_err()
        {
            tracing::debug!(
                service = report.service,
                kind = report.violation.as_str(),
                "violation report dropped: the queue is full or nobody takes it"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use super::*;

    #[test]
    fn a_report_names_the_character_the_server_found() {
        let (reports, mut rx) = Reports::channel();
        SocialViolation::Flood.record_of("chat", &"sid", "over the rate", 801, &reports);
        assert_eq!(
            rx.try_recv().unwrap(),
            SocialReport {
                character: 801,
                violation: SocialViolation::Flood,
                service: "chat",
                detail: "over the rate",
            }
        );
        assert!(rx.try_recv().is_err(), "one violation, one report");
    }

    #[test]
    fn a_full_queue_drops_the_report_and_never_waits() {
        let (reports, mut rx) = Reports::channel();
        let over = REPORT_QUEUE + 3;
        for _ in 0..over {
            SocialViolation::Malformed.record_of("chat", &"sid", "text", 1, &reports);
        }
        let mut queued = 0;
        while rx.try_recv().is_ok() {
            queued += 1;
        }
        assert_eq!(queued, REPORT_QUEUE);
    }

    #[test]
    fn without_a_receiver_nothing_is_reported() {
        // Vacuum guard of the case: the default has no queue at all.
        assert!(Reports::default().tx.is_none());
        SocialViolation::Flood.record_of("clan", &"sid", "x", 1, &Reports::default());
    }
}

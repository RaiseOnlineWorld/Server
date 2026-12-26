//! What a client says about its own machine (Phase 8 Task 20; G-P8-08): the report c2s 0x82 it sends about
//! once a minute, and `AntiCheatMessageToServer`.
//!
//! **A signal, never proof.** Both are made by the player's machine, so a changed client can send what it
//! likes, a clean report as well. A report is counted and logged for a GM beside the server's own findings. It
//! punishes nobody ([`crate::violation::ViolationKind::ClientReport`]: the rules refuse any step for it), and
//! a clean one clears nothing.
//!
//! **Never the content:** it can name the programs of a player. The log gets the length and the start of a
//! hash, which tells the same report from another one.
//!
//! The other fields of 0x82 are decoded and compared with nothing: what they mean is not known.

use crate::violation::{Severity, Violation, ViolationContext, ViolationKind};
use ro_protocol::facts;
use ro_util::CharacterId;
use ro_util::source_places::LogGate;
use sha2::{Digest, Sha256};
use std::time::{Duration, Instant};

/// The most bytes of `AntiCheatMessageToServer` that are looked at. Guessed.
pub const MAX_MESSAGE_BYTES: usize = 1024;

/// So long without a report of an honest client is noted; it sends one about every 60 s. Guessed.
pub const REPORT_DEADLINE: Duration = Duration::from_secs(5 * 60);

/// The shortest time between two lines about the reports of one player.
const LOG_INTERVAL: Duration = Duration::from_secs(60);

/// One report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientReport {
    /// 0x82: nothing was found.
    Clean,
    /// 0x82 with another text.
    Verdict(Fingerprint),
    /// `AntiCheatMessageToServer`; `None`: longer than [`MAX_MESSAGE_BYTES`], not looked at.
    Message(Option<Fingerprint>),
}

/// What is kept of a report's content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fingerprint {
    /// Its length in bytes.
    pub len: usize,
    /// The first eight bytes of its SHA-256.
    pub hash: u64,
}

impl Fingerprint {
    fn of(bytes: &[u8]) -> Self {
        let digest = Sha256::digest(bytes);
        let hash = digest
            .iter()
            .take(size_of::<u64>())
            .fold(0_u64, |hash, byte| (hash << 8) | u64::from(*byte));
        Self {
            len: bytes.len(),
            hash,
        }
    }
}

impl ClientReport {
    /// The report 0x82 with this `clean_status_text`.
    pub fn verdict(text: &[u8]) -> Self {
        if text == facts::TCP_CLIENT_REPORT_NOTHING_FOUND.as_bytes() {
            Self::Clean
        } else {
            Self::Verdict(Fingerprint::of(text))
        }
    }

    /// `AntiCheatMessageToServer` with these parameter bytes.
    pub fn message(bytes: &[u8]) -> Self {
        Self::Message((bytes.len() <= MAX_MESSAGE_BYTES).then(|| Fingerprint::of(bytes)))
    }

    fn detail(self) -> Option<&'static str> {
        match self {
            Self::Clean => None,
            Self::Verdict(_) => Some("the client reports that it found something"),
            Self::Message(Some(_)) => Some("the client sends a message about cheating"),
            Self::Message(None) => Some("the client sends a longer message than is looked at"),
        }
    }

    fn fingerprint(self) -> Option<Fingerprint> {
        match self {
            Self::Clean => None,
            Self::Verdict(seen) => Some(seen),
            Self::Message(seen) => seen,
        }
    }

    /// The violation it is counted as; none for a clean report.
    pub fn violation(self, character: CharacterId) -> Option<Violation> {
        self.detail().map(|detail| violation(character, detail))
    }
}

fn violation(character: CharacterId, detail: &'static str) -> Violation {
    Violation {
        kind: ViolationKind::ClientReport,
        severity: Severity::Low,
        context: ViolationContext {
            character: Some(character),
            opcode: None,
            detail,
        },
    }
}

/// The reports of one player since its entry.
#[derive(Debug)]
pub struct ReportWatch {
    last_at: Instant,
    told_missing: bool,
    told_machine: bool,
    line: LogGate,
}

impl ReportWatch {
    /// A player that entered at `at`: the first report has the same time as every later one.
    pub fn new(at: Instant) -> Self {
        Self {
            last_at: at,
            told_missing: false,
            told_machine: false,
            line: LogGate::default(),
        }
    }

    /// Whether this is the first word on the machine; only that one is looked at.
    pub fn first_machine(&mut self) -> bool {
        !std::mem::replace(&mut self.told_machine, true)
    }

    /// Takes a report and writes its line when one is due. Returns the violation to count.
    pub fn take(
        &mut self,
        report: ClientReport,
        character: CharacterId,
        now: Instant,
    ) -> Option<Violation> {
        if !matches!(report, ClientReport::Message(_)) {
            self.last_at = now;
            self.told_missing = false;
        }
        let violation = report.violation(character)?;
        if let Some(repeats) = self.line.due(now, LOG_INTERVAL) {
            let seen = report.fingerprint();
            tracing::info!(
                character_id = character.0,
                what = violation.context.detail,
                len = seen.map(|seen| seen.len),
                hash = seen.map(|seen| format!("{:016x}", seen.hash)),
                repeats,
                "report of a client about itself"
            );
        }
        Some(violation)
    }

    /// The violation to count when the reports of 0x82 stay away, once until the next one comes. It is a
    /// signal too, not a reason to end a session.
    pub fn missing(&mut self, character: CharacterId, now: Instant) -> Option<Violation> {
        if self.told_missing || now.saturating_duration_since(self.last_at) < REPORT_DEADLINE {
            return None;
        }
        self.told_missing = true;
        tracing::info!(
            character_id = character.0,
            "no report of the client about itself for some minutes"
        );
        Some(violation(character, "the client sends no report any more"))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use super::*;

    const WHO: CharacterId = CharacterId(7);

    #[test]
    fn a_clean_report_is_no_violation() {
        assert_eq!(ClientReport::verdict(b"CLEAN"), ClientReport::Clean);
        assert_eq!(ClientReport::Clean.violation(WHO), None);
        for other in [&b"clean"[..], b"CLEAN ", b"", b"Something->"] {
            let violation = ClientReport::verdict(other).violation(WHO).unwrap();
            assert_eq!(violation.kind, ViolationKind::ClientReport);
            assert_eq!(violation.severity, Severity::Low);
        }
    }

    #[test]
    fn a_report_is_kept_as_its_length_and_the_start_of_its_hash() {
        // SHA-256("abc") starts with ba7816bf 8f01cfea.
        let seen = Fingerprint {
            len: 3,
            hash: 0xba78_16bf_8f01_cfea,
        };
        assert_eq!(
            ClientReport::message(b"abc"),
            ClientReport::Message(Some(seen))
        );
        assert_eq!(ClientReport::verdict(b"abc"), ClientReport::Verdict(seen));
        let longest = [1; MAX_MESSAGE_BYTES];
        assert!(matches!(
            ClientReport::message(&longest),
            ClientReport::Message(Some(_))
        ));
        let longer = [1; MAX_MESSAGE_BYTES + 1];
        assert_eq!(ClientReport::message(&longer), ClientReport::Message(None));
        assert!(ClientReport::Message(None).violation(WHO).is_some());
    }

    #[test]
    fn a_missing_report_is_noticed() {
        let start = Instant::now();
        let at = |s: u64| start + Duration::from_secs(s);
        let mut watch = ReportWatch::new(start);
        assert_eq!(watch.missing(WHO, at(299)), None);
        assert!(watch.missing(WHO, at(300)).is_some());
        assert_eq!(watch.missing(WHO, at(900)), None, "told once");
        assert_eq!(watch.take(ClientReport::Clean, WHO, at(900)), None);
        // The other message is no substitute for the report.
        assert!(
            watch
                .take(ClientReport::message(b"x"), WHO, at(1100))
                .is_some()
        );
        assert_eq!(watch.missing(WHO, at(1199)), None);
        assert!(watch.missing(WHO, at(1200)).is_some());
    }
}

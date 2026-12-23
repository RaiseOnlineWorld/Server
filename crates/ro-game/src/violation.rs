//! Typed violation records (R-SEC-3, spec 13): suspected cheating or invalid client input is
//! recorded with a kind, a severity and a context, never silently corrected.
//!
//! Recording logs at `warn` (R-RUST-8) and counts `ro_violations_total{kind}` through
//! [`ViolationCounters`], whose handles are registered once by their owner (an instance, an
//! endpoint), so recording inside a tick neither builds a metric key nor allocates (R-RUST-7).
//! An instance records through its [`ViolationRecorder`], which bounds the log lines of one client.
//! The instance id comes from the instance task's tracing span. The threshold policy (log /
//! correct / kick / ban) is configured later; this module only records.

mod recorder;

use crate::movement::SpeedMeasure;
use metrics::Counter;
use ro_util::CharacterId;

pub use recorder::{LOG_INTERVAL, ViolationRecorder};

/// Metric name (R-RUST-8: `ro_` prefix).
const VIOLATIONS_TOTAL: &str = "ro_violations_total";

/// What kind of violation happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ViolationKind {
    /// A move covered more distance than the unit's speed allows (spec 13).
    SpeedExceeded,
    /// A move to a position the navigation refuses (spec 13, K18).
    InvalidPosition,
    /// A packet that could not be decoded.
    MalformedPacket,
    /// A client opcode without a known layout (K91 (3)).
    UnknownOpcode,
    /// A connection exceeded its packet or byte rate (spec 10).
    FloodRate,
    /// A well-formed message that is not allowed in the current state.
    UnexpectedMessage,
    /// A GM command from an account that is no full GM (Phase 2 Task 29, K94 P4).
    UnauthorizedGm,
    /// A second player would hold an item (Phase 4 Task 9, [`crate::item::registry`]): a fault of the
    /// server, never a client's message.
    DuplicateItem,
}

impl ViolationKind {
    /// The metric label and log value of the kind.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SpeedExceeded => "speed_exceeded",
            Self::InvalidPosition => "invalid_position",
            Self::MalformedPacket => "malformed_packet",
            Self::UnknownOpcode => "unknown_opcode",
            Self::FloodRate => "flood_rate",
            Self::UnexpectedMessage => "unexpected_message",
            Self::UnauthorizedGm => "unauthorized_gm",
            Self::DuplicateItem => "duplicate_item",
        }
    }
}

/// How serious a violation is; the configured policy maps it to an action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Severity {
    /// Plausibly a client glitch or network effect.
    Low,
    /// Unlikely without a modified client.
    Medium,
    /// Only possible with a modified client.
    High,
}

impl Severity {
    /// The log value of the severity.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }
}

/// Where a violation happened. Static text only, so recording inside a tick never formats a
/// string (R-RUST-7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ViolationContext {
    /// The character whose client caused it, when known.
    pub character: Option<CharacterId>,
    /// The TCP opcode of the offending message, when there is one.
    pub opcode: Option<u8>,
    /// A short fixed description of the check that failed.
    pub detail: &'static str,
}

/// One violation record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Violation {
    /// What happened.
    pub kind: ViolationKind,
    /// How serious it is.
    pub severity: Severity,
    /// Where it happened.
    pub context: ViolationContext,
}

impl Violation {
    /// The one record of a request that names a slot outside its container (R-PROTO-7, R-SEC-3);
    /// `detail` names the request.
    pub const fn slot_outside(character: CharacterId, detail: &'static str) -> Self {
        Self {
            kind: ViolationKind::MalformedPacket,
            severity: Severity::Medium,
            context: ViolationContext {
                character: Some(character),
                opcode: None,
                detail,
            },
        }
    }

    /// Logs the violation at `warn` and counts it in `ro_violations_total{kind}`.
    pub fn record(&self, counters: &ViolationCounters) {
        tracing::warn!(
            kind = self.kind.as_str(),
            severity = self.severity.as_str(),
            character_id = self.context.character.map(|c| c.0),
            opcode = self.context.opcode,
            detail = self.context.detail,
            "violation"
        );
        counters.get(self.kind).increment(1);
    }

    /// Logs a refused move in one `warn` line, with the speed check's measurement when there is
    /// one, and counts it in `ro_violations_total{kind}`.
    pub fn record_move(&self, counters: &ViolationCounters, measure: Option<&SpeedMeasure>) {
        tracing::warn!(
            kind = self.kind.as_str(),
            severity = self.severity.as_str(),
            character_id = self.context.character.map(|c| c.0),
            opcode = self.context.opcode,
            detail = self.context.detail,
            distance_cm = measure.map(|m| m.distance_cm),
            interval_ms = measure.map(SpeedMeasure::interval_ms),
            limit_cm = measure.map(|m| m.limit_cm),
            speed_cm_per_s = measure.map(|m| m.speed_cm_per_s),
            "move refused"
        );
        counters.get(self.kind).increment(1);
    }

    /// Counts the violation without logging it. For repeats inside a log interval of a
    /// rate-limited log line (a flooding connection would otherwise flood the log too); the
    /// first occurrence of an interval goes through [`Violation::record`].
    pub fn count(&self, counters: &ViolationCounters) {
        counters.get(self.kind).increment(1);
    }
}

/// The `ro_violations_total{kind}` counter handles, one per kind, registered once.
///
/// Registration binds to the recorder active at that moment: production installs the global
/// recorder at boot, before any owner exists.
#[derive(Debug, Clone)]
pub struct ViolationCounters {
    speed_exceeded: Counter,
    invalid_position: Counter,
    malformed_packet: Counter,
    unknown_opcode: Counter,
    flood_rate: Counter,
    unexpected_message: Counter,
    unauthorized_gm: Counter,
    duplicate_item: Counter,
}

impl ViolationCounters {
    /// Registers the eight handles. Call once per owner, outside the tick.
    pub fn register() -> Self {
        let counter =
            |kind: ViolationKind| metrics::counter!(VIOLATIONS_TOTAL, "kind" => kind.as_str());
        Self {
            speed_exceeded: counter(ViolationKind::SpeedExceeded),
            invalid_position: counter(ViolationKind::InvalidPosition),
            malformed_packet: counter(ViolationKind::MalformedPacket),
            unknown_opcode: counter(ViolationKind::UnknownOpcode),
            flood_rate: counter(ViolationKind::FloodRate),
            unexpected_message: counter(ViolationKind::UnexpectedMessage),
            unauthorized_gm: counter(ViolationKind::UnauthorizedGm),
            duplicate_item: counter(ViolationKind::DuplicateItem),
        }
    }

    fn get(&self, kind: ViolationKind) -> &Counter {
        match kind {
            ViolationKind::SpeedExceeded => &self.speed_exceeded,
            ViolationKind::InvalidPosition => &self.invalid_position,
            ViolationKind::MalformedPacket => &self.malformed_packet,
            ViolationKind::UnknownOpcode => &self.unknown_opcode,
            ViolationKind::FloodRate => &self.flood_rate,
            ViolationKind::UnexpectedMessage => &self.unexpected_message,
            ViolationKind::UnauthorizedGm => &self.unauthorized_gm,
            ViolationKind::DuplicateItem => &self.duplicate_item,
        }
    }
}

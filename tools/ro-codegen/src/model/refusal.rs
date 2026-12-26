//! The two decisions that settle a message record without the official behaviour (Phase 8 Task 2,
//! K112, K219 (7)): a request the server refuses on purpose ([`RefusalMark`], the key `refusal`)
//! and a message the server never sends on purpose ([`NeverSentMark`], the key `never_sent`).
//!
//! Both are inline tables directly in the record and name the user decision and the reason. They are
//! apart from the keys `decision` and `decision_reason` of [`Meta`](super::Meta), which lift the
//! Phase 1 requirements of a record and say nothing about what the server does with it.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The value of [`RefusalMark::answer`] for a refusal the client is told nothing about.
pub const NO_ANSWER: &str = "none";

/// A request of the client that the server refuses on purpose. TOML:
/// `refusal = { level = "low", answer = "none", decision = "K218", reason = ".." }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RefusalMark {
    /// What the request says about its client.
    pub level: RefusalLevel,
    /// `"none"`: the dispatch point drops the request and nothing is sent. Otherwise the record id
    /// (`"rpc:<class>.<name>"`, `"tcp:<opcode>:<name>"`) of the message that tells the client: the
    /// dispatch point counts the request and hands it to its ordinary handler, which sends it.
    pub answer: String,
    /// The user decision, for example `"K218"`.
    pub decision: String,
    /// Why the server refuses, in a sentence.
    pub reason: String,
}

impl RefusalMark {
    /// The record id of the answer; `None` for a refusal without one.
    pub fn answered_by(&self) -> Option<&str> {
        (self.answer != NO_ANSWER).then_some(self.answer.as_str())
    }
}

/// What a refused request says about its client. TOML: `"expected"`, `"low"`, `"medium"`, `"high"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum RefusalLevel {
    /// The unmodified client sends it by itself: counted, never a violation.
    Expected,
    /// A violation that may be a glitch of the client.
    Low,
    /// A violation that is unlikely without a modified client.
    Medium,
    /// A violation that only a modified client can cause.
    High,
}

impl RefusalLevel {
    /// The string used in TOML.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Expected => "expected",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }
}

/// A message the server never sends on purpose. TOML:
/// `never_sent = { decision = "K207", reason = ".." }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NeverSentMark {
    /// The user decision, for example `"K207"`.
    pub decision: String,
    /// Why the server never sends it, in a sentence.
    pub reason: String,
}

//! Provenance of a record and the small vocabularies shared by all record types.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Where a record comes from and how far it can be trusted. Written directly in the record as the
/// two keys `source` and `status`; both are mandatory in both layers.
///
/// After a build layer was merged, `source` and `status` still describe the base record, because the
/// layer vouches only for what it contains: a verified handle says nothing about a guessed type.
/// They are those of the layer only when the layer restates every value of the record itself. What
/// the layer contributed, and under which provenance, is in `merged`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Meta {
    /// The document, capture or dump the record was taken from. Must not be empty.
    pub source: String,
    /// How well the record is established.
    pub status: Status,
    /// The user decision (`"K85"`) that lifts a Phase 1 requirement of this record: the open points
    /// of the record (not verified, no meaning, open types) are accepted as they are and no longer
    /// reported. Needs `decision_reason`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision: Option<String>,
    /// What the decision settles for this record, in a sentence. Mandatory with `decision`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision_reason: Option<String>,
    /// Both provenances of a record that the build layer overrides. Not part of the files.
    #[serde(skip)]
    pub merged: Option<Box<Merged>>,
}

/// The two contributions to a merged record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Merged {
    /// Provenance of the base record.
    pub base: Origin,
    /// Provenance of the record in the build layer. It covers exactly `changes`.
    pub layer: Origin,
    /// The values that come from the layer, in file order: `checksum`, or `fields/RemoteRole/handle`
    /// for a value of an entry. Empty when the layer record only repeats the key.
    pub changes: Vec<String>,
}

/// A source and the status it gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Origin {
    /// The source text.
    pub source: String,
    /// The status.
    pub status: Status,
}

/// How well a record or field is established. TOML: `"verified"`, `"observed"`, `"guessed"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// Proven against a capture, the binary or a dump of this client build.
    Verified,
    /// Seen in captures, but not proven.
    Observed,
    /// An assumption. It needs user approval at phase acceptance (R-PROTO-10).
    Guessed,
}

impl Status {
    /// The status with the given TOML string.
    pub(crate) fn parse(s: &str) -> Option<Self> {
        let all = [Self::Verified, Self::Observed, Self::Guessed];
        all.into_iter().find(|status| status.as_str() == s)
    }

    /// The string used in TOML.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Verified => "verified",
            Self::Observed => "observed",
            Self::Guessed => "guessed",
        }
    }
}

/// How far the server implements a message record (user decision K112, the implementation matrix).
/// TOML key `impl`: `"none"`, `"stub"` or `"implemented"`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum ImplState {
    /// The server has no code for the message.
    None,
    /// The server receives or sends the message but does not do what the official server does
    /// with it yet: it decodes and logs it, ignores it on purpose or sends a placeholder.
    Stub,
    /// The server does what its owning phase requires.
    Implemented,
}

impl ImplState {
    /// The string used in TOML.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Stub => "stub",
            Self::Implemented => "implemented",
        }
    }
}

/// The phases of the implementation matrix (spec §17): a message record's `phase` is one of them.
/// Phase 9 owned the server records K363 carried there to be researched and built (K366 (5)). Phase 10 is the
/// Linux port and owns no record; phase 11 takes every row of phase 9 that was not implemented and tested at
/// its close, done as each RE answer and each official recording arrives (K408).
pub const MATRIX_PHASES: std::ops::RangeInclusive<u8> = 1..=11;

/// Direction of a message. TOML: `"s2c"` or `"c2s"`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum Dir {
    /// Server to client. Multicast RPCs are sent by the server and belong here too.
    S2C,
    /// Client to server.
    C2S,
}

impl Dir {
    /// The string used in TOML.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::S2C => "s2c",
            Self::C2S => "c2s",
        }
    }
}

/// An integer type. TOML: its Rust name, for example `"u8"`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "lowercase")]
#[expect(missing_docs, reason = "the variants are the Rust integer types")]
pub enum IntTy {
    U8,
    I8,
    U16,
    I16,
    U32,
    I32,
    U64,
    I64,
}

impl IntTy {
    /// Every integer type, for parsers.
    pub const ALL: [Self; 8] = [
        Self::U8,
        Self::I8,
        Self::U16,
        Self::I16,
        Self::U32,
        Self::I32,
        Self::U64,
        Self::I64,
    ];

    /// The Rust name of the type, which is also the string used in TOML.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::U8 => "u8",
            Self::I8 => "i8",
            Self::U16 => "u16",
            Self::I16 => "i16",
            Self::U32 => "u32",
            Self::I32 => "i32",
            Self::U64 => "u64",
            Self::I64 => "i64",
        }
    }

    /// Width in bits.
    pub fn bits(self) -> u8 {
        match self {
            Self::U8 | Self::I8 => 8,
            Self::U16 | Self::I16 => 16,
            Self::U32 | Self::I32 => 32,
            Self::U64 | Self::I64 => 64,
        }
    }

    /// Whether `value` is in the range of the type.
    pub fn contains(self, value: i64) -> bool {
        match self {
            Self::U8 => u8::try_from(value).is_ok(),
            Self::I8 => i8::try_from(value).is_ok(),
            Self::U16 => u16::try_from(value).is_ok(),
            Self::I16 => i16::try_from(value).is_ok(),
            Self::U32 => u32::try_from(value).is_ok(),
            Self::I32 => i32::try_from(value).is_ok(),
            Self::U64 => u64::try_from(value).is_ok(),
            Self::I64 => true,
        }
    }

    /// The integer type with the given Rust name.
    pub(crate) fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.as_str() == s)
    }
}

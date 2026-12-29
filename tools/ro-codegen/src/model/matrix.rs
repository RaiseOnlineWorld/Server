//! Settings of the protocol implementation matrix (user decision K112).
//!
//! The matrix lists every message record of the catalog (TCP messages, RPCs, NMT messages, HTTP
//! endpoints and Socket.IO events) with the phase that owns it and how far the server implements
//! it. The settings live in the file [`MATRIX_FILE`] at the root of the catalog; a catalog without
//! that file has no matrix, and its records need neither `phase` nor `impl`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Name of the settings file, directly in the catalog root.
pub const MATRIX_FILE: &str = "implementation-matrix.toml";

/// Name of the file with the marks of [`VerifiedOn`], directly in the catalog root. It is written by
/// `tools/capture-inventory/mark_verified.py`.
pub const VERIFIED_FILE: &str = "verified-on.toml";

/// Content of [`MATRIX_FILE`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MatrixSettings {
    /// The last closed phase (0..=11; 0: none is closed). Every record whose `phase` is at most this
    /// value must be `implemented` and tested: the gate test of `ro-codegen` fails otherwise. A
    /// phase is closed at its acceptance (K112: every phase gate checks its rows).
    pub closed_phase: u8,
    /// Messages a recording holds and the catalog cannot name yet.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unnamed: Vec<UnnamedMessage>,
    /// The client version the rows are checked against (K254). A new patch changes it here and
    /// nowhere else: every row without a mark of this version is then to be checked again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<CurrentClient>,
    /// The marks of [`VERIFIED_FILE`].
    #[serde(skip)]
    pub verified: Vec<VerifiedMark>,
}

/// The client that is official now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CurrentClient {
    /// The version its publisher gives it, for example `17.0.0`.
    pub version: String,
    /// The day of the build, as its layer below `builds/` is named, for example `2026-12-17`.
    pub build: String,
    /// The build before it: a record verified there and not changed since stays verified (K256).
    pub previous_build: String,
    /// The version of that build, once the marks hold it; absent for the first version with marks,
    /// where the catalog status speaks for the previous build.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_version: Option<String>,
}

/// Content of [`VERIFIED_FILE`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VerifiedOn {
    /// One entry per record, version and kind of proof.
    #[serde(default)]
    pub verified: Vec<VerifiedMark>,
}

/// Proof that a record holds on one client version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VerifiedMark {
    /// The record id of the matrix.
    pub id: String,
    /// The client version it was checked on.
    pub version: String,
    /// What proves it.
    pub how: VerifiedHow,
    /// Where the proof is.
    pub evidence: String,
}

/// What proves a record on a client version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerifiedHow {
    /// Every message of it in an official recording of that version reads to its end.
    Recording,
    /// Verified on the previous version, and the files of this client declare it as before.
    Unchanged,
    /// The files of that client declare it as the catalog does, but it was not verified before: its
    /// layout is checked, its working needs a trial.
    ClientFiles,
    /// A test with data or with the client of that version.
    Test,
    /// The client's files of that version no longer have it.
    Removed,
}

impl VerifiedHow {
    /// Whether it verifies a record (K256): a trial on the version, or nothing changed since the
    /// record was verified.
    pub fn verifies(self) -> bool {
        matches!(self, Self::Recording | Self::Test | Self::Unchanged)
    }

    /// The word of the matrix.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Recording => "recording",
            Self::Unchanged => "unchanged",
            Self::ClientFiles => "client files",
            Self::Test => "test",
            Self::Removed => "removed",
        }
    }
}

/// A message that a recording holds and that has no name in any source. It is no catalog record: it
/// has no name, no field and no code (R-PROTO-1), and the matrix shows it until the name is found.
/// Then the entry goes and the record of the message takes its place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UnnamedMessage {
    /// Carrier, place, direction and, for an engine call, client build and field index, as
    /// `tools/capture-inventory/compare_catalog.py` prints it.
    pub id: String,
    /// Who sends it: `c2s` or `s2c`.
    pub direction: String,
    /// The phase that has to resolve it (1..=11).
    pub phase: u8,
    /// Recording, count, sizes, time and what it came with.
    pub evidence: String,
    /// What the reverse engineering has to answer.
    pub question: String,
}

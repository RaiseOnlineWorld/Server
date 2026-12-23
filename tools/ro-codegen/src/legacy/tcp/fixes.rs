//! The committed decision table `legacy/tcp-fixes.toml`.

use serde::Deserialize;

use super::super::LegacyError;
use crate::model::{ConstPolicy, Status, TcpField};

const FIXES: &str = include_str!("../../../legacy/tcp-fixes.toml");
pub(super) const FIXES_NAME: &str = "legacy/tcp-fixes.toml";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TcpFixes {
    pub phase1: Phase1Rule,
    pub opcode: Vec<OpcodeFix>,
    pub layout: Vec<LayoutFix>,
    #[serde(default)]
    pub field: Vec<FieldFix>,
    #[serde(default)]
    pub encoding: Vec<EncodingFix>,
    #[serde(default)]
    pub rewrite: Vec<Rewrite>,
    #[serde(default)]
    pub rename: Vec<Rename>,
}

/// A catalog name for every field with this matrix name, in every layout; a `[[field]]` name wins.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Rename {
    pub matrix: String,
    pub name: String,
}

/// The rule that decides which messages Phase 1 needs: every message seen in `capture` up to and
/// including the first `boundary` message that carries the own actor id.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Phase1Rule {
    /// Prefix of the `pcap` value of the frames that belong to the login capture.
    pub capture: String,
    /// The client message whose field holds the own actor id.
    pub own_actor: FieldRef,
    /// The server message that completes the own spawn when its field equals the own actor id.
    pub boundary: FieldRef,
    /// What the set must contain; otherwise the rule or the boundary is wrong.
    pub required: Vec<Required>,
}

/// A field of a message, by opcode and message name.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FieldRef {
    /// The opcode.
    pub opcode: u8,
    /// The message name.
    pub message: String,
    /// The field name; it must be at a fixed offset.
    pub field: String,
}

/// An opcode, or one message of it, that the Phase 1 set must contain.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Required {
    /// The opcode; without `message` any of its messages will do.
    pub opcode: u8,
    /// A message name.
    #[serde(default)]
    pub message: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct OpcodeFix {
    pub id: u8,
    pub name: String,
    pub group: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LayoutFix {
    pub key: String,
    pub status: Status,
    pub basis: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub when: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    /// The layout is not imported; the text says why.
    #[serde(default)]
    pub drop: Option<String>,
    /// The byte the matrix calls the sub-opcode is a field of a message without sub-opcode.
    #[serde(default)]
    pub sub_as_field: Option<SubAsField>,
    /// The fields after `after` are the members of a struct whose byte length `after` holds.
    #[serde(default)]
    pub wrap: Option<Wrap>,
    /// Fields the matrix misses at the end of the layout.
    #[serde(default)]
    pub append: Vec<TcpField>,
    /// The layout is replaced by these messages.
    #[serde(default)]
    pub replace: Vec<Replacement>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SubAsField {
    pub name: String,
    pub meaning: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Wrap {
    pub after: String,
    pub name: String,
    pub struct_name: String,
    pub meaning: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Replacement {
    pub sub_id: u16,
    pub name: String,
    pub status: Status,
    pub basis: String,
    pub fields: Vec<TcpField>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct FieldFix {
    pub layout: String,
    pub path: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub meaning: Option<String>,
    #[serde(default)]
    pub range: Option<String>,
    #[serde(default)]
    pub status: Option<Status>,
    #[serde(default)]
    pub note: Option<String>,
    /// The semantic names an enum, but the field does not carry its values.
    #[serde(default)]
    pub no_enum: bool,
    /// The field carries a credential: the catalog marks it `secret` (G-Q-30, R-SEC-1).
    #[serde(default)]
    pub secret: bool,
    /// The field carries personal data: the catalog marks it `sensitive`.
    #[serde(default)]
    pub sensitive: bool,
    /// Replaces the decoder policy of the field's constant.
    #[serde(default)]
    pub const_policy: Option<ConstPolicy>,
    /// `status` and `note` apply to every member below the field too.
    #[serde(default)]
    pub recursive: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct EncodingFix {
    pub layout: String,
    pub path: String,
    /// `utf8`, `ansi` or `bytes` (raw bytes, never converted to text).
    pub encoding: String,
    pub evidence: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Rewrite {
    pub layout: String,
    pub path: String,
    /// `semantic` or `valueSource`.
    pub key: String,
    pub text: String,
}

pub(super) fn load() -> Result<TcpFixes, LegacyError> {
    toml::from_str(FIXES).map_err(|e| LegacyError::Fixes {
        table: FIXES_NAME,
        message: e.to_string(),
    })
}

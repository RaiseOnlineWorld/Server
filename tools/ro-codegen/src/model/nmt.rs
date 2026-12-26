//! Control channel (NMT) messages.

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{ImplState, Meta, NeverSentMark, RefusalMark, Status};

/// A control channel message. Key: `name`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NmtMessage {
    /// Message index, the first byte of the bunch.
    pub id: u8,
    /// Name without the `NMT_` prefix.
    pub name: String,
    /// Who sends it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<NmtDir>,
    /// Phase that needs the message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<u8>,
    /// How far the server implements it (K112). Mandatory when the catalog has an implementation
    /// matrix (`implementation-matrix.toml`).
    #[serde(rename = "impl", default, skip_serializing_if = "Option::is_none")]
    pub impl_state: Option<ImplState>,
    /// The client may send it and the server refuses it on purpose (K219 (7)); the record is
    /// `implemented` then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refusal: Option<RefusalMark>,
    /// The server could send it and never does, on purpose; the record is `implemented` then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub never_sent: Option<NeverSentMark>,
    /// Provenance.
    #[serde(flatten)]
    pub meta: Meta,
    /// The parameters in wire order, without the index byte.
    #[serde(default)]
    pub params: Vec<NmtParam>,
}

/// Direction of a control channel message. TOML: `"s2c"`, `"c2s"` or `"both"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum NmtDir {
    /// Server to client.
    S2C,
    /// Client to server.
    C2S,
    /// Either side may send it.
    Both,
}

/// A parameter of a control channel message. Key within the message: `name`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NmtParam {
    /// Name of the parameter.
    pub name: String,
    /// The client's name, when `name` differs from it, for example because it is a placeholder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_name: Option<String>,
    /// The type.
    #[serde(rename = "type")]
    pub ty: NmtTy,
    /// What the parameter means (R-PROTO-1). May stay empty until it is needed.
    #[serde(default)]
    pub meaning: String,
    /// The value is a secret (a password, token, session key, ticket, a hash of one or a server-side
    /// key): the generated `Debug` prints it redacted, and it must never be logged (R-SEC-1).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub secret: bool,
    /// The value is personal data (an identifier of the player's machine or connection, such as a
    /// MAC address digest, a hardware id or an IP address): the generated `Debug` prints it
    /// redacted, and it must never be logged (R-SEC-1).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sensitive: bool,
    /// Unit of the value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    /// Valid range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<String>,
    /// The data the parameter is filled from or written to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value_source: Option<String>,
    /// Status of this parameter alone; absent means the status of the message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<Status>,
    /// Free remark.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Type of an NMT parameter, written as a string. Numbers are little-endian.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum NmtTy {
    /// `u8`
    U8,
    /// `u16`
    U16,
    /// `u32`
    U32,
    /// `i32`
    I32,
    /// `fstring`: Unreal `FString`.
    FString,
    /// `guid`: `FGuid`, four `u32`.
    Guid,
    /// `net_guid`: `FNetworkGUID`, a packed 64-bit integer.
    NetGuid,
    /// `unique_net_id`: `FUniqueNetIdRepl`.
    UniqueNetId,
    /// `unresolved:<what the source says>`: the type is not known. Reported by validation; no code
    /// can be generated for it.
    Unresolved(String),
    /// Any other string. Kept so that validation can report it instead of failing to load.
    Unknown(String),
}

static PLAIN: [(&str, NmtTy); 8] = [
    ("u8", NmtTy::U8),
    ("u16", NmtTy::U16),
    ("u32", NmtTy::U32),
    ("i32", NmtTy::I32),
    ("fstring", NmtTy::FString),
    ("guid", NmtTy::Guid),
    ("net_guid", NmtTy::NetGuid),
    ("unique_net_id", NmtTy::UniqueNetId),
];

impl From<String> for NmtTy {
    fn from(s: String) -> Self {
        if let Some((_, ty)) = PLAIN.iter().find(|(name, _)| *name == s) {
            return ty.clone();
        }
        match s.split_once(':') {
            Some(("unresolved", what)) if !what.is_empty() => Self::Unresolved(what.into()),
            _ => Self::Unknown(s),
        }
    }
}

impl fmt::Display for NmtTy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unresolved(what) => write!(f, "unresolved:{what}"),
            Self::Unknown(s) => f.write_str(s),
            plain => PLAIN
                .iter()
                .find(|(_, ty)| ty == plain)
                .map_or(Err(fmt::Error), |(name, _)| f.write_str(name)),
        }
    }
}

impl From<NmtTy> for String {
    fn from(ty: NmtTy) -> Self {
        ty.to_string()
    }
}

super::string_schema!(
    NmtTy,
    "u8 u16 u32 i32 fstring guid net_guid unique_net_id, unresolved:<source type>."
);

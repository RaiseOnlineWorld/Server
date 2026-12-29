//! Socket.IO side services: the services with their handshake query keys and event vocabulary, and
//! the events with their JSON payloads.
//!
//! The vocabulary of a service (`client_events`, `server_events`) lists the event names that are
//! known for it. An event record may only use a name of that list; validation reports any other
//! name. An event of the vocabulary without a record is not modeled yet and has no payload type.

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Dir, ImplState, Meta, RefusalMark, Status};

/// A Socket.IO service of the server. TOML: `"clan"`, `"chat_auction"`, `"subevent"` or
/// `"game_events"`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum SioServiceName {
    /// The clan socket (`clan.riseonlineworld.com`).
    Clan,
    /// Chat and auction share one listener and are told apart by the `Host` header.
    ChatAuction,
    /// The lucky draw / sub event socket (`subevent.riseonlineworld.com`).
    Subevent,
    /// The game events socket (`game-events.riseonlineworld.com`).
    GameEvents,
}

impl SioServiceName {
    /// Every service, in the order of the generated enum.
    pub const ALL: [Self; 4] = [
        Self::Clan,
        Self::ChatAuction,
        Self::Subevent,
        Self::GameEvents,
    ];

    /// The string used in TOML.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Clan => "clan",
            Self::ChatAuction => "chat_auction",
            Self::Subevent => "subevent",
            Self::GameEvents => "game_events",
        }
    }
}

/// A Socket.IO service. Key: `name`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SioService {
    /// Which service.
    pub name: SioServiceName,
    /// What the service is for, in one sentence.
    #[serde(default)]
    pub meaning: String,
    /// Provenance.
    #[serde(flatten)]
    pub meta: Meta,
    /// The keys of the handshake query string, without the keys of the Socket.IO transport
    /// (`EIO`, `transport`, `t`, `sid`) unless the service uses them for its own purpose.
    #[serde(default)]
    pub handshake_query: Vec<SioQueryKey>,
    /// Wire names of the events the client sends, the vocabulary of the `c2s` event records.
    #[serde(default)]
    pub client_events: Vec<String>,
    /// Wire names of the events the server sends, the vocabulary of the `s2c` event records.
    #[serde(default)]
    pub server_events: Vec<String>,
}

/// A key of the handshake query string. Key within the service: `name`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SioQueryKey {
    /// The key as the client writes it.
    pub name: String,
    /// What the value means (R-PROTO-1). Empty only when `ignored`.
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
    /// The client does not always send the key.
    #[serde(default)]
    pub optional: bool,
    /// The meaning is unknown, and the server never reads the value.
    #[serde(default)]
    pub ignored: bool,
    /// Why the value may stay unread; mandatory with `ignored`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ignored_reason: Option<String>,
    /// Status of this key alone; absent means the status of the service.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<Status>,
    /// Free remark.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// A Socket.IO event with its JSON payload. Key: `service`, `direction` and `name`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SioEvent {
    /// The service the event belongs to.
    pub service: SioServiceName,
    /// `c2s`: the client emits it; `s2c`: the server emits it.
    pub direction: Dir,
    /// Name of the payload type, unique among all events: `client_registration` becomes
    /// `ClientRegistration`.
    pub name: String,
    /// The Socket.IO event name on the wire, for example `chatMessage`. Must be in the vocabulary
    /// of the service for this direction.
    pub event: String,
    /// What the event does.
    pub meaning: String,
    /// The phase that owns the record in the implementation matrix (K112, 1..=11). Mandatory when
    /// the catalog has an implementation matrix (`implementation-matrix.toml`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<u8>,
    /// How far the server implements it (K112). Mandatory when the catalog has an implementation
    /// matrix (`implementation-matrix.toml`).
    #[serde(rename = "impl", default, skip_serializing_if = "Option::is_none")]
    pub impl_state: Option<ImplState>,
    /// `c2s`: the client may send it and the server refuses it on purpose (K219 (7), K376 (3)); the record
    /// is `implemented` then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refusal: Option<RefusalMark>,
    /// Provenance.
    #[serde(flatten)]
    pub meta: Meta,
    /// The payload is accepted as any JSON object and kept as it is (a `c2s` event whose content
    /// an `s2c` event echoes). Needs an empty `params`.
    #[serde(default)]
    pub raw_object: bool,
    /// `c2s`: the parameter that carries the session key. The server binds the socket to the
    /// session of that key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub binds_session: Option<String>,
    /// `s2c`: the name of the `c2s` event whose payload the server copies into this reply. The
    /// copied keys come after the own keys and win over them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub echoes_request_of: Option<String>,
    /// The payload keys. Empty: the payload is not read (`c2s`) or an empty object (`s2c`).
    #[serde(default)]
    pub params: Vec<SioParam>,
    /// Free remark.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// A key of an event payload. Key within the event: `name`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SioParam {
    /// Rust field name, `snake_case`.
    pub name: String,
    /// The key in the JSON object, exactly as on the wire.
    pub json_name: String,
    /// The type.
    #[serde(rename = "type")]
    pub ty: SioTy,
    /// What the value means (R-PROTO-1). Empty only when `ignored`.
    #[serde(default)]
    pub meaning: String,
    /// The key may be absent: `Option`, and it is left out when writing.
    #[serde(default)]
    pub optional: bool,
    /// The key is always written but may be `null`: `Option`, written as `null`.
    #[serde(default)]
    pub nullable: bool,
    /// `s2c` string keys: the server always writes exactly this text (a discriminator such as the
    /// `event` key of the clan `message` event). The constructor sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixed: Option<String>,
    /// `c2s` keys only: the meaning is unknown and the server never reads the value, so it stays
    /// untyped in meaning (R-PROTO-1). An `s2c` key the server must write is never ignored.
    #[serde(default)]
    pub ignored: bool,
    /// Why the value may stay unread; mandatory with `ignored`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ignored_reason: Option<String>,
    /// The value is a secret (a session key): the generated `Debug` of the payload prints it
    /// redacted, and it must never be logged.
    #[serde(default)]
    pub secret: bool,
    /// The value is personal data (an identifier of the player's machine or connection, such as a
    /// MAC address digest, a hardware id or an IP address): the generated `Debug` prints it
    /// redacted, and it must never be logged (R-SEC-1).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sensitive: bool,
    /// The named values of an integer key, generated as constants of the payload type.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<SioValue>,
    /// `object` keys only: the keys of the JSON object, one level deep (an `s2c` event). The code
    /// generator writes a struct of its own for them, named after the event and the key
    /// (`handshake_login` and `character` give `HandshakeLoginCharacter`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<SioParam>,
    /// The catalog enum whose values this integer key carries (for example `EMessageType`). Every
    /// entry of `values` must then be a value of that enum: its name is the enum value's name in
    /// snake case and its number is the same, so the constants cannot drift from the enum.
    #[serde(rename = "enum", default, skip_serializing_if = "Option::is_none")]
    pub enum_name: Option<String>,
    /// Status of this key alone; absent means the status of the event.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<Status>,
    /// Free remark.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// A named value of an integer payload key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SioValue {
    /// Name of the constant, `snake_case`.
    pub name: String,
    /// The value.
    pub value: i64,
    /// What the value means.
    pub meaning: String,
}

/// Type of a payload key, written as a string.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum SioTy {
    /// `string`
    String,
    /// `bool`
    Bool,
    /// `i32`
    I32,
    /// `i64`
    I64,
    /// `string_or_number`: a JSON string or number; the client sends ids as either (R-PROTO-7).
    StringOrNumber,
    /// `integral_number`: a JSON number with an integral value in the `i32` range, written as an
    /// integer or as a float (`1.0`; the real client sends `chatMessage.MessageType` so, G-P2-13);
    /// a fractional value is refused. Written back as an integer.
    IntegralNumber,
    /// `string_list`: an array of strings.
    StringList,
    /// `json`: any JSON value, passed on as it is.
    Json,
    /// `json_list`: an array of any JSON values.
    JsonList,
    /// `object`: a JSON object whose keys are listed in `fields`; generated as a struct of its own.
    Object,
    /// `unresolved:<what the source says>`: not known. Reported by validation; no code can be
    /// generated for it.
    Unresolved(String),
    /// Any other string. Kept so that validation can report it instead of failing to load.
    Unknown(String),
}

static PLAIN: [(&str, SioTy); 10] = [
    ("string", SioTy::String),
    ("bool", SioTy::Bool),
    ("i32", SioTy::I32),
    ("i64", SioTy::I64),
    ("string_or_number", SioTy::StringOrNumber),
    ("integral_number", SioTy::IntegralNumber),
    ("string_list", SioTy::StringList),
    ("json", SioTy::Json),
    ("json_list", SioTy::JsonList),
    ("object", SioTy::Object),
];

impl From<String> for SioTy {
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

impl fmt::Display for SioTy {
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

impl From<SioTy> for String {
    fn from(ty: SioTy) -> Self {
        ty.to_string()
    }
}

impl SioTy {
    /// Whether the type is an integer.
    pub fn is_int(&self) -> bool {
        matches!(self, Self::I32 | Self::I64 | Self::IntegralNumber)
    }

    /// Whether the type can be used for code.
    pub fn is_known(&self) -> bool {
        !matches!(self, Self::Unresolved(_) | Self::Unknown(_))
    }
}

super::string_schema!(
    SioTy,
    "string bool i32 i64 string_or_number integral_number string_list json json_list object, unresolved:<source type>."
);

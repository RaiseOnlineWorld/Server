//! The login HTTP API: endpoints and the JSON objects of their bodies.

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Dir, ImplState, Meta, Status};

/// A route of the login HTTP API. Key: `name`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Endpoint {
    /// Name of the endpoint in `snake_case`, for example `pre_login`.
    pub name: String,
    /// The HTTP methods the route answers. Each (method, path) pair may occur only once.
    pub method: Vec<HttpMethod>,
    /// The path, starting with `/`, for example `/pre-login`.
    pub path: String,
    /// The `[[http_object]]` of the request body (direction `c2s`). Absent: the request has no
    /// body.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request: Option<String>,
    /// The `[[http_object]]` of the success response body (direction `s2c`).
    pub response: String,
    /// The `[[http_object]]` the endpoint answers instead of `response` when it refuses the
    /// request (direction `s2c`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The phase that owns the record in the implementation matrix (K112, 1..=11). Mandatory when
    /// the catalog has an implementation matrix (`implementation-matrix.toml`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<u8>,
    /// How far the server implements it (K112). Mandatory when the catalog has an implementation
    /// matrix (`implementation-matrix.toml`).
    #[serde(rename = "impl", default, skip_serializing_if = "Option::is_none")]
    pub impl_state: Option<ImplState>,
    /// Provenance.
    #[serde(flatten)]
    pub meta: Meta,
    /// Free remark.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// An HTTP method. TOML: `"GET"` or `"POST"`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "UPPERCASE")]
pub enum HttpMethod {
    /// `GET`
    Get,
    /// `POST`
    Post,
}

impl HttpMethod {
    /// The method as written on the wire and in TOML.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
        }
    }
}

/// A JSON object of a request or response body, or one nested in it. Key: `name`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HttpObject {
    /// Type name in `UpperCamelCase`, for example `LoginRequest`.
    pub name: String,
    /// Who sends it. A `c2s` object ignores keys it does not know (the client sends keys whose
    /// meaning is open, and they are not coded); an `s2c` object refuses them.
    pub direction: Dir,
    /// Provenance.
    #[serde(flatten)]
    pub meta: Meta,
    /// Free remark.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// The keys of the object, in the order the official server writes them.
    #[serde(default)]
    pub fields: Vec<HttpField>,
}

/// A key of a JSON object. Key within the object: `name`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HttpField {
    /// Rust name in `snake_case`.
    pub name: String,
    /// The JSON key on the wire.
    pub wire: String,
    /// The type.
    #[serde(rename = "type")]
    pub ty: HttpTy,
    /// What the key means (R-PROTO-1).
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
    /// Longest accepted string in bytes. Mandatory for the strings of a `c2s` object (R-PROTO-7);
    /// a longer string is a decode error.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_len: Option<u32>,
    /// The data the value is filled from or written to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value_source: Option<String>,
    /// Status of this key alone; absent means the status of the object.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<Status>,
    /// Free remark.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Type of a JSON key, written as a string.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum HttpTy {
    /// `string`
    String,
    /// `i32`: a JSON integer.
    I32,
    /// `i64`: a JSON integer.
    I64,
    /// `f64`: a JSON number.
    F64,
    /// `bool`
    Bool,
    /// `string_or_number`: a JSON number or a string, kept in the form it arrived in.
    StringOrNumber,
    /// `object:<Name>`: a nested `[[http_object]]`.
    Object(String),
    /// `list:<Name>`: a JSON array of a nested `[[http_object]]`.
    List(String),
    /// `unresolved:<what the source says>`: the type is not known. No code can be generated.
    Unresolved(String),
    /// Any other string. Kept so that validation can report it instead of failing to load.
    Unknown(String),
}

static PLAIN: [(&str, HttpTy); 6] = [
    ("string", HttpTy::String),
    ("i32", HttpTy::I32),
    ("i64", HttpTy::I64),
    ("f64", HttpTy::F64),
    ("bool", HttpTy::Bool),
    ("string_or_number", HttpTy::StringOrNumber),
];

impl HttpTy {
    /// The `[[http_object]]` this type refers to, if any.
    pub fn object(&self) -> Option<&str> {
        match self {
            Self::Object(name) | Self::List(name) => Some(name),
            _ => None,
        }
    }
}

impl From<String> for HttpTy {
    fn from(s: String) -> Self {
        if let Some((_, ty)) = PLAIN.iter().find(|(name, _)| *name == s) {
            return ty.clone();
        }
        match s.split_once(':') {
            Some(("object", name)) if !name.is_empty() => Self::Object(name.into()),
            Some(("list", name)) if !name.is_empty() => Self::List(name.into()),
            Some(("unresolved", what)) if !what.is_empty() => Self::Unresolved(what.into()),
            _ => Self::Unknown(s),
        }
    }
}

impl fmt::Display for HttpTy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Object(name) => write!(f, "object:{name}"),
            Self::List(name) => write!(f, "list:{name}"),
            Self::Unresolved(what) => write!(f, "unresolved:{what}"),
            Self::Unknown(s) => f.write_str(s),
            plain => PLAIN
                .iter()
                .find(|(_, ty)| ty == plain)
                .map_or(Err(fmt::Error), |(name, _)| f.write_str(name)),
        }
    }
}

impl From<HttpTy> for String {
    fn from(ty: HttpTy) -> Self {
        ty.to_string()
    }
}

super::string_schema!(
    HttpTy,
    "string i32 i64 f64 bool string_or_number, object:<Name>, list:<Name>, unresolved:<source type>."
);

//! Zone TCP opcodes, messages and fields.
//!
//! A message starts with the opcode byte. When `sub_id` is set, the sub-opcode byte follows. Both
//! are part of the key and are **not** listed in `fields`, which begin right after them. All numbers
//! are little-endian.
//!
//! # Who supplies a value
//!
//! - **Derived fields.** A field that another one names in `len = { field = ".." }` or `inflated_len`
//!   is computed by the encoder; a caller never supplies it. A decoder uses it as a bound and rejects
//!   the message when the content does not match it exactly. The same holds for a `prefix`.
//! - **Constants.** The encoder writes the `const` of a field. See [`ConstPolicy`] for the decoder.
//! - Everything else is supplied by the caller.
//!
//! # Codec rules
//!
//! The generated codec follows these rules; validation rejects layouts that would break them.
//!
//! - **Exact consumption.** A message is consumed exactly: bytes left after the last field, or an
//!   end before it, are decode errors. The same holds for the content of a struct with a byte
//!   length and for the inflated content of a `zlib_message`.
//! - **`bool8`** is 0 or 1; any other value is a decode error. A field that carries other values in
//!   real data is a `u8` in the catalog.
//! - **Enums.** A value that is not a value of the field's enum is a decode error; this includes the
//!   `_MAX` entry ([`EnumDef::max_sentinel`](super::EnumDef::max_sentinel)). A field whose values
//!   are combinations of bit flags must not name a value enum with `enum`, because every
//!   combination would be rejected: it stays a plain integer, and the flags enum is only used to
//!   name the bits.
//! - **Derived values.** Lengths, element counts and inflated lengths are computed by the encoder
//!   and are not fields of the generated struct. They are computed before the conditions that test
//!   them are evaluated. A condition inside a struct whose byte length is on the wire must not test
//!   the byte length of a struct, because the length would then depend on itself.
//! - **Constants.** A field with `const` and policy `reject` is not a field of the generated struct;
//!   with `preserve` it is (see [`ConstPolicy`]).
//! - **Encoding.** `encode(&self, out: &mut Vec<u8>) -> Result<(), EncodeError>` appends the
//!   message; on error `out` is left unchanged. It fails for content longer than its length field
//!   or prefix can express, for a fixed-size list of the wrong size, for a conditional field that is
//!   missing although its condition holds or present although it does not, and for a first field
//!   that violates `when`. It never truncates or pads.
//! - **Strings** keep their raw bytes, both `string` and `fstring`; conversion to text according to
//!   `encoding` is a separate step. So every input that decodes re-encodes to the same bytes.
//! - **Compression.** The content of a `zlib_message` is decoded as a message of the same direction,
//!   which must not contain a `zlib_message` itself. The inflated size is bounded by the integer
//!   type of the `inflated_len` field and by what the stream can expand to, before anything is
//!   allocated. The encoder compresses with zlib `compress2` level 6 (the official server's
//!   setting), so a stream made with other settings decodes but re-encodes to other bytes.
//! - **Conditions** name exactly one visible field: a name used in a condition must not be shadowed
//!   by a field of an inner list.
//! - **Arrays** have elements of at least one byte, so that a count can be checked against the
//!   remaining bytes before anything is allocated.

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Cond, Dir, ImplState, IntTy, Meta, NeverSentMark, RefusalMark, Status};

/// A TCP opcode with all its messages. Key: `id`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TcpOpcode {
    /// The opcode byte.
    pub id: u8,
    /// Name of the opcode.
    pub name: String,
    /// Functional group, for example `login`.
    pub group: String,
    /// Phase that needs every message of the opcode. Use the `phase` of the messages when only some
    /// of them are needed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<u8>,
    /// Provenance.
    #[serde(flatten)]
    pub meta: Meta,
    /// The message layouts.
    #[serde(default)]
    pub sub_opcodes: Vec<TcpMessage>,
}

/// One message layout. Key within the opcode: (`sub_id`, `direction`, `when`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TcpMessage {
    /// The sub-opcode, one byte on the wire; absent when the opcode has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub_id: Option<u16>,
    /// Who sends it.
    pub direction: Dir,
    /// Tells layouts apart that share `sub_id` and `direction`: a condition on the **first** field,
    /// which must be a single byte. The conditions of such layouts must not overlap. Absent when
    /// there is only one layout, which is the normal case.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<Cond>,
    /// Name of the message, unique within the opcode.
    pub name: String,
    /// Phase that needs the message; absent means the opcode's phase.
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
    /// The fields in wire order, without the opcode and sub-opcode bytes.
    #[serde(default)]
    pub fields: Vec<TcpField>,
}

/// One field of a TCP message. Key within its list: `name`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TcpField {
    /// Name of the field, an identifier (`[A-Za-z_][A-Za-z0-9_]*`).
    pub name: String,
    /// The client's name, when `name` differs from it, for example because it is a placeholder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_name: Option<String>,
    /// The type on the wire.
    #[serde(rename = "type")]
    pub ty: TcpTy,
    /// The enum whose values an integer field carries. It gives the values a name and has no
    /// influence on the layout: the same enum may be a `u8` here and an `i32` in another message.
    #[serde(rename = "enum", default, skip_serializing_if = "Option::is_none")]
    pub enum_name: Option<String>,
    /// Length of a `string`, `bytes`, `array`, `zlib_message` or `struct`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub len: Option<LenSpec>,
    /// The earlier integer field of the same list that holds the inflated size of a `zlib_message` in
    /// bytes. Mandatory for that type.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inflated_len: Option<String>,
    /// How the bytes of a `string` are to be read. Mandatory for that type.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encoding: Option<Encoding>,
    /// The value the field always has.
    #[serde(rename = "const", default, skip_serializing_if = "Option::is_none")]
    pub constant: Option<FieldConst>,
    /// What a decoder does with another value than `const`; absent means `reject`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub const_policy: Option<ConstPolicy>,
    /// The field is on the wire only when this holds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cond: Option<Cond>,
    /// `absent = true` in a build layer: the client of that build does not have the field. It stays in
    /// the generated struct, so one source compiles for every build, but it is never on the wire: an
    /// encoder leaves it out, a decoder gives the default value.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub absent: bool,
    /// What the field means (R-PROTO-1). May stay empty until the field is needed.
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
    /// Unit of the value, for example `ms`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    /// Valid range, for example `1..=4`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<String>,
    /// The game data the field is filled from or written to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value_source: Option<String>,
    /// Status of this field alone; absent means the status of the message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<Status>,
    /// Free remark, for example what is still open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Members of a `struct` or of one `array` element, in wire order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<TcpField>,
}

impl TcpField {
    /// The fields of the same list that this one derives: the targets of `len` and `inflated_len`.
    pub fn derives(&self) -> impl Iterator<Item = &str> {
        let len = match &self.len {
            Some(LenSpec::Field(name)) => Some(name.as_str()),
            _ => None,
        };
        len.into_iter().chain(self.inflated_len.as_deref())
    }
}

/// How long a field is: elements for an `array`, bytes for everything else. For a `struct` it is the
/// size of all its members together.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum LenSpec {
    /// `{ fixed = 16 }`: always the same. Not for a `struct`.
    Fixed(u32),
    /// `{ field = "player_count" }`: the value of an earlier integer field of the same list. That
    /// field has the same condition as this one and is the length of nothing else.
    Field(String),
    /// `{ prefix = "u16" }`: an integer directly in front of the content.
    Prefix(IntTy),
    /// `"rest"`: everything up to the end of the message. Only for the last field, not for a
    /// `struct`.
    Rest,
}

/// How the bytes of a `string` are to be read. TOML: `"utf8"`, `"ansi"`, `"unresolved"`.
///
/// A decoder always keeps the bytes as they came; turning them into text is a separate step that can
/// fail. So a wrong or open encoding never changes a message on its way through.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Encoding {
    /// UTF-8; the client converts with `FUTF8ToTCHAR`.
    Utf8,
    /// The client's conversion to `ANSICHAR`. Only ASCII is certain; what it makes of other
    /// characters is not established.
    Ansi,
    /// Not known. Reported by validation.
    Unresolved,
}

/// The fixed value of a field. TOML: a table with one key that names the form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum FieldConst {
    /// `{ int = 0x79 }`: for an integer or `bool8`.
    Int(i64),
    /// `{ hex = "a168" }`: the content of `bytes` or a `string`, two digits per byte, in wire order.
    Hex(
        #[serde(with = "hex_bytes")]
        #[schemars(with = "String")]
        Vec<u8>,
    ),
}

/// What a decoder does when a field with a `const` has another value. TOML: `"reject"` or
/// `"preserve"`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ConstPolicy {
    /// The message is malformed. The decoded message does not contain the field, and the encoder
    /// writes the constant.
    #[default]
    Reject,
    /// For bytes the receiver ignores, such as alignment holes. The decoded message contains the
    /// field with the value that came, and the encoder writes the value in the message, so a round
    /// trip gives the same bytes. A newly built message starts with the constant.
    Preserve,
}

/// Type of a TCP field on the wire, written as a string.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum TcpTy {
    /// `u8` … `i64`.
    Int(IntTy),
    /// `bool8`: one byte, zero or non-zero.
    Bool8,
    /// `f32`
    F32,
    /// `f64`
    F64,
    /// `string`: text without terminator, length from `len`, meaning of the bytes from `encoding`.
    String,
    /// `fstring`: Unreal `FString`; `i32` count with terminator, negative for UTF-16. No `len`.
    FString,
    /// `bytes`: opaque bytes, length from `len`.
    Bytes,
    /// `struct:<Name>`: the members in `fields`, one after the other. The name is the client's; the
    /// same name may have a different wire layout in another message. With `len` the size in bytes is
    /// on the wire too.
    Struct(String),
    /// `array:<Name>`: `len` elements, each laid out as in `fields`.
    Array(String),
    /// `zlib_message`: a zlib stream whose content is a complete message of the same direction.
    ZlibMessage,
    /// `unresolved:<what the source says>`: the type is not known. Reported by validation; no code
    /// can be generated for it.
    Unresolved(String),
    /// Any other string. Kept so that validation can report it instead of failing to load.
    Unknown(String),
}

impl From<String> for TcpTy {
    fn from(s: String) -> Self {
        if let Some(int) = IntTy::parse(&s) {
            return Self::Int(int);
        }
        match s.as_str() {
            "bool8" => Self::Bool8,
            "f32" => Self::F32,
            "f64" => Self::F64,
            "string" => Self::String,
            "fstring" => Self::FString,
            "bytes" => Self::Bytes,
            "zlib_message" => Self::ZlibMessage,
            _ => match s.split_once(':') {
                Some(("struct", name)) if !name.is_empty() => Self::Struct(name.into()),
                Some(("array", name)) if !name.is_empty() => Self::Array(name.into()),
                Some(("unresolved", what)) if !what.is_empty() => Self::Unresolved(what.into()),
                _ => Self::Unknown(s),
            },
        }
    }
}

impl fmt::Display for TcpTy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Int(int) => f.write_str(int.as_str()),
            Self::Bool8 => f.write_str("bool8"),
            Self::F32 => f.write_str("f32"),
            Self::F64 => f.write_str("f64"),
            Self::String => f.write_str("string"),
            Self::FString => f.write_str("fstring"),
            Self::Bytes => f.write_str("bytes"),
            Self::Struct(name) => write!(f, "struct:{name}"),
            Self::Array(name) => write!(f, "array:{name}"),
            Self::ZlibMessage => f.write_str("zlib_message"),
            Self::Unresolved(what) => write!(f, "unresolved:{what}"),
            Self::Unknown(s) => f.write_str(s),
        }
    }
}

impl From<TcpTy> for String {
    fn from(ty: TcpTy) -> Self {
        ty.to_string()
    }
}

super::string_schema!(
    TcpTy,
    "u8 i8 u16 i16 u32 i32 u64 i64 bool8 f32 f64 string fstring bytes zlib_message, struct:<Name> \
     and array:<Name> (members in `fields`), unresolved:<source type>."
);

/// Serde representation of [`FieldConst::Hex`].
mod hex_bytes {
    use std::fmt::Write;

    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(bytes: &[u8], s: S) -> Result<S::Ok, S::Error> {
        let mut text = String::with_capacity(2 * bytes.len());
        for b in bytes {
            write!(text, "{b:02x}").map_err(serde::ser::Error::custom)?;
        }
        s.serialize_str(&text)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
        let text = String::deserialize(d)?;
        let error = || D::Error::custom(format!("`{text}` is not a list of two-digit hex bytes"));
        if !text.bytes().all(|b| b.is_ascii_hexdigit()) || text.len() % 2 != 0 {
            return Err(error());
        }
        (0..text.len())
            .step_by(2)
            .map(|i| {
                text.get(i..i + 2)
                    .and_then(|b| u8::from_str_radix(b, 16).ok())
            })
            .collect::<Option<_>>()
            .ok_or_else(error)
    }
}

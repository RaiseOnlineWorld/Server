//! Records of the zone UDP packet layer below the channels: the stateless handshake, the packet
//! notify header and the bunch header (`[[packet]]`).
//!
//! A record is a sequence of bit fields read and written with `ro_bitstream`, LSB first, in the
//! order of `fields`. The generated struct has one member per field; `encode` appends the record to
//! a `BitWriter` and `decode` reads it from a `BitReader`, leaving the rest of the stream to the
//! caller.
//!
//! # Codec rules
//!
//! - **Exact round trip.** Every input that decodes re-encodes to the same bits. Values the engine
//!   never writes are decode errors instead (`NonCanonical`), so that this holds: a history word
//!   count code of 8 to 14, random padding that is not whole bytes, a non-minimal packed integer.
//!   Flag combinations the engine reads but never writes are accepted and kept as they are, for
//!   example a bunch with `open_or_close = 1` and `open = close = 0`; the codec does not derive one
//!   field from another.
//! - **Bounds of the connection.** Limits that depend on connection state, such as `ch_index` below
//!   the channel count, are checked by the connection layer, not by the codec.
//! - **Conditions.** `when` uses the condition language of the TCP layouts (see [`Cond`]) on
//!   earlier fields of the same record. A conditional `bool` is a plain `bool` that is `false` when
//!   absent, as in the engine (`bOpen = bControl ? ReadBit() : 0`); encoding fails when it is `true`
//!   although its condition does not hold. Every other conditional field is an `Option`; encoding
//!   fails when it is missing although its condition holds or present although it does not. In a
//!   condition an absent field is false; a `bool` is 0 or 1, an enum its number.
//! - **Direction.** A field with `direction` exists only in packets sent that way. A record with
//!   such a field takes the direction as an argument of `encode` and `decode`.
//! - **Encoding** writes nothing on error: a value wider than its bits, a `serialize_int` at or
//!   above `max`, a history whose length does not match its count code, padding outside
//!   `min..=max` bytes.
//! - **Enums.** A field with `enum` is a value enum: a value that is not one of the enum's values is
//!   a decode error (`InvalidEnum`).

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Cond, Dir, Meta, Status};

/// A record of the packet layer. Key: `name`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PacketRecord {
    /// Name of the generated struct, `UpperCamelCase`.
    pub name: String,
    /// What the record is and where it sits in a datagram.
    #[serde(default)]
    pub meaning: String,
    /// Phase that needs the record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<u8>,
    /// Provenance.
    #[serde(flatten)]
    pub meta: Meta,
    /// The fields in wire order.
    #[serde(default)]
    pub fields: Vec<PacketField>,
}

/// One field of a packet-layer record. Key within the record: `name`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PacketField {
    /// Name of the field, `snake_case`.
    pub name: String,
    /// The engine's name, when `name` differs from it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_name: Option<String>,
    /// The wire form.
    #[serde(rename = "type")]
    pub ty: PacketTy,
    /// `uint`: width in bits, 1 to 32.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bits: Option<u8>,
    /// `bytes`: number of bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub len: Option<u32>,
    /// `serialize_int`: the exclusive bound `ValueMax`; `notify_history`: most words;
    /// `rest_bytes`: most bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<u32>,
    /// `rest_bytes`: fewest bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<u32>,
    /// `notify_history`: the earlier `uint` field with the count code: words minus one, or all
    /// ones (the reset value) for `max` words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<String>,
    /// `notify_history`: name of the `packet` module constant that holds the reset code (all ones
    /// of the `count` field's bits); the generated code compares with the constant instead of a
    /// literal. Absent: the literal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reset: Option<String>,
    /// The value enum of an integer field.
    #[serde(rename = "enum", default, skip_serializing_if = "Option::is_none")]
    pub enum_name: Option<String>,
    /// The field is present only when this holds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<Cond>,
    /// The field is present only in packets sent in this direction.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<Dir>,
    /// What the field means (R-PROTO-1).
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
    /// The data the field is filled from or written to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value_source: Option<String>,
    /// Status of this field alone; absent means the status of the record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<Status>,
    /// Free remark.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Wire form of a packet-layer field. TOML: its name as a string.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum PacketTy {
    /// `bool`: one bit.
    Bool,
    /// `uint`: an unsigned integer of `bits` bits (`SerializeBits`).
    Uint,
    /// `u8`, `u16`, `u32`: little-endian integers of their natural width (`operator<<`).
    U8,
    /// See [`PacketTy::U8`].
    U16,
    /// See [`PacketTy::U8`].
    U32,
    /// `f64`: a little-endian double.
    F64,
    /// `bytes`: `len` bytes.
    Bytes,
    /// `int_packed`: `SerializeIntPacked`, 7 bits per byte.
    IntPacked,
    /// `serialize_int`: `SerializeInt(Value, max)` / `WriteIntWrapped`, a value below `max` in as
    /// many bits as `max` needs.
    SerializeInt,
    /// `fname`: an `FName` as `UPackageMap::StaticSerializeName` writes it.
    FName,
    /// `notify_history`: the `FNetPacketNotify` sequence history, `u32` words; their number comes
    /// from the `count` field.
    NotifyHistory,
    /// `rest_bytes`: all remaining bits of the stream as `min..=max` whole bytes. Last field only.
    RestBytes,
    /// Any other string, kept so that validation can report it.
    Unknown(String),
}

static NAMES: [(&str, PacketTy); 12] = [
    ("bool", PacketTy::Bool),
    ("uint", PacketTy::Uint),
    ("u8", PacketTy::U8),
    ("u16", PacketTy::U16),
    ("u32", PacketTy::U32),
    ("f64", PacketTy::F64),
    ("bytes", PacketTy::Bytes),
    ("int_packed", PacketTy::IntPacked),
    ("serialize_int", PacketTy::SerializeInt),
    ("fname", PacketTy::FName),
    ("notify_history", PacketTy::NotifyHistory),
    ("rest_bytes", PacketTy::RestBytes),
];

impl From<String> for PacketTy {
    fn from(s: String) -> Self {
        NAMES
            .iter()
            .find(|(name, _)| *name == s)
            .map_or(Self::Unknown(s), |(_, ty)| ty.clone())
    }
}

impl fmt::Display for PacketTy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown(s) => f.write_str(s),
            known => NAMES
                .iter()
                .find(|(_, ty)| ty == known)
                .map_or(Err(fmt::Error), |(name, _)| f.write_str(name)),
        }
    }
}

impl From<PacketTy> for String {
    fn from(ty: PacketTy) -> Self {
        ty.to_string()
    }
}

super::string_schema!(
    PacketTy,
    "bool uint u8 u16 u32 f64 bytes int_packed serialize_int fname notify_history rest_bytes."
);

/// The generated module a constant belongs to. TOML: `"packet"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ConstModule {
    /// `ro_protocol::packet`.
    Packet,
}

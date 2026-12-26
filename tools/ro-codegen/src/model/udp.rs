//! Replicated classes, their fields, RPCs and the structs both use.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Dir, ImplState, Meta, NeverSentMark, RefusalMark, RepTy, Status};

/// A replicated actor or component class. Key: `name`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UdpClass {
    /// Class name in the client, including the `_C` suffix of blueprint classes.
    pub name: String,
    /// Object path of the class.
    pub path: String,
    /// Network checksum of the class export. Varies by build: it belongs in the build layer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checksum: Option<u32>,
    /// Number of entries in the class net cache, properties and RPCs together. It bounds the RPC
    /// index on the wire. Varies by build: it belongs in the build layer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub net_field_count: Option<u16>,
    /// Phase that needs the class.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<u8>,
    /// Provenance.
    #[serde(flatten)]
    pub meta: Meta,
    /// The replicated fields: the flattened RepLayout commands.
    #[serde(default)]
    pub fields: Vec<RepField>,
}

/// One replicated field. Key within the class: `name`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RepField {
    /// Property name in the client; for a member of a flattened struct the dotted path, for example
    /// `AttachmentReplication.AttachParent`.
    pub name: String,
    /// The client's name, when `name` differs from it, for example because it is a placeholder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_name: Option<String>,
    /// RepLayout handle. Varies by build: it belongs in the build layer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handle: Option<u16>,
    /// `absent = true` in a build layer: the client of that build does not have the field. It stays in
    /// the generated struct, so one source compiles for every build, but it is never on the wire: an
    /// encoder leaves it out, a decoder gives the default value.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub absent: bool,
    /// The type.
    #[serde(rename = "type")]
    pub ty: RepTy,
    /// Width on the wire of an integer or enum, also as array element. Mandatory for enums; an
    /// integer without it has its natural width.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bits: Option<u8>,
    /// To whom and when the field is replicated; absent means always.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cond: Option<RepCond>,
    /// For a `rep_movement` field (mandatory there, refused elsewhere): the quantization levels of
    /// the actor's `ReplicatedMovement`. They are actor settings, not on the wire, but the rotation
    /// level decides the wire form and the vector levels the scale of the values.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quantization: Option<MovementQuantization>,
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
    /// Unit of the value, for example `uu`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    /// Valid range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<String>,
    /// The game data the field is filled from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value_source: Option<String>,
    /// Status of this field alone; absent means the status of the class.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<Status>,
    /// Free remark.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// The quantization levels of an `FRepMovement` (`ReplicatedState.h:11-29`, the members
/// `LocationQuantizationLevel`, `VelocityQuantizationLevel`, `RotationQuantizationLevel`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MovementQuantization {
    /// Level of `Location`.
    pub location: VectorQuantization,
    /// Level of `LinearVelocity`, `AngularVelocity` and `Acceleration`.
    pub velocity: VectorQuantization,
    /// Level of `Rotation`.
    pub rotation: RotatorQuantization,
}

/// `EVectorQuantization`. TOML: snake case, for example `"round_two_decimals"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VectorQuantization {
    /// Scale 1.
    RoundWholeNumber,
    /// Scale 10.
    RoundOneDecimal,
    /// Scale 100.
    RoundTwoDecimals,
}

/// `ERotatorQuantization`. TOML: `"byte_components"` or `"short_components"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RotatorQuantization {
    /// 8 bits per axis (`FRotator::SerializeCompressed`).
    ByteComponents,
    /// 16 bits per axis (`FRotator::SerializeCompressedShort`).
    ShortComponents,
}

/// Replication condition: the values of the engine's `ELifetimeCondition` without `COND_None`.
/// TOML: snake case, for example `"owner_only"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[expect(missing_docs, reason = "the names are the engine's")]
pub enum RepCond {
    InitialOnly,
    OwnerOnly,
    SkipOwner,
    SimulatedOnly,
    AutonomousOnly,
    SimulatedOrPhysics,
    InitialOrOwner,
    Custom,
    ReplayOrOwner,
    ReplayOnly,
    SimulatedOnlyNoReplay,
    SimulatedOrPhysicsNoReplay,
    SkipReplay,
    Dynamic,
    Never,
    NetGroup,
}

/// A remote procedure call. Key: (`class`, `name`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Rpc {
    /// The concrete class the RPC is called on.
    pub class: String,
    /// Function name; it differs from the client's only where `client_name` says so.
    pub name: String,
    /// The client's function name, when `name` differs from it, for example because two functions of
    /// the class become the same Rust identifier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_name: Option<String>,
    /// Field index in the class net cache. Varies by build: it belongs in the build layer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<u16>,
    /// Who calls it.
    pub direction: Dir,
    /// Where it runs. Must agree with `direction`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<RpcKind>,
    /// Whether it is sent in a reliable bunch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reliable: Option<bool>,
    /// Whether the Node server implements it.
    #[serde(default)]
    pub implemented_in_node: bool,
    /// Phase that needs the RPC.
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
    /// The parameters in wire order.
    #[serde(default)]
    pub params: Vec<RpcParam>,
}

/// Where an RPC runs. TOML: `"server"`, `"client"` or `"multicast"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum RpcKind {
    /// Called by the owning client, runs on the server (`c2s`).
    Server,
    /// Called by the server, runs on the owning client (`s2c`).
    Client,
    /// Called by the server, runs on every client that has the actor (`s2c`).
    Multicast,
}

impl RpcKind {
    /// The direction that belongs to the kind.
    pub fn direction(self) -> Dir {
        match self {
            Self::Server => Dir::C2S,
            Self::Client | Self::Multicast => Dir::S2C,
        }
    }
}

/// A parameter of an RPC or a member of a struct. Key within its list: `name`.
///
/// One type serves both, as in the engine, where the parameters of a function are the members of its
/// parameter struct.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RpcParam {
    /// Name in the client; may contain spaces and punctuation (`IsAccepted?`).
    pub name: String,
    /// The client's name, when `name` differs from it, for example because it is a placeholder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_name: Option<String>,
    /// The type.
    #[serde(rename = "type")]
    pub ty: RepTy,
    /// Width on the wire of an integer or enum, also as array element. Mandatory for enums; an
    /// integer without it has its natural width.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bits: Option<u8>,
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
    /// The game data the parameter is filled from or written to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value_source: Option<String>,
    /// Status of this parameter alone; absent means the status of the record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<Status>,
    /// Free remark.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// A struct without its own net serializer, used as `struct:<name>` by fields, parameters and other
/// structs. Key: `name`. It has no phase: it belongs to the phase of the records that use it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StructDef {
    /// Struct name in the client, without the `F` prefix.
    pub name: String,
    /// Provenance.
    #[serde(flatten)]
    pub meta: Meta,
    /// The members in wire order.
    #[serde(default)]
    pub fields: Vec<RpcParam>,
}

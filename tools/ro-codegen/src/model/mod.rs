//! The record types of the catalog and the collections they are loaded into.

mod cond;
mod enums;
mod facts;
mod http;
mod matrix;
mod meta;
mod nmt;
mod packet;
mod refusal;
mod rep_ty;
mod socketio;
mod tcp;
mod udp;

use std::collections::BTreeMap;

use ro_util::ClientBuild;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub(crate) use cond::is_identifier;
pub use cond::{CmpOp, Comparison, Cond, CondError};
pub use enums::{EnumDef, EnumValue};
pub use facts::{ConstValue, Constant, Fact};
pub use http::{Endpoint, HttpField, HttpMethod, HttpObject, HttpTy};
pub use matrix::{
    CurrentClient, MATRIX_FILE, MatrixSettings, UnnamedMessage, VERIFIED_FILE, VerifiedHow,
    VerifiedMark, VerifiedOn,
};
pub use meta::{Dir, ImplState, IntTy, MATRIX_PHASES, Merged, Meta, Origin, Status};
pub use nmt::{NmtDir, NmtMessage, NmtParam, NmtTy};
pub use packet::{ConstModule, PacketField, PacketRecord, PacketTy};
pub use refusal::{NO_ANSWER, NeverSentMark, RefusalLevel, RefusalMark};
pub use rep_ty::RepTy;
pub use socketio::{SioEvent, SioParam, SioQueryKey, SioService, SioServiceName, SioTy, SioValue};
pub use tcp::{ConstPolicy, Encoding, FieldConst, LenSpec, TcpField, TcpMessage, TcpOpcode, TcpTy};
pub use udp::{
    MovementQuantization, RepCond, RepField, RotatorQuantization, Rpc, RpcKind, RpcParam,
    StructDef, UdpClass, VectorQuantization,
};

use crate::validate::ValidationError;

/// Content of one base-layer catalog file. Every table is optional and may be repeated.
///
/// Files of a build layer (`builds/<build>/`) use the same tables, but a record there holds only
/// its key, `source`, `status` and the values that the build changes, or `removed = true` when the build
/// does not have the record or entry. `added = true` adds a complete record or entry that the base does
/// not have; `after` or `before` with the key of another entry places an entry of a list. Known limit: a
/// layer cannot remove a single value.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, default)]
pub struct CatalogFile {
    /// Enums of the client.
    #[serde(rename = "enum", skip_serializing_if = "Vec::is_empty")]
    pub enums: Vec<EnumDef>,
    /// Structs used by replicated fields and RPC parameters.
    #[serde(rename = "struct", skip_serializing_if = "Vec::is_empty")]
    pub structs: Vec<StructDef>,
    /// Zone TCP opcodes with their message layouts.
    #[serde(rename = "opcode", skip_serializing_if = "Vec::is_empty")]
    pub tcp: Vec<TcpOpcode>,
    /// Replicated actor and component classes.
    #[serde(rename = "class", skip_serializing_if = "Vec::is_empty")]
    pub udp_classes: Vec<UdpClass>,
    /// Remote procedure calls.
    #[serde(rename = "rpc", skip_serializing_if = "Vec::is_empty")]
    pub rpcs: Vec<Rpc>,
    /// Control channel messages.
    #[serde(rename = "nmt", skip_serializing_if = "Vec::is_empty")]
    pub nmt: Vec<NmtMessage>,
    /// Socket.IO side services.
    #[serde(rename = "socketio_service", skip_serializing_if = "Vec::is_empty")]
    pub socketio_services: Vec<SioService>,
    /// Socket.IO events with their payloads.
    #[serde(rename = "socketio_event", skip_serializing_if = "Vec::is_empty")]
    pub socketio_events: Vec<SioEvent>,
    /// Records of the UDP packet layer (handshake, packet header, bunch header).
    #[serde(rename = "packet", skip_serializing_if = "Vec::is_empty")]
    pub packets: Vec<PacketRecord>,
    /// Constants with provenance.
    #[serde(rename = "constant", skip_serializing_if = "Vec::is_empty")]
    pub constants: Vec<Constant>,
    /// Verified protocol facts.
    #[serde(rename = "fact", skip_serializing_if = "Vec::is_empty")]
    pub facts: Vec<Fact>,
    /// Routes of the login HTTP API.
    #[serde(rename = "endpoint", skip_serializing_if = "Vec::is_empty")]
    pub endpoints: Vec<Endpoint>,
    /// JSON objects of the login HTTP API bodies.
    #[serde(rename = "http_object", skip_serializing_if = "Vec::is_empty")]
    pub http_objects: Vec<HttpObject>,
}

/// The catalog of one client build: the base layer with the build layer merged into it.
///
/// The order of every collection is defined, because generated code depends on it. Records are
/// sorted by their key, so moving one to another file changes nothing: enums, structs, classes
/// constants, endpoints and HTTP objects by `name`, opcodes by `id`, messages by (`sub_id`, `direction`, `when`), RPCs by
/// (`class`, `name`), NMT messages by `id`, facts by `key`. Enum values, fields and parameters keep
/// the order of the base file; for TCP, struct, RPC and NMT fields that is the wire order.
#[derive(Debug, Clone, PartialEq)]
pub struct Catalog {
    /// The client build whose layer was merged.
    pub build: ClientBuild,
    /// Enums, by name.
    pub enums: Vec<EnumDef>,
    /// Structs used by replicated fields and RPC parameters, by name.
    pub structs: Vec<StructDef>,
    /// TCP opcodes, by id.
    pub tcp: Vec<TcpOpcode>,
    /// Replicated classes, by name.
    pub udp_classes: Vec<UdpClass>,
    /// RPCs, by class and name.
    pub rpcs: Vec<Rpc>,
    /// NMT messages, by id.
    pub nmt: Vec<NmtMessage>,
    /// Socket.IO services, by name.
    pub socketio_services: Vec<SioService>,
    /// Socket.IO events, by (service, direction, name).
    pub socketio_events: Vec<SioEvent>,
    /// Packet-layer records, by name.
    pub packets: Vec<PacketRecord>,
    /// Constants, by name.
    pub constants: Vec<Constant>,
    /// Facts, by key.
    pub facts: Vec<Fact>,
    /// Login HTTP API routes, by name.
    pub endpoints: Vec<Endpoint>,
    /// Login HTTP API objects, by name. Their keys keep the order of the base file.
    pub http_objects: Vec<HttpObject>,
    /// The settings of the implementation matrix (K112), when the catalog has
    /// [`MATRIX_FILE`]. With them every message record needs `phase` and `impl`.
    pub matrix: Option<MatrixSettings>,
    /// What only the loader can see: duplicates, dangling overrides, a missing build layer.
    pub(crate) load_findings: Vec<ValidationError>,
    /// Where each record is defined and, if so, overridden, by (record kind, key).
    pub(crate) origins: BTreeMap<(&'static str, String), Vec<Location>>,
}

impl Catalog {
    /// Number of records per kind, in a fixed order. A TCP message counts as a record.
    pub fn record_counts(&self) -> [(&'static str, usize); 14] {
        [
            ("enum", self.enums.len()),
            ("struct", self.structs.len()),
            ("tcp_opcode", self.tcp.len()),
            (
                "tcp_message",
                self.tcp.iter().map(|o| o.sub_opcodes.len()).sum(),
            ),
            ("udp_class", self.udp_classes.len()),
            ("rpc", self.rpcs.len()),
            ("nmt", self.nmt.len()),
            ("socketio_service", self.socketio_services.len()),
            ("socketio_event", self.socketio_events.len()),
            ("packet", self.packets.len()),
            ("constant", self.constants.len()),
            ("fact", self.facts.len()),
            ("endpoint", self.endpoints.len()),
            ("http_object", self.http_objects.len()),
        ]
    }
}

/// A place in a catalog file.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Location {
    /// Path relative to the catalog root, with `/` separators on every platform.
    pub file: String,
    /// Line of the record, counted from 1.
    pub line: usize,
}

impl std::fmt::Display for Location {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", self.file, self.line)
    }
}

/// Implements `JsonSchema` for a type that is written as a string in TOML.
macro_rules! string_schema {
    ($ty:ident, $doc:expr) => {
        impl schemars::JsonSchema for $ty {
            fn inline_schema() -> bool {
                false
            }
            fn schema_name() -> std::borrow::Cow<'static, str> {
                stringify!($ty).into()
            }
            fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
                schemars::json_schema!({ "type": "string", "description": $doc })
            }
        }
    };
}
use string_schema;

//! Unreal net driver of the zone server (spec §7, `IpNetDriver`).
//!
//! Knows no game types (R-ARCH-5): it works on the generated wire types of `ro-protocol` and the
//! bit streams of `ro-bitstream`.
//!
//! - [`packet`]: datagram framing (stateless header, termination bits, size limit).
//! - [`handshake`]: the server side of the stateless connect handshake.
//! - [`notify`]: the packet sequence and acknowledgement layer (`FNetPacketNotify`).
//! - [`netguid`]: the instance's NetGUID cache (`FNetGUIDCache`).
//! - [`export`]: per-connection NetGUID exports and their acknowledgement (`UPackageMapClient`),
//!   and the `RepContext` of a bunch the server writes.
//! - [`replication`]: `SerializeNewActor`, content blocks, replication conditions, change versions
//!   and the per-connection shadow state.
//! - [`rpc`]: RPC fields.
//! - [`packet_id`]: the connection's packet ids, which every delivery report is keyed on.
//! - [`bunch`]: bunches, their split into partial bunches.
//! - [`conn`]: one client connection: channels, reliable bunches and their resend, partial bunch
//!   reassembly, paced sending ([`UeConnection`]).
//! - [`refusal`]: the bunches a connection drops while it stays open, counted by reason through a
//!   counter its owner hands in (G-P8-36).
//!
//! A bunch is written content first: the writers pass every object reference to a
//! [`PackageMapContext`]; [`ConnectionPackageMap::write_exports`] then writes the export section
//! sections for the references the connection has not acknowledged. Each export section and the
//! content travel as pieces of one partial bunch (export pieces first, `bHasPackageMapExports`),
//! as `UChannel::SendBunch` sends them (`DataChannel.cpp:1302-1311`); splitting and sending is the
//! bunch layer's job ([`UeConnection::send_bunch`]), which may split the content but never an
//! export section (see [`export`]).

pub mod bunch;
mod channel;
pub mod conn;
pub mod export;
pub mod fault;
pub mod handshake;
pub mod netguid;
mod nmt;
pub mod notify;
pub mod packet;
pub mod packet_id;
pub mod refusal;
mod reliable;
pub mod replication;
pub mod rpc;

pub use bunch::{
    Bits, BunchError, BunchId, BunchPayload, ChannelIndex, MAX_PARTIAL_BUNCH, MAX_SINGLE_BUNCH,
    WireBunch,
};
pub use channel::ChannelError;
pub use conn::{
    BunchSent, ConnError, DEFAULT_RECEIVE_LIMIT, ExportCommit, Incoming, RefusedControl,
    UeConnection,
};

pub use export::{ConnectionPackageMap, ExportError, PackageMapContext};
pub use fault::{
    BAD_PACKET_COOLOFF, BAD_PACKET_PERIOD, BAD_PACKETS_PER_PERIOD, BAD_PERIOD_TOLERANCE,
};
pub use handshake::{HandshakeOutcome, InitialSequences, StatelessHandshake, initial_sequences};
pub use netguid::{NetGuid, NetGuidCache};
pub use nmt::{NmtError, decode_nmt, encode_nmt};
pub use notify::{DeliveryStatus, PacketNotify};
pub use packet::{
    Datagram, MAX_CONNECTION_PACKET_BITS, MAX_HANDSHAKE_PACKET_BITS, PacketError, finish_packet,
    read_datagram,
};
pub use packet_id::{PacketId, PacketIdRange};
pub use refusal::{BunchRefusals, RefusedBunch};
pub use reliable::make_relative;
pub use replication::{ContentObject, RepShadow, write_content_block};
pub use rpc::write_rpc;

/// A non-negative count fact (`i64` in the generated facts) as `usize`; at most `u16::MAX`, so it
/// fits every target. Evaluated at compile time: a fact out of range fails the build.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "range checked by the assert above the cast"
)]
pub(crate) const fn fact_usize(value: i64) -> usize {
    assert!(
        value >= 0 && value <= u16::MAX as i64,
        "count fact out of range"
    );
    value as usize
}

/// A non-negative fact (`i64` in the generated facts) as `u8`. Evaluated at compile time.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "range checked by the assert above the cast"
)]
pub(crate) const fn fact_u8(value: i64) -> u8 {
    assert!(
        value >= 0 && value <= u8::MAX as i64,
        "fact out of u8 range"
    );
    value as u8
}

/// A generated `u32` constant as `u16`. Evaluated at compile time.
#[expect(
    clippy::cast_possible_truncation,
    reason = "range checked by the assert above the cast"
)]
pub(crate) const fn u32_to_u16(value: u32) -> u16 {
    assert!(value <= u16::MAX as u32, "constant out of u16 range");
    value as u16
}

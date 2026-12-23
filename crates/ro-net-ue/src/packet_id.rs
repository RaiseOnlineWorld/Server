//! Packet ids of one connection: the engine's `UNetConnection::OutPacketId`, a counter that grows by
//! one with every packet sent and never wraps in a session. The packet header carries only its low
//! `SEQUENCE_BITS` (14) bits (`FNetPacketNotify`, catalog `packet::MAX_PACKETID`), and the
//! acknowledgement reports of the notify layer name packets by that wire sequence.
//!
//! Everything that waits for a delivery report (`ConnectionPackageMap`, `RepShadow`) keys on
//! [`PacketId`], never on the wire sequence: after 16384 packets (minutes of play) the sequence
//! wraps, and a comparison of wire sequences would treat new packets as old. The bunch layer (Task 30)
//! extends each `Delivered(seq)` / `Lost(seq)` with [`PacketId::from_wire`] against the newest packet
//! it has sent, and reports them in packet order, as `UNetConnection::ReceivedPacket` processes the
//! acknowledgement history.

use ro_protocol::packet::{HISTORY_WINDOW, MAX_PACKETID};

/// A packet of the connection, by its position in the session (`OutPacketId`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PacketId(pub u64);

impl PacketId {
    /// The packet a wire sequence names, given the newest packet sent: the one packet of the
    /// in-flight window (`HISTORY_WINDOW` packets up to `newest`) whose low bits are `seq`. `None`
    /// when `seq` is not a sequence or names no packet in flight.
    pub fn from_wire(seq: u32, newest: PacketId) -> Option<PacketId> {
        let modulus = u64::from(MAX_PACKETID);
        let seq = u64::from(seq);
        if seq >= modulus {
            return None;
        }
        let back = (newest.0 % modulus + modulus - seq) % modulus;
        if back >= u64::from(HISTORY_WINDOW) {
            return None;
        }
        newest.0.checked_sub(back).map(PacketId)
    }
}

/// The packets one bunch went out in (`FPacketIdRange`): a partial bunch spans several. Both ends
/// are included.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PacketIdRange {
    first: PacketId,
    last: PacketId,
}

impl PacketIdRange {
    /// The packets `first..=last`; `None` when `last` is before `first`.
    pub fn new(first: PacketId, last: PacketId) -> Option<Self> {
        (first <= last).then_some(Self { first, last })
    }

    /// One packet.
    pub fn one(id: PacketId) -> Self {
        Self {
            first: id,
            last: id,
        }
    }

    /// The first packet.
    pub fn first(&self) -> PacketId {
        self.first
    }

    /// The last packet.
    pub fn last(&self) -> PacketId {
        self.last
    }

    /// Whether `id` is one of the packets (`FPacketIdRange::InRange`).
    pub fn contains(&self, id: PacketId) -> bool {
        self.first <= id && id <= self.last
    }
}

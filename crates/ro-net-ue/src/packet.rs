//! Datagram framing of the zone UDP connection: the stateless header, the termination bits and the
//! size limit (spec §7, `IpNetDriver` with `StatelessConnectHandlerComponent`).
//!
//! A datagram is a [`StatelessHeader`] followed by either a [`HandshakePacket`] (handshake bit 1)
//! or a [`PacketHeader`] and bunches (handshake bit 0). The bits end in termination bits, then zero
//! bits pad to a whole byte:
//!
//! - a handshake datagram ends in one termination bit (`CapHandshakePacket`; it is sent raw, so the
//!   packet handler adds none), fact `udp.packet.handshake_termination_bits`;
//! - a connection datagram ends in two (`UNetConnection::FlushNet` writes one, the packet handler
//!   a second), fact `udp.packet.connection_termination_bits`. With one only, the client reads a
//!   zero last byte and closes the connection (prototype `docs/ue5-two-termination-bits-BREAKTHROUGH.md`).
//!
//! The reader is strict (R-PROTO-7): it never panics, and it rejects a datagram whose termination
//! bits are missing, whose handshake packet has trailing or missing bits, or which is larger than
//! [`MAX_PACKET_BYTES`].

use ro_bitstream::{BitError, BitReader, BitWriter};
use ro_protocol::facts::{
    UDP_PACKET_CONNECTION_TERMINATION_BITS, UDP_PACKET_HANDSHAKE_TERMINATION_BITS,
};
use ro_protocol::packet::{HandshakePacket, MAX_PACKET_BYTES, PacketHeader, StatelessHeader};
use ro_protocol::{DecodeError, Dir, EncodeError};

use crate::fact_usize;

/// Termination bits of a connection datagram.
const CONNECTION_TERMINATION_BITS: usize = fact_usize(UDP_PACKET_CONNECTION_TERMINATION_BITS);
/// Termination bits of a handshake datagram.
const HANDSHAKE_TERMINATION_BITS: usize = fact_usize(UDP_PACKET_HANDSHAKE_TERMINATION_BITS);
/// Largest datagram in bytes.
const MAX_BYTES: usize = fact_usize(MAX_PACKET_BYTES as i64);

const _: () = assert!(
    UDP_PACKET_CONNECTION_TERMINATION_BITS == 2 && UDP_PACKET_HANDSHAKE_TERMINATION_BITS == 1,
    "the framing below writes and strips exactly these termination bits"
);

/// Most bits a connection datagram can carry before its termination bits: stateless header,
/// packet header and bunches together, so that the finished datagram fits in [`MAX_PACKET_BYTES`].
pub const MAX_CONNECTION_PACKET_BITS: usize = MAX_BYTES * 8 - CONNECTION_TERMINATION_BITS;

/// Most bits a handshake datagram can carry before its termination bit.
pub const MAX_HANDSHAKE_PACKET_BITS: usize = MAX_BYTES * 8 - HANDSHAKE_TERMINATION_BITS;

/// Why a datagram could not be read or finished.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PacketError {
    /// The datagram is empty, ends in a zero byte, or lacks the second termination bit of a
    /// connection datagram.
    #[error("missing termination bit")]
    MissingTerminationBit,
    /// The datagram or the finished packet is larger than [`MAX_PACKET_BYTES`].
    #[error("{bytes} bytes, more than the {MAX_PACKET_BYTES}-byte limit")]
    TooLarge {
        /// Size of the datagram in bytes.
        bytes: usize,
    },
    /// A header or the handshake packet is malformed.
    #[error("decode: {0}")]
    Decode(#[from] DecodeError),
    /// A header or the handshake packet could not be written.
    #[error("encode: {0}")]
    Encode(#[from] EncodeError),
}

impl From<BitError> for PacketError {
    fn from(_: BitError) -> Self {
        // `BitReader::from_terminated` is the only bit-level operation here that can fail.
        Self::MissingTerminationBit
    }
}

/// A received datagram, split at the stateless header.
#[derive(Debug, Clone)]
pub enum Datagram<'a> {
    /// A stateless handshake packet.
    Handshake {
        /// The stateless header (`is_handshake` is `true`).
        header: StatelessHeader,
        /// The handshake packet, padding included.
        packet: HandshakePacket,
    },
    /// A packet of an established connection.
    Connection {
        /// The stateless header (`is_handshake` is `false`).
        header: StatelessHeader,
        /// The packet notify header and packet info.
        notify: PacketHeader,
        /// The bunch bits after the packet header, up to the termination bits.
        bunches: BitReader<'a>,
    },
}

/// Bit `index` of `bytes` (LSB first); `false` outside the slice.
fn bit_at(bytes: &[u8], index: usize) -> bool {
    bytes
        .get(index / 8)
        .is_some_and(|byte| (byte >> (index % 8)) & 1 == 1)
}

/// Reads one datagram that travelled in direction `dir`.
///
/// # Errors
/// [`PacketError::TooLarge`] above [`MAX_PACKET_BYTES`], [`PacketError::MissingTerminationBit`]
/// when the termination bits are missing, [`PacketError::Decode`] for a malformed header, a
/// handshake packet with trailing or missing bits, or a packet header whose history does not fit.
/// Never panics on untrusted input (R-PROTO-7).
pub fn read_datagram(bytes: &[u8], dir: Dir) -> Result<Datagram<'_>, PacketError> {
    if bytes.len() > MAX_BYTES {
        return Err(PacketError::TooLarge { bytes: bytes.len() });
    }
    // The last termination bit: the highest set bit of the last byte (PacketHandler::Incoming).
    let mut r = BitReader::from_terminated(bytes)?;
    let header = StatelessHeader::decode(&mut r)?;
    if header.is_handshake {
        // HandshakePacket's padding takes every remaining whole byte, so a leftover bit or a
        // missing byte is a decode error.
        let packet = HandshakePacket::decode(&mut r)?;
        return Ok(Datagram::Handshake { header, packet });
    }
    // The connection's own termination bit sits right below the packet handler's
    // (UNetConnection::ReceivedRawPacket); it must be set.
    let total = r.position().saturating_add(r.remaining());
    let Some(own_termination) = total.checked_sub(1) else {
        return Err(PacketError::MissingTerminationBit);
    };
    if !bit_at(bytes, own_termination) || own_termination < r.position() {
        return Err(PacketError::MissingTerminationBit);
    }
    let mut r = BitReader::new(bytes, own_termination);
    let header = StatelessHeader::decode(&mut r)?;
    let notify = PacketHeader::decode(dir, &mut r)?;
    Ok(Datagram::Connection {
        header,
        notify,
        bunches: r,
    })
}

/// Ends a connection packet: the two termination bits (UNetConnection and PacketHandler), then
/// zero bits to the byte boundary. `w` holds the stateless header, the packet header and the
/// bunches. The result never ends in a zero byte.
///
/// # Errors
/// [`PacketError::TooLarge`] when `w` holds more than [`MAX_CONNECTION_PACKET_BITS`] bits; the
/// packet is then dropped, never sent cut.
pub fn finish_packet(mut w: BitWriter) -> Result<Vec<u8>, PacketError> {
    if w.num_bits() > MAX_CONNECTION_PACKET_BITS {
        return Err(PacketError::TooLarge {
            bytes: w
                .num_bits()
                .saturating_add(CONNECTION_TERMINATION_BITS)
                .div_ceil(8),
        });
    }
    // UNetConnection::FlushNet's termination bit (NetConnection.cpp:2460).
    w.write_bit(true);
    // PacketHandler::Outgoing_Internal's termination bit (PacketHandler.cpp:850-856).
    Ok(w.finish(true))
}

/// Ends a handshake packet: one termination bit (`CapHandshakePacket`), then zero bits to the
/// byte boundary. `w` holds the stateless header and the handshake packet with its padding.
///
/// # Errors
/// [`PacketError::TooLarge`] when `w` holds more than [`MAX_HANDSHAKE_PACKET_BITS`] bits.
pub fn finish_handshake_packet(w: BitWriter) -> Result<Vec<u8>, PacketError> {
    if w.num_bits() > MAX_HANDSHAKE_PACKET_BITS {
        return Err(PacketError::TooLarge {
            bytes: w
                .num_bits()
                .saturating_add(HANDSHAKE_TERMINATION_BITS)
                .div_ceil(8),
        });
    }
    Ok(w.finish(true))
}

/// Writes a whole handshake datagram: stateless header, handshake packet, termination bit.
///
/// # Errors
/// [`PacketError::Encode`] when a field cannot be written (for example padding outside 8 to 16
/// bytes), [`PacketError::TooLarge`] as for [`finish_handshake_packet`].
pub fn write_handshake_datagram(
    header: &StatelessHeader,
    packet: &HandshakePacket,
) -> Result<Vec<u8>, PacketError> {
    let mut w = BitWriter::new();
    header.encode(&mut w)?;
    packet.encode(&mut w)?;
    finish_handshake_packet(w)
}

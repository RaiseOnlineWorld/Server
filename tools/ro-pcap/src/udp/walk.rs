//! Splitting a zone datagram into its records with the generated codecs of `ro_protocol::packet`,
//! and the bit helpers the rest of the UDP conversion uses.
//!
//! Layout (`catalog/udp/packet.toml`): a `StatelessHeader`, then either a `HandshakePacket` and
//! one termination bit (fact `udp.packet.handshake_termination_bits`), or a `PacketHeader`, the
//! bunches (`BunchHeader` and `bunch_data_bits` payload bits each) and two termination bits (fact
//! `udp.packet.connection_termination_bits`), then zero bits to the byte boundary. Every decoded
//! record is encoded again and must give the captured bits, so a fixture never holds a packet the
//! codecs do not reproduce.

use ro_bitstream::{BitReader, BitWriter};
use ro_protocol::Dir;
use ro_protocol::facts;
use ro_protocol::packet::{BunchHeader, HandshakePacket, PacketHeader, StatelessHeader};

/// Why a datagram could not be split. Fixed reasons only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct WalkError(pub(crate) &'static str);

/// One bunch and where it sits in its datagram.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Bunch {
    pub(crate) header: BunchHeader,
    /// First bit of the bunch header.
    pub(crate) start: usize,
    /// First payload bit.
    pub(crate) data_start: usize,
    /// One past the last payload bit.
    pub(crate) end: usize,
}

/// A decoded datagram.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Parsed {
    Handshake {
        stateless: StatelessHeader,
        packet: HandshakePacket,
        /// Bits before the termination bit.
        bits: usize,
    },
    Data {
        stateless: StatelessHeader,
        header: PacketHeader,
        bunches: Vec<Bunch>,
        /// Bits before the two termination bits.
        bits: usize,
    },
}

/// Reads `n` bits of `bytes` from bit `start` into a fresh, byte-aligned buffer.
pub(crate) fn get_bits(bytes: &[u8], start: usize, n: usize) -> Option<Vec<u8>> {
    let mut out = vec![0u8; n.div_ceil(8)];
    for i in 0..n {
        let pos = start.checked_add(i)?;
        let bit = (bytes.get(pos / 8)? >> (pos % 8)) & 1;
        if let Some(slot) = out.get_mut(i / 8) {
            *slot |= bit << (i % 8);
        }
    }
    Some(out)
}

/// Writes the first `n` bits of `data` into `bytes` from bit `start`, leaving the others alone.
pub(crate) fn put_bits(bytes: &mut [u8], start: usize, data: &[u8], n: usize) -> Option<()> {
    for i in 0..n {
        let bit = (data.get(i / 8)? >> (i % 8)) & 1;
        let pos = start.checked_add(i)?;
        let slot = bytes.get_mut(pos / 8)?;
        let mask = 1u8 << (pos % 8);
        *slot = if bit == 1 {
            *slot | mask
        } else {
            *slot & !mask
        };
    }
    Some(())
}

/// The first `n` bits of `writer` equal the bits `start..start + n` of `bytes`.
fn same_bits(writer: BitWriter, bytes: &[u8], start: usize, n: usize) -> bool {
    writer.num_bits() == n && get_bits(bytes, start, n).is_some_and(|b| b == writer.finish(false))
}

fn termination_bits(fact: i64) -> Result<usize, WalkError> {
    usize::try_from(fact).map_err(|_| WalkError("termination bit fact"))
}

/// Splits one datagram.
///
/// # Errors
/// A fixed reason when the datagram has no termination bit, does not decode or does not encode
/// back to its own bits.
pub(crate) fn parse(bytes: &[u8], dir: Dir) -> Result<Parsed, WalkError> {
    let all = BitReader::from_terminated(bytes)
        .map_err(|_| WalkError("datagram without termination bit"))?;
    let content = all.remaining();
    let mut r = BitReader::new(bytes, content);
    let stateless = StatelessHeader::decode(&mut r)
        .map_err(|_| WalkError("stateless header does not decode"))?;
    let extra = if stateless.is_handshake {
        termination_bits(facts::UDP_PACKET_HANDSHAKE_TERMINATION_BITS)?
    } else {
        termination_bits(facts::UDP_PACKET_CONNECTION_TERMINATION_BITS)?
    };
    // One termination bit is the highest set bit, already cut off; the others sit below it.
    let extra = extra.saturating_sub(1);
    let bits = content
        .checked_sub(extra)
        .ok_or(WalkError("datagram shorter than its termination bits"))?;
    for i in bits..content {
        if get_bits(bytes, i, 1) != Some(vec![1]) {
            return Err(WalkError("termination bit is not set"));
        }
    }
    let mut r = BitReader::new(bytes, bits);
    let stateless = StatelessHeader::decode(&mut r)
        .map_err(|_| WalkError("stateless header does not decode"))?;
    let mut w = BitWriter::new();
    stateless
        .encode(&mut w)
        .map_err(|_| WalkError("stateless header does not encode"))?;
    if stateless.is_handshake {
        let packet = HandshakePacket::decode(&mut r)
            .map_err(|_| WalkError("handshake packet does not decode"))?;
        if r.remaining() != 0 {
            return Err(WalkError("bits after the handshake padding"));
        }
        packet
            .encode(&mut w)
            .map_err(|_| WalkError("handshake packet does not encode"))?;
        if !same_bits(w, bytes, 0, bits) {
            return Err(WalkError("handshake packet does not encode to its bits"));
        }
        return Ok(Parsed::Handshake {
            stateless,
            packet,
            bits,
        });
    }
    let header = PacketHeader::decode(dir, &mut r)
        .map_err(|_| WalkError("packet header does not decode"))?;
    header
        .encode(dir, &mut w)
        .map_err(|_| WalkError("packet header does not encode"))?;
    if !same_bits(w, bytes, 0, r.position()) {
        return Err(WalkError("packet header does not encode to its bits"));
    }
    let mut bunches = Vec::new();
    while r.remaining() > 0 {
        let start = r.position();
        let header =
            BunchHeader::decode(&mut r).map_err(|_| WalkError("bunch header does not decode"))?;
        let data_start = r.position();
        let mut hw = BitWriter::new();
        header
            .encode(&mut hw)
            .map_err(|_| WalkError("bunch header does not encode"))?;
        if !same_bits(hw, bytes, start, data_start - start) {
            return Err(WalkError("bunch header does not encode to its bits"));
        }
        let data_bits =
            usize::try_from(header.bunch_data_bits).map_err(|_| WalkError("bunch size"))?;
        if data_bits > r.remaining() {
            return Err(WalkError("bunch payload runs past the packet"));
        }
        let mut left = data_bits;
        while left > 0 {
            let step = left.min(32);
            r.read_bits(u32::try_from(step).map_err(|_| WalkError("bunch size"))?)
                .map_err(|_| WalkError("bunch payload"))?;
            left -= step;
        }
        bunches.push(Bunch {
            header,
            start,
            data_start,
            end: r.position(),
        });
    }
    Ok(Parsed::Data {
        stateless,
        header,
        bunches,
        bits,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bits_round_trip_at_any_offset() {
        let mut buf = vec![0u8; 4];
        put_bits(&mut buf, 5, &[0b1011_0110, 0b11], 10).unwrap();
        assert_eq!(get_bits(&buf, 5, 10).unwrap(), vec![0b1011_0110, 0b11]);
        assert_eq!(get_bits(&buf, 0, 5).unwrap(), vec![0]);
        assert!(get_bits(&buf, 30, 5).is_none());
    }

    #[test]
    fn a_datagram_without_termination_bit_is_an_error() {
        assert_eq!(
            parse(&[0x12, 0x00], Dir::C2S),
            Err(WalkError("datagram without termination bit"))
        );
    }
}

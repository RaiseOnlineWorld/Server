//! Datagram framing on generated input: termination bits, size limit and the strict reader.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use proptest::prelude::*;
use ro_bitstream::{BitReader, BitWriter};
use ro_net_ue::packet::finish_handshake_packet;
use ro_net_ue::{
    MAX_CONNECTION_PACKET_BITS, MAX_HANDSHAKE_PACKET_BITS, PacketError, finish_packet,
    read_datagram,
};
use ro_protocol::Dir;
use ro_protocol::packet::MAX_PACKET_BYTES;

fn max_bytes() -> usize {
    usize::try_from(MAX_PACKET_BYTES).unwrap()
}

/// A writer holding `bits` (bit i = `pattern[i % len]`).
fn writer(bits: usize, pattern: &[bool]) -> BitWriter {
    let mut w = BitWriter::new();
    for i in 0..bits {
        w.write_bit(pattern[i % pattern.len()]);
    }
    w
}

proptest! {
    #[test]
    fn finished_packet_never_ends_in_zero(
        bits in 0..=MAX_CONNECTION_PACKET_BITS,
        pattern in proptest::collection::vec(any::<bool>(), 1..64),
    ) {
        let w = writer(bits, &pattern);
        let bytes = finish_packet(w).unwrap();
        prop_assert!(bytes.len() <= max_bytes());
        prop_assert_ne!(bytes.last().copied(), Some(0));
        prop_assert_eq!(bytes.len(), (bits + 2).div_ceil(8));
        // Both termination bits: the top set bit and the bit below it.
        let r = BitReader::from_terminated(&bytes).unwrap();
        prop_assert_eq!(r.remaining(), bits + 1);
        let mut r = BitReader::new(&bytes, bits + 1);
        for i in 0..bits {
            prop_assert_eq!(r.read_bit().unwrap(), pattern[i % pattern.len()]);
        }
        prop_assert!(r.read_bit().unwrap(), "first termination bit");
    }

    #[test]
    fn finished_handshake_packet_has_one_termination_bit(bits in 0..=MAX_HANDSHAKE_PACKET_BITS) {
        let bytes = finish_handshake_packet(writer(bits, &[false])).unwrap();
        prop_assert!(bytes.len() <= max_bytes());
        prop_assert_eq!(BitReader::from_terminated(&bytes).unwrap().remaining(), bits);
    }

    #[test]
    fn random_datagrams_never_panic(bytes in proptest::collection::vec(any::<u8>(), 0..1100)) {
        let _ = read_datagram(&bytes, Dir::C2S);
        let _ = read_datagram(&bytes, Dir::S2C);
    }
}

#[test]
fn oversized_packets_are_refused() {
    let too_many = MAX_CONNECTION_PACKET_BITS + 1;
    assert_eq!(
        finish_packet(writer(too_many, &[true])),
        Err(PacketError::TooLarge {
            bytes: max_bytes() + 1
        })
    );
    assert!(matches!(
        finish_handshake_packet(writer(MAX_HANDSHAKE_PACKET_BITS + 1, &[true])),
        Err(PacketError::TooLarge { .. })
    ));
    let datagram = vec![0xff; max_bytes() + 1];
    assert!(matches!(
        read_datagram(&datagram, Dir::C2S),
        Err(PacketError::TooLarge { .. })
    ));
}

#[test]
fn connection_packet_without_its_own_termination_bit_is_refused() {
    // Stateless header (6 bits, handshake bit 0), then a 0 where the connection's termination
    // bit belongs, then the packet handler's termination bit.
    let mut w = BitWriter::new();
    w.write_bits(0, 6);
    w.write_bit(false);
    let bytes = w.finish(true);
    assert_eq!(
        read_datagram(&bytes, Dir::C2S).err(),
        Some(PacketError::MissingTerminationBit)
    );
    assert_eq!(
        read_datagram(&[], Dir::C2S).err(),
        Some(PacketError::MissingTerminationBit)
    );
    assert_eq!(
        read_datagram(&[0x12, 0x00], Dir::C2S).err(),
        Some(PacketError::MissingTerminationBit)
    );
}

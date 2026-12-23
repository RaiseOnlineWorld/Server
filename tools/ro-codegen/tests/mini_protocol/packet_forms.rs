//! The packet-layer codec generated for every field type, against bits written by hand.
#![allow(clippy::unwrap_used, reason = "tests")]

use ro_bitstream::{BitReader, BitWriter};
use ro_protocol::enums::ENetRole;
use ro_protocol::packet::MiniPacket;
use ro_protocol::ue::Name;
use ro_protocol::{DecodeError, Dir, EncodeError};

fn full() -> MiniPacket {
    MiniPacket {
        enabled: true,
        code: 1,
        role: ENetRole::RoleAuthority,
        wide: Some(0x1234),
        word: 0xdead_beef,
        time: -1.0,
        blob: Some([1, 2, 3, 4]),
        index: 300,
        small: Some(7),
        extra: true,
        server_only: Some(9),
        label: Some(Name::Hardcoded(255)),
        history: vec![0xffff_ffff, 1],
        padding: vec![0xaa, 0xbb],
    }
}

fn roundtrip(p: &MiniPacket, dir: Dir) -> MiniPacket {
    let mut w = BitWriter::new();
    p.encode(dir, &mut w).unwrap();
    let n = w.num_bits();
    let bytes = w.finish(false);
    let mut r = BitReader::new(&bytes, n);
    let decoded = MiniPacket::decode(dir, &mut r).unwrap();
    assert_eq!(r.remaining(), 0);
    decoded
}

#[test]
fn every_field_type_roundtrips() {
    let p = full();
    assert_eq!(roundtrip(&p, Dir::S2C), p);
    let mut c2s = p.clone();
    c2s.server_only = None;
    assert_eq!(roundtrip(&c2s, Dir::C2S), c2s);
}

#[test]
fn fields_follow_the_hand_written_bit_order() {
    let mut p = full();
    p.enabled = false;
    p.wide = None;
    p.small = None;
    p.extra = false;
    p.role = ENetRole::RoleNone;
    p.blob = None;
    p.index = 1;
    p.label = None;
    p.code = 0;
    p.history = vec![5];
    p.padding = vec![0x7f];
    let mut w = BitWriter::new();
    w.write_bit(false);
    w.write_bits(0, 2);
    w.write_bits(0, 8);
    w.write_u32_le(0xdead_beef);
    w.write_f64_le(-1.0);
    w.write_int_packed(1);
    w.write_bits(9, 8);
    w.write_u32_le(5);
    w.write_bytes(&[0x7f]);
    let n = w.num_bits();
    let expected = w.finish(false);
    let mut out = BitWriter::new();
    p.encode(Dir::S2C, &mut out).unwrap();
    assert_eq!(out.num_bits(), n);
    assert_eq!(out.finish(false), expected);
}

#[test]
fn conditions_are_enforced_when_encoding() {
    let mut p = full();
    p.enabled = false;
    assert_eq!(
        p.encode(Dir::S2C, &mut BitWriter::new()),
        Err(EncodeError::UnexpectedConditional {
            field: "MiniPacket.wide"
        })
    );
    let mut p = full();
    p.extra = false;
    p.index = 1;
    assert_eq!(
        p.encode(Dir::S2C, &mut BitWriter::new()),
        Err(EncodeError::UnexpectedConditional {
            field: "MiniPacket.label"
        })
    );
    let mut p = full();
    p.small = Some(15);
    let mut w = BitWriter::new();
    assert_eq!(
        p.encode(Dir::S2C, &mut w),
        Err(EncodeError::OutOfRange {
            field: "MiniPacket.small"
        })
    );
    assert_eq!(w.num_bits(), 0);
    let mut p = full();
    p.code = 2;
    assert_eq!(
        p.encode(Dir::S2C, &mut BitWriter::new()),
        Err(EncodeError::OutOfRange {
            field: "MiniPacket.code"
        })
    );
}

#[test]
fn reset_code_and_bad_enum_on_decode() {
    let mut p = full();
    p.code = 3;
    assert_eq!(roundtrip(&p, Dir::S2C), p);

    let mut w = BitWriter::new();
    w.write_bit(false);
    w.write_bits(0, 2);
    w.write_bits(4, 8);
    w.write_bytes(&[0; 32]);
    let bytes = w.finish(false);
    let mut r = BitReader::new(&bytes, bytes.len() * 8);
    assert_eq!(
        MiniPacket::decode(Dir::C2S, &mut r),
        Err(DecodeError::InvalidEnum {
            field: "MiniPacket.role",
            value: 4
        })
    );
}

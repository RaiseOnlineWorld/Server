//! `decode_tcp` picks the layout by opcode, direction, sub-opcode and `when`.
#![allow(clippy::unwrap_used, reason = "tests")]

use ro_protocol::{DecodeError, Dir, decode_tcp};

#[test]
fn unknown_layouts_name_opcode_sub_opcode_and_direction() {
    assert_eq!(
        decode_tcp(Dir::C2S, &[0x99, 0x01]),
        Err(DecodeError::UnknownLayout {
            opcode: 0x99,
            sub: None,
            dir: Dir::C2S
        })
    );
    // 0x21 has sub-opcodes in this direction, but not 0x07.
    assert_eq!(
        decode_tcp(Dir::S2C, &[0x21, 0x07]),
        Err(DecodeError::UnknownLayout {
            opcode: 0x21,
            sub: Some(0x07),
            dir: Dir::S2C
        })
    );
    // 0x04 exists only from the server.
    assert_eq!(
        decode_tcp(Dir::C2S, &[0x04, 0, 0]),
        Err(DecodeError::UnknownLayout {
            opcode: 0x04,
            sub: None,
            dir: Dir::C2S
        })
    );
    assert!(matches!(
        decode_tcp(Dir::S2C, &[]),
        Err(DecodeError::Truncated { .. })
    ));
    assert!(matches!(
        decode_tcp(Dir::S2C, &[0x21]),
        Err(DecodeError::Truncated { .. })
    ));
}

#[test]
fn a_layout_with_an_unresolved_type_has_no_codec() {
    assert_eq!(
        decode_tcp(Dir::C2S, &[0x22, 1, 2]),
        Err(DecodeError::NoCodec {
            opcode: 0x22,
            sub: None,
            dir: Dir::C2S
        })
    );
}

#[test]
fn when_dispatch_reads_the_first_field() {
    let compact = decode_tcp(Dir::S2C, &[3, 1, 7, 1, 0, 0, 0, 0]).unwrap();
    assert!(matches!(
        compact,
        ro_protocol::TcpMessage::ActorSpawnSelfCompact(_)
    ));
    assert!(matches!(
        decode_tcp(Dir::S2C, &[3, 1]),
        Err(DecodeError::Truncated { .. })
    ));
}

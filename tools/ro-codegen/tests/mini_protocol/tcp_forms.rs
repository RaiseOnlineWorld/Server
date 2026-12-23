//! Every TCP wire form of the mini catalog against bytes written by hand, both directions.
#![allow(clippy::unwrap_used, reason = "tests")]

use ro_protocol::enums::{ENetRole, EResult, ESigned, Eclanyetki};
use ro_protocol::tcp::*;
use ro_protocol::text::{AnsiString, RawString, Utf8String};
use ro_protocol::{DecodeError, Dir, EncodeError, FString, decode_tcp};

#[track_caller]
fn assert_bytes(message: TcpMessage, dir: Dir, wire: &[u8]) {
    let mut out = Vec::new();
    message.encode(&mut out).unwrap();
    assert_eq!(out, wire, "encode");
    assert_eq!(decode_tcp(dir, wire).unwrap(), message, "decode");
}

#[test]
fn scalars() {
    let m = Scalars {
        a_u8: 1,
        a_i8: -2,
        a_u16: 0x0304,
        a_i16: -5,
        a_u32: 0x0a0b_0c0d,
        a_i32: -1,
        a_u64: 0x0102_0304_0506_0708,
        a_i64: -2,
        is_on: true,
        ratio: 1.0,
        precise: 0.5,
        label: FString::new("Hi"),
    };
    let wire = [
        0x20, 0x01, 0xfe, 0x04, 0x03, 0xfb, 0xff, 0x0d, 0x0c, 0x0b, 0x0a, 0xff, 0xff, 0xff, 0xff,
        0x08, 0x07, 0x06, 0x05, 0x04, 0x03, 0x02, 0x01, 0xfe, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
        0xff, 0x01, 0x00, 0x00, 0x80, 0x3f, 0, 0, 0, 0, 0, 0, 0xe0, 0x3f, 0x03, 0, 0, 0, b'H',
        b'i', 0,
    ];
    assert_bytes(TcpMessage::Scalars(m), Dir::S2C, &wire);
    assert_eq!(Scalars::OPCODE, 0x20);
}

#[test]
fn texts_and_bytes() {
    let m = Texts {
        name: Utf8String::from("ab"),
        code: AnsiString::from_ascii("ABCD").unwrap(),
        note: RawString::from_bytes(vec![0x01]),
        blob: vec![9, 8],
        tag: vec![7],
        tail: vec![5, 5],
    };
    let wire = [
        0x20, 0x02, 0x00, b'a', b'b', b'A', b'B', b'C', b'D', 0x01, 0x01, 0x02, 9, 8, 0x01, 0x00,
        7, 5, 5,
    ];
    assert_bytes(TcpMessage::Texts(m.clone()), Dir::C2S, &wire);
    // A fixed-length string is never truncated or padded.
    let short = Texts {
        code: AnsiString::from_ascii("ABC").unwrap(),
        ..m.clone()
    };
    let mut out = vec![0xee];
    assert_eq!(
        short.encode(&mut out),
        Err(EncodeError::WrongCount {
            field: "Texts.code",
            expected: 4,
            actual: 3
        })
    );
    assert_eq!(out, [0xee], "nothing is written on error");
    let long = Texts {
        blob: vec![0; 256],
        ..m
    };
    assert_eq!(
        long.encode(&mut Vec::new()),
        Err(EncodeError::TooLong {
            field: "Texts.blob",
            len: 256
        })
    );
}

fn counted() -> Counted {
    Counted {
        items: vec![
            CountedItems {
                id: 1,
                role: ENetRole::RoleAuthority,
            },
            CountedItems {
                id: 2,
                role: ENetRole::RoleNone,
            },
        ],
        pair: vec![CountedPair { x: -1 }, CountedPair { x: 2 }],
        tagged: vec![CountedTagged { t: 9 }],
        boxed: CountedBoxed { w: 1, h: Some(2) },
        rest: vec![CountedRest { r: 4 }, CountedRest { r: 5 }],
    }
}

const COUNTED: [u8; 26] = [
    0x21, 0x01, 0x02, 1, 0, 0, 0, 3, 2, 0, 0, 0, 0, 0xff, 0xff, 2, 0, 1, 0, 9, 4, 1, 0, 2, 0, 4,
];

#[test]
fn arrays_and_sized_structs() {
    let mut wire = COUNTED.to_vec();
    wire.push(5);
    assert_bytes(TcpMessage::Counted(counted()), Dir::S2C, &wire);
    let wrong = Counted {
        pair: vec![CountedPair { x: 1 }],
        ..counted()
    };
    assert_eq!(
        wrong.encode(&mut Vec::new()),
        Err(EncodeError::WrongCount {
            field: "Counted.pair",
            expected: 2,
            actual: 1
        })
    );
}

#[test]
fn conditions() {
    let a = Conditional {
        mode: 3,
        is_on: false,
        extra: Some(7),
        detail: Some(vec![0xaa]),
        bonus: None,
        deep: None,
        after: None,
        counts: Some(vec![ConditionalCounts { c: 1 }, ConditionalCounts { c: 2 }]),
    };
    let wire = [
        0x21, 0x02, 0x03, 0x00, 7, 0, 0, 0, 0x01, 0xaa, 0x02, 0x00, 1, 2,
    ];
    assert_bytes(TcpMessage::Conditional(a.clone()), Dir::S2C, &wire);
    let b = Conditional {
        mode: 8,
        is_on: true,
        extra: None,
        detail: None,
        bonus: Some(5),
        deep: Some(ConditionalDeep {
            has: 1,
            value: Some(0x0102),
        }),
        after: None,
        counts: None,
    };
    assert_bytes(
        TcpMessage::Conditional(b),
        Dir::S2C,
        &[0x21, 0x02, 0x08, 0x01, 0x05, 0x01, 0x02, 0x01],
    );
    let missing = Conditional {
        extra: None,
        ..a.clone()
    };
    assert_eq!(
        missing.encode(&mut Vec::new()),
        Err(EncodeError::MissingConditional {
            field: "Conditional.extra"
        })
    );
    let unexpected = Conditional {
        bonus: Some(1),
        ..a.clone()
    };
    assert_eq!(
        unexpected.encode(&mut Vec::new()),
        Err(EncodeError::UnexpectedConditional {
            field: "Conditional.bonus"
        })
    );
    // A condition on a length that the encoder computes: one element makes `after` necessary.
    let one = Conditional {
        counts: Some(vec![ConditionalCounts { c: 1 }]),
        ..a
    };
    assert_eq!(
        one.encode(&mut Vec::new()),
        Err(EncodeError::MissingConditional {
            field: "Conditional.after"
        })
    );
    let with_after = Conditional {
        after: Some(9),
        ..one
    };
    let mut out = Vec::new();
    with_after.encode(&mut out).unwrap();
    assert_eq!(
        out,
        [
            0x21, 0x02, 0x03, 0x00, 7, 0, 0, 0, 0x01, 0xaa, 0x01, 0x00, 9, 1
        ]
    );
}

#[test]
fn constants_and_enums() {
    let m = Constants {
        pad: [9, 9, 9],
        version: 8,
        role: ENetRole::RoleAutonomousProxy,
        sign: ESigned::Minus,
        result: EResult::SUCCESS,
    };
    let wire = [
        0x21, 0x02, 0xef, 0xbe, 9, 9, 9, 8, 0x02, 0xab, 0xcd, 2, 0, 0, 0, 0xff, 0, 0,
    ];
    assert_bytes(TcpMessage::Constants(m), Dir::C2S, &wire);
    let field_error = |at: usize, value: u8| {
        let mut bad = wire.to_vec();
        bad[at] = value;
        decode_tcp(Dir::C2S, &bad).unwrap_err()
    };
    assert_eq!(
        field_error(2, 0),
        DecodeError::ConstantMismatch {
            field: "Constants.magic"
        }
    );
    assert_eq!(
        field_error(9, 0),
        DecodeError::ConstantMismatch {
            field: "Constants.marker"
        }
    );
    assert_eq!(
        field_error(11, 9),
        DecodeError::InvalidEnum {
            field: "Constants.role",
            value: 9
        }
    );
    // The `_MAX` entry is not a value.
    assert_eq!(
        field_error(16, 2),
        DecodeError::InvalidEnum {
            field: "Constants.result",
            value: 2
        }
    );
}

#[test]
fn when_selects_the_layout() {
    let compact = ActorSpawnSelfCompact {
        spawn_kind: 0,
        clan_rank: Eclanyetki::Assistant,
        display_name: FString::new(""),
    };
    assert_bytes(
        TcpMessage::ActorSpawnSelfCompact(compact.clone()),
        Dir::S2C,
        &[3, 1, 0, 1, 0, 0, 0, 0],
    );
    let full = ActorSpawnSelfFull {
        clan_rank: Eclanyetki::Leader,
        is_leader: true,
        reserved_7: [0xa1, 0x68],
        clan_id: -1,
    };
    let wire = [3, 1, 1, 0, 0, 0, 0, 1, 0xa1, 0x68, 0xff, 0xff, 0xff, 0xff];
    assert_bytes(TcpMessage::ActorSpawnSelfFull(full), Dir::S2C, &wire);
    let wrong = ActorSpawnSelfCompact {
        spawn_kind: 1,
        ..compact
    };
    assert_eq!(
        wrong.encode(&mut Vec::new()),
        Err(EncodeError::WhenViolated {
            message: "ActorSpawnSelfCompact"
        })
    );
    assert_eq!(
        ActorSpawnSelfCompact::decode(&wire),
        Err(DecodeError::NotThisMessage {
            message: "ActorSpawnSelfCompact"
        })
    );
}

#[test]
fn byte_length_of_a_struct() {
    let m = MovementSync {
        state: MovementSyncState {
            sync_flags: 1,
            position_x: Some(2.0),
        },
    };
    assert_bytes(
        TcpMessage::MovementSync(m),
        Dir::C2S,
        &[2, 5, 1, 0, 0, 0, 0x40],
    );
    let empty = MovementSync {
        state: MovementSyncState {
            sync_flags: 0,
            position_x: None,
        },
    };
    assert_bytes(TcpMessage::MovementSync(empty), Dir::C2S, &[2, 1, 0]);
    assert_eq!(
        decode_tcp(Dir::C2S, &[2, 6, 1, 0, 0, 0, 0x40, 0]),
        Err(DecodeError::TrailingBytes {
            field: "MovementSync.state",
            count: 1
        })
    );
}

#[test]
fn login_messages_and_the_build_layer() {
    let result = LoginResult {
        result_code: 0,
        session_guid: Utf8String::from("ab"),
    };
    assert_bytes(
        TcpMessage::LoginResult(result),
        Dir::S2C,
        &[1, 0, 2, 0, b'a', b'b'],
    );
    let request = LoginRequest {
        login_request_kv: b"k=v".to_vec(),
        cipher_trailer: [0, 1, 2, 3, 4, 5, 6, 7],
    };
    let wire = [1, 3, 0, b'k', b'=', b'v', 0, 1, 2, 3, 4, 5, 6, 7];
    assert_bytes(TcpMessage::LoginRequest(request), Dir::C2S, &wire);
}

#[test]
fn nested_conditions_see_the_enclosing_fields() {
    let m = ActorList {
        entries: vec![ActorListEntries {
            unit_type: 0,
            actor_id: 5,
            character: ActorListEntriesCharacter {
                selector: 1,
                short_name: Some(RawString::from_bytes(vec![b'x'])),
                position_x: None,
            },
        }],
    };
    let wire = [3, 5, 1, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 1, 1, 0, b'x'];
    assert_bytes(TcpMessage::ActorList(m), Dir::S2C, &wire);
}

#[test]
fn compressed_messages() {
    let inner = [1, 0, 2, 0, b'a', b'b'];
    let mut wire = vec![4, 6, 0];
    wire.extend(ro_zlib::compress_level6(&inner).unwrap());
    let m = CompressedMessage {
        compressed_block: Box::new(decode_tcp(Dir::S2C, &inner).unwrap()),
    };
    assert_bytes(TcpMessage::CompressedMessage(m), Dir::S2C, &wire);
    // Wrong inflated length.
    let mut bad = wire.clone();
    bad[1] = 7;
    assert!(matches!(
        decode_tcp(Dir::S2C, &bad),
        Err(DecodeError::Zlib { .. })
    ));
    // A compressed message inside a compressed message.
    let mut nested = vec![4];
    nested.extend(u16::try_from(wire.len()).unwrap().to_le_bytes());
    nested.extend(ro_zlib::compress_level6(&wire).unwrap());
    assert_eq!(
        decode_tcp(Dir::S2C, &nested),
        Err(DecodeError::NestingTooDeep {
            field: "CompressedMessage.compressed_block"
        })
    );
}

#[test]
fn messages_are_consumed_exactly() {
    let mut long = COUNTED.to_vec();
    long.extend([5, 6]);
    // The rest array takes everything, so check a message without one.
    assert!(decode_tcp(Dir::S2C, &long).is_ok());
    assert_eq!(
        decode_tcp(Dir::S2C, &[1, 0, 2, 0, b'a', b'b', 0]),
        Err(DecodeError::TrailingBytes {
            field: "LoginResult",
            count: 1
        })
    );
    assert!(matches!(
        decode_tcp(Dir::S2C, &[1, 0, 2, 0, b'a']),
        Err(DecodeError::Truncated { .. })
    ));
}

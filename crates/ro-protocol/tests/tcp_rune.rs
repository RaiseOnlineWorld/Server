//! The rune socket's records, s2c and c2s 0x40 (Phase 5 Task 3; R-PROTO-8): each constructed payload
//! decodes as its record and encodes back byte for byte; every truncation, a trailing byte, an unknown
//! enum value and a `bool8` out of range are errors, never panics. None of them was captured, so there is
//! no golden.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "tests"
)]

use ro_protocol::enums::{ERuinFlagType, ERuinLimitedSlotType, ERuinType, RuneErrorCode};
use ro_protocol::tcp::{RuneSocketRequest, RuneSocketResultFailure, RuneSocketResultSuccess};
use ro_protocol::{Dir, TcpMessage, decode_tcp};

const REQUEST: [u8; 5] = [0x40, 0x01, 3, 4, 9];
const FAILURE: [u8; 3] = [0x40, 0x00, 12];
const SUCCESS: [u8; 19] = [
    0x40, 0x01, // opcode, success
    3, 9, 4, // item slot, stone slot, socket
    1, 1, 3, // empty, open, HPBONUS
    0x4b, 0, 0, 0, // 75
    1, // burned
    3, 1, // LeftHand, Expirated
    0x00, 0xd2, 0x49, 0x6b, // 1 800 000 000
];

// covers: tcp:0x40:rune_socket_request tcp:0x40:rune_socket_result_failure tcp:0x40:rune_socket_result_success
#[test]
fn the_three_records_round_trip() {
    let request = TcpMessage::RuneSocketRequest(RuneSocketRequest {
        inventory_slot: 3,
        rune_slot: 4,
        rune_stone_slot: 9,
    });
    let failure = TcpMessage::RuneSocketResultFailure(RuneSocketResultFailure {
        error_code: RuneErrorCode::MissingStone,
    });
    let changed = TcpMessage::RuneSocketResultSuccess(RuneSocketResultSuccess {
        target_inventory_slot: 3,
        rune_stone_inventory_slot: 9,
        rune_slot_number: 4,
        rune_is_slot_empty: true,
        rune_is_slot_open: true,
        rune_type: ERuinType::Hpbonus,
        rune_value: 75,
        is_burn_material: true,
        rune_limited_slot: ERuinLimitedSlotType::LeftHand,
        rune_flag: ERuinFlagType::Expirated,
        rune_expiration_time: 1_800_000_000,
    });
    for (dir, bytes, expected) in [
        (Dir::C2S, &REQUEST[..], request),
        (Dir::S2C, &FAILURE[..], failure),
        (Dir::S2C, &SUCCESS[..], changed),
    ] {
        let decoded = decode_tcp(dir, bytes).unwrap();
        assert_eq!(decoded, expected);
        let mut encoded = Vec::new();
        decoded.encode(&mut encoded).unwrap();
        assert_eq!(encoded, bytes);
    }
}

#[test]
fn malformed_records_are_errors() {
    let mut checked = 0;
    for (dir, bytes) in [
        (Dir::C2S, &REQUEST[..]),
        (Dir::S2C, &FAILURE[..]),
        (Dir::S2C, &SUCCESS[..]),
    ] {
        for length in 0..bytes.len() {
            assert!(decode_tcp(dir, &bytes[..length]).is_err(), "{length}");
            checked += 1;
        }
        let mut longer = bytes.to_vec();
        longer.push(0);
        assert!(decode_tcp(dir, &longer).is_err(), "a trailing byte");
    }
    assert_eq!(checked, 5 + 3 + 19, "vacuum guard");
    // The bool8 fields at 5, 6 and 12, the enums at 7, 13 and 14.
    for (at, value) in [(5, 2), (6, 2), (12, 2), (7, 255), (13, 7), (14, 3)] {
        let mut bad = SUCCESS.to_vec();
        bad[at] = value;
        assert!(decode_tcp(Dir::S2C, &bad).is_err(), "byte {at} = {value}");
    }
    assert!(
        decode_tcp(Dir::S2C, &[0x40, 0x00, 16]).is_err(),
        "no such code"
    );
}

//! Arbitrary input never makes a decoder panic, and whatever decodes re-encodes to the same bytes
//! or bits. The one exception is the compressed message: its stream is re-made by zlib level 6, so
//! there the decoded value must survive the round trip instead.
//!
//! The runs use a fixed seed, so they are repeatable, and count the inputs that decoded: a run
//! below its minimum proves nothing (R-TEST-3).
#![allow(clippy::unwrap_used, reason = "tests")]

use std::cell::Cell;

use proptest::prelude::*;
use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};
use ro_bitstream::{BitReader, BitWriter};
use ro_protocol::nmt::NmtMessage;
use ro_protocol::rpcs::{forms_actor_c, mmo_player_controller_c};
use ro_protocol::{DecodeError, Dir, TcpMessage, decode_tcp};

/// Opcode and sub-opcode prefixes of the mini catalog, so that inputs reach the fields.
const PREFIXES: [&[u8]; 9] = [
    &[0x01],
    &[0x02],
    &[0x03, 0x01],
    &[0x03, 0x05],
    &[0x04],
    &[0x20],
    &[0x21, 0x01],
    &[0x21, 0x02],
    &[],
];

/// Random inputs that must reach a field decoder (the fixed seed gives 1209).
const MIN_RANDOM_TCP: usize = 1200;
/// Mutated valid messages that must decode (the fixed seed gives 3904 of 16000).
const MIN_MUTATED_TCP: usize = 3800;
/// Random bit strings that must decode in one of the three decoders (the fixed seed gives 1982).
const MIN_BITS: usize = 1900;

/// Cases per run.
const CASES: u32 = 2000;

/// A runner with a fixed seed.
fn runner() -> TestRunner {
    TestRunner::new_with_rng(
        Config {
            cases: CASES,
            failure_persistence: None,
            ..Config::default()
        },
        TestRng::deterministic_rng(RngAlgorithm::ChaCha),
    )
}

/// What became of one TCP input.
#[derive(PartialEq)]
enum Outcome {
    /// Decoded, and the round trip holds.
    Decoded,
    /// A layout was chosen and its field decoder rejected the input.
    Rejected,
    /// No layout: the field decoders were not reached.
    NoLayout,
}

/// Round-trips one input.
fn check_tcp(dir: Dir, input: &[u8]) -> Result<Outcome, TestCaseError> {
    let message = match decode_tcp(dir, input) {
        Ok(message) => message,
        Err(DecodeError::UnknownLayout { .. } | DecodeError::NoCodec { .. }) => {
            return Ok(Outcome::NoLayout);
        }
        Err(_) => return Ok(Outcome::Rejected),
    };
    let mut out = Vec::new();
    message.encode(&mut out).unwrap();
    if matches!(message, TcpMessage::CompressedMessage(_)) {
        prop_assert_eq!(decode_tcp(dir, &out).unwrap(), message);
    } else {
        prop_assert_eq!(out, input);
    }
    Ok(Outcome::Decoded)
}

/// Round-trips the bits one decoder consumes; `true` when it decoded.
fn check_bits<T: PartialEq + std::fmt::Debug>(
    bytes: &[u8],
    decode: impl Fn(&mut BitReader<'_>) -> Result<T, ro_protocol::DecodeError>,
    encode: impl Fn(&T, &mut BitWriter) -> Result<(), ro_protocol::EncodeError>,
) -> Result<bool, TestCaseError> {
    let mut r = BitReader::new(bytes, bytes.len() * 8);
    let Ok(value) = decode(&mut r) else {
        return Ok(false);
    };
    let used = r.position();
    let mut w = BitWriter::new();
    encode(&value, &mut w).unwrap();
    prop_assert_eq!(w.num_bits(), used);
    let mut original = BitWriter::new();
    original.write_raw_bits(bytes, used).unwrap();
    prop_assert_eq!(w.finish(false), original.finish(false));
    Ok(true)
}

#[track_caller]
fn assert_enough(what: &str, count: usize, minimum: usize) {
    eprintln!("{count} inputs {what}");
    assert!(
        count >= minimum,
        "only {count} inputs {what}, the run needs {minimum}"
    );
}

#[test]
fn tcp_decoding_never_panics_and_round_trips() {
    let decoded = Cell::new(0usize);
    let inputs = (
        0..PREFIXES.len(),
        proptest::collection::vec(any::<u8>(), 0..64),
        any::<bool>(),
    );
    runner()
        .run(&inputs, |(prefix, body, s2c)| {
            let mut input = PREFIXES[prefix].to_vec();
            input.extend(body);
            // Random bytes rarely decode; what counts is that a field decoder ran on them.
            if check_tcp(if s2c { Dir::S2C } else { Dir::C2S }, &input)? != Outcome::NoLayout {
                decoded.set(decoded.get() + 1);
            }
            Ok(())
        })
        .unwrap();
    assert_enough("reached a field decoder", decoded.get(), MIN_RANDOM_TCP);
}

#[test]
fn mutated_valid_messages_never_panic_and_round_trip() {
    let valid: [&[u8]; 4] = [
        &[
            0x21, 0x02, 0x03, 0x00, 7, 0, 0, 0, 0x01, 0xaa, 0x02, 0x00, 1, 2,
        ],
        &[
            0x21, 0x02, 0xef, 0xbe, 9, 9, 9, 8, 0x02, 0xab, 0xcd, 2, 0, 0, 0, 0xff, 0, 0,
        ],
        &[3, 5, 1, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 1, 1, 0, b'x'],
        &[2, 5, 1, 0, 0, 0, 0x40],
    ];
    let decoded = Cell::new(0usize);
    runner()
        .run(&(any::<usize>(), any::<u8>()), |(at, value)| {
            for input in valid {
                let mut input = input.to_vec();
                let index = at % input.len();
                input[index] = value;
                for dir in [Dir::S2C, Dir::C2S] {
                    if check_tcp(dir, &input)? == Outcome::Decoded {
                        decoded.set(decoded.get() + 1);
                    }
                }
            }
            Ok(())
        })
        .unwrap();
    assert_enough("decoded", decoded.get(), MIN_MUTATED_TCP);
}

#[test]
fn bit_decoders_never_panic_and_round_trip() {
    let decoded = Cell::new(0usize);
    runner()
        .run(&proptest::collection::vec(any::<u8>(), 0..96), |bytes| {
            let results = [
                check_bits(&bytes, NmtMessage::decode, NmtMessage::encode)?,
                check_bits(
                    &bytes,
                    forms_actor_c::ClientAllFormsParams::decode,
                    forms_actor_c::ClientAllFormsParams::encode,
                )?,
                check_bits(
                    &bytes,
                    mmo_player_controller_c::ClientSetRotationParams::decode,
                    mmo_player_controller_c::ClientSetRotationParams::encode,
                )?,
            ];
            decoded.set(decoded.get() + results.iter().filter(|ok| **ok).count());
            Ok(())
        })
        .unwrap();
    assert_enough("decoded", decoded.get(), MIN_BITS);
}

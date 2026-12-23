//! Untrusted input (R-PROTO-7): arbitrary bytes and bit lengths never make `decode_nmt` panic,
//! and the reader never moves past its bit length. When the bits do decode, re-encoding the
//! message gives exactly the bits that were consumed, so the decoder accepts only the canonical
//! form the encoder writes.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;

use proptest::prelude::*;
use proptest::test_runner::{RngAlgorithm, TestCaseError, TestRng, TestRunner};
use ro_bitstream::{BitReader, BitWriter};
use ro_net_ue::{decode_nmt, encode_nmt};

/// Highest index byte the strategy favours: just above the last catalog message (24), so known
/// messages, gaps and unknown indices all occur often.
const INDEX_RANGE_END: u8 = 32;

fn bit(bytes: &[u8], i: usize) -> bool {
    (bytes[i / 8] >> (i % 8)) & 1 == 1
}

/// Lengths an `FString` prefix takes in the fuzz body: small ANSI (positive) and UTF-16
/// (negative) counts, so that string parameters decode often instead of almost never.
const SMALL_LEN: std::ops::Range<i32> = -9..17;

/// A body chunk: a random byte, or a small `i32` length prefix (little-endian).
fn chunk() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        3 => any::<u8>().prop_map(|b| vec![b]),
        1 => SMALL_LEN.prop_map(|n| n.to_le_bytes().to_vec()),
    ]
}

/// An index byte (mostly near the catalog's), a body and a bit length up to past the end.
fn input() -> impl Strategy<Value = (Vec<u8>, usize)> {
    (
        prop_oneof![3 => 0..INDEX_RANGE_END, 1 => any::<u8>()],
        prop::collection::vec(chunk(), 0..64),
        any::<u16>(),
    )
        .prop_map(|(index, chunks, len)| {
            let mut bytes = vec![index];
            bytes.extend(chunks.into_iter().flatten());
            let max_bits = bytes.len() * 8 + 16;
            let bits = usize::from(len) % (max_bits + 1);
            (bytes, bits)
        })
}

/// Cases per run.
const CASES: u32 = 4096;
/// Vacuum floors (R-TEST-3): the run must reach both the error path and the re-encode path.
/// The seed is fixed, so the run is deterministic: it decodes 774 and rejects 3322 inputs.
const MIN_OK: usize = 500;
const MIN_ERR: usize = 2000;
/// Distinct message indices that must have decoded at least once: 18 of the 20 with a codec.
/// `Welcome` (three strings) and `Login` (three strings and an id) are too unlikely to decode
/// from random input; the corpus and the constructed round trip cover them.
const MIN_OK_INDICES: usize = 18;

/// Decodes one input; `Ok(Some(index))` when it decoded, `Ok(None)` when it was rejected.
fn check((bytes, bits): (Vec<u8>, usize)) -> Result<Option<u8>, TestCaseError> {
    let available = bits.min(bytes.len() * 8);
    let mut r = BitReader::new(&bytes, bits);
    let result = decode_nmt(&mut r);
    prop_assert!(
        r.position() <= available,
        "position {} > {available}",
        r.position()
    );
    let Ok(msg) = result else {
        return Ok(None);
    };
    let consumed = r.position();
    let mut w = BitWriter::new();
    encode_nmt(&msg, &mut w).unwrap();
    prop_assert_eq!(w.num_bits(), consumed, "{:?}", msg);
    let out = w.finish(false);
    let first_diff = (0..consumed).find(|&i| bit(&out, i) != bit(&bytes, i));
    prop_assert_eq!(first_diff, None, "{:?}", msg);
    Ok(Some(msg.index()))
}

#[test]
fn decode_never_panics_nor_overreads() {
    let config = ProptestConfig {
        cases: CASES,
        failure_persistence: None,
        ..ProptestConfig::default()
    };
    let mut runner =
        TestRunner::new_with_rng(config, TestRng::deterministic_rng(RngAlgorithm::ChaCha));
    let ok = Cell::new(0usize);
    let err = Cell::new(0usize);
    let indices = RefCell::new(BTreeSet::new());
    let outcome = runner.run(&input(), |case| {
        match check(case)? {
            Some(index) => {
                ok.set(ok.get() + 1);
                indices.borrow_mut().insert(index);
            }
            None => err.set(err.get() + 1),
        }
        Ok(())
    });
    if let Err(e) = outcome {
        panic!("{e}");
    }
    let indices = indices.into_inner();
    eprintln!(
        "nmt fuzz: {} decoded and re-encoded exactly ({} indices: {indices:?}), {} rejected",
        ok.get(),
        indices.len(),
        err.get()
    );
    assert!(
        ok.get() >= MIN_OK,
        "vacuum: {} decoded < {MIN_OK}",
        ok.get()
    );
    assert!(
        err.get() >= MIN_ERR,
        "vacuum: {} rejected < {MIN_ERR}",
        err.get()
    );
    assert!(
        indices.len() >= MIN_OK_INDICES,
        "vacuum: {} indices < {MIN_OK_INDICES}",
        indices.len()
    );
}

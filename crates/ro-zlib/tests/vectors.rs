//! Byte-exact comparison against the Node oracle (`tests/golden/2026-12-04/vectors/zlib.json`)
//! plus behavioural tests for `decompress` against hostile input. Format: `tools/node-vectors/README.md`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use proptest::prelude::*;
use ro_zlib::{
    ZlibError, compress_level6, decompress, decompress_with_limit, inflate_raw_with_limit,
    linked_zlib_version, self_check,
};
use serde::Deserialize;

const VECTORS_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/golden/2026-12-04/vectors/zlib.json"
);

/// Lower bound on the number of cases the oracle file must hold (vacuum guard, R-TEST-3).
const MIN_CASES: usize = 432;

#[derive(Deserialize)]
struct Case {
    name: String,
    input_hex: String,
    output_hex: String,
}

#[derive(Deserialize)]
struct Vectors {
    cases: Vec<Case>,
}

fn load() -> Vectors {
    let text = std::fs::read_to_string(VECTORS_PATH).unwrap();
    let vectors: Vectors = serde_json::from_str(&text).unwrap();
    assert!(
        vectors.cases.len() >= MIN_CASES,
        "vacuous oracle: {} cases, need at least {MIN_CASES}",
        vectors.cases.len()
    );
    vectors
}

/// A compressible but non-trivial input: a short phrase repeated with a counter.
fn sample(len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(len);
    let mut n: u32 = 0;
    while out.len() < len {
        out.extend_from_slice(b"rise online packet ");
        out.extend_from_slice(n.to_string().as_bytes());
        out.push(b'\n');
        n += 1;
    }
    out.truncate(len);
    out
}

#[test]
fn compress_matches_all_node_vectors() {
    let vectors = load();
    let failing: Vec<&str> = vectors
        .cases
        .iter()
        .filter(|case| {
            let input = hex::decode(&case.input_hex).unwrap();
            hex::encode(compress_level6(&input).unwrap()) != case.output_hex
        })
        .map(|case| case.name.as_str())
        .collect();
    let total = vectors.cases.len();
    assert!(
        failing.is_empty(),
        "byte-exact: {}/{total}; first failing: {:?}",
        total - failing.len(),
        &failing[..failing.len().min(5)]
    );
}

#[test]
fn all_node_outputs_decompress_to_their_inputs() {
    let vectors = load();
    let failing: Vec<&str> = vectors
        .cases
        .iter()
        .filter(|case| {
            let input = hex::decode(&case.input_hex).unwrap();
            let output = hex::decode(&case.output_hex).unwrap();
            decompress(&output, input.len()).ok().as_deref() != Some(input.as_slice())
        })
        .map(|case| case.name.as_str())
        .collect();
    assert!(
        failing.is_empty(),
        "{} of {} failed to inflate; first: {:?}",
        failing.len(),
        vectors.cases.len(),
        &failing[..failing.len().min(5)]
    );
}

#[test]
fn decompress_roundtrip_and_length_check() {
    let input = sample(5000);
    let packed = compress_level6(&input).unwrap();
    assert_eq!(decompress(&packed, input.len()).unwrap(), input);

    assert_eq!(
        decompress(&packed, input.len() - 1),
        Err(ZlibError::LengthMismatch {
            expected: input.len() - 1,
            actual: input.len()
        }),
        "output longer than expected_len reports expected_len + 1 (at least)"
    );
    assert_eq!(
        decompress(&packed, input.len() + 1),
        Err(ZlibError::LengthMismatch {
            expected: input.len() + 1,
            actual: input.len()
        })
    );
}

#[test]
fn too_small_expected_len_down_to_zero_is_a_length_mismatch() {
    let input = sample(3000);
    let packed = compress_level6(&input).unwrap();
    for expected in [0, 1, 4095 % input.len(), input.len() / 2] {
        assert_eq!(
            decompress(&packed, expected),
            Err(ZlibError::LengthMismatch {
                expected,
                actual: expected + 1
            }),
            "expected_len {expected}"
        );
    }
}

#[test]
fn over_long_output_stops_at_expected_len_plus_one() {
    // 4 MiB of zeros packs to a few KiB; the real length is far above expected_len, and the
    // reported `actual` is only "at least expected_len + 1" (no work proportional to the output).
    let input = vec![0u8; 4 << 20];
    let packed = compress_level6(&input).unwrap();
    for expected in [0usize, 10, 100_000] {
        assert_eq!(
            decompress(&packed, expected),
            Err(ZlibError::LengthMismatch {
                expected,
                actual: expected + 1
            }),
            "expected_len {expected}"
        );
    }
    // Exactly the real length still verifies the checksum and the end of the stream.
    assert_eq!(decompress(&packed, input.len()).unwrap(), input);
    let mut bad = packed.clone();
    let last = bad.len() - 1;
    bad[last] ^= 1;
    assert_eq!(decompress(&bad, input.len()), Err(ZlibError::Corrupt));
}

#[test]
fn empty_input_roundtrips_with_expected_len_zero() {
    let packed = compress_level6(&[]).unwrap();
    assert_eq!(decompress(&packed, 0).unwrap(), Vec::<u8>::new());
    assert_eq!(
        decompress(&packed, 1),
        Err(ZlibError::LengthMismatch {
            expected: 1,
            actual: 0
        })
    );
}

#[test]
fn highly_compressible_input_is_not_rejected_by_the_expansion_bound() {
    for len in [1usize, 1000, 1 << 20, 16 << 20] {
        let input = vec![0u8; len];
        let packed = compress_level6(&input).unwrap();
        assert_eq!(decompress(&packed, len).unwrap(), input, "len {len}");
    }
}

#[test]
fn absurd_expected_len_with_tiny_input_is_rejected_without_allocating() {
    let packed = compress_level6(b"hello").unwrap();
    for expected in [usize::MAX, usize::MAX / 2, 1 << 40, packed.len() * 1033] {
        assert!(
            matches!(
                decompress(&packed, expected),
                Err(ZlibError::ExpectedLengthImpossible { .. })
            ),
            "expected_len {expected}"
        );
    }
}

#[test]
fn expected_len_above_the_caller_limit_is_rejected_before_inflating() {
    let input = sample(5000);
    let packed = compress_level6(&input).unwrap();
    assert_eq!(
        decompress_with_limit(&packed, input.len(), input.len() - 1),
        Err(ZlibError::LimitExceeded {
            expected: input.len(),
            limit: input.len() - 1
        })
    );
    assert_eq!(
        decompress_with_limit(&packed, input.len(), input.len()).unwrap(),
        input
    );
}

#[test]
fn the_limit_is_checked_before_inflating() {
    // Garbage: inflating it would report `Corrupt`, so `LimitExceeded` shows that it was not tried.
    assert_eq!(
        decompress_with_limit(&[0xFF; 1000], 2000, 16),
        Err(ZlibError::LimitExceeded {
            expected: 2000,
            limit: 16
        })
    );
}

#[test]
fn decompress_caps_the_output_at_what_zlib_can_count() {
    assert_eq!(ro_zlib::MAX_OUTPUT_LEN, u32::MAX as usize);
}

#[test]
fn truncated_stream_is_corrupt_at_every_cut() {
    let input = sample(2000);
    let packed = compress_level6(&input).unwrap();
    for cut in 0..packed.len() {
        // With expected_len 0 the prefix either yields a first byte (too long, decoding stops
        // there) or runs out of input first; it is never accepted.
        let result = decompress(&packed[..cut], 0);
        assert!(
            matches!(
                result,
                Err(ZlibError::Corrupt) | Err(ZlibError::LengthMismatch { actual: 1, .. })
            ),
            "cut at {cut} of {}: {result:?}",
            packed.len()
        );
        // With the real length, a very short prefix is rejected earlier by the expansion bound.
        let result = decompress(&packed[..cut], input.len());
        let impossible = cut * 1032 < input.len();
        if impossible {
            assert!(
                matches!(result, Err(ZlibError::ExpectedLengthImpossible { .. })),
                "cut {cut}: {result:?}"
            );
        } else {
            assert_eq!(result, Err(ZlibError::Corrupt), "cut {cut}");
        }
    }
}

#[test]
fn flipped_checksum_byte_is_corrupt() {
    let input = sample(2000);
    let packed = compress_level6(&input).unwrap();
    for from_end in 1..=4 {
        let mut bad = packed.clone();
        let at = bad.len() - from_end;
        bad[at] ^= 0x01;
        assert_eq!(decompress(&bad, input.len()), Err(ZlibError::Corrupt));
    }
}

#[test]
fn trailing_bytes_after_the_stream_are_corrupt() {
    let input = sample(2000);
    let mut packed = compress_level6(&input).unwrap();
    packed.push(0);
    assert_eq!(decompress(&packed, input.len()), Err(ZlibError::Corrupt));
    // When the output is longer than expected_len, decoding stops early and the bytes after the
    // stream are never reached: the length mismatch is reported.
    assert_eq!(
        decompress(&packed, 10),
        Err(ZlibError::LengthMismatch {
            expected: 10,
            actual: 11
        })
    );
}

#[test]
fn preset_dictionary_request_is_corrupt() {
    // CMF 0x78, FLG 0xBB (FDICT set, header check valid), 4 byte dictionary id, empty final block.
    let stream = [0x78, 0xBB, 0, 0, 0, 1, 0x03, 0x00, 0, 0, 0, 1];
    assert_eq!(decompress(&stream, 0), Err(ZlibError::Corrupt));
}

#[test]
fn garbage_and_empty_input_are_corrupt() {
    assert_eq!(decompress(&[], 0), Err(ZlibError::Corrupt));
    assert_eq!(decompress(&[0xFF; 32], 10), Err(ZlibError::Corrupt));
}

#[test]
fn linked_version_is_stock_1_x() {
    let version = linked_zlib_version();
    assert!(version.starts_with("1."), "{version}");
    assert!(!version.contains("ng"), "{version}");
}

/// The exact zlib that was compared against the oracle's 1.3.1 (see `Cargo.toml`); a change of
/// the bundled zlib must be noticed here.
#[test]
fn linked_version_is_the_compared_one() {
    assert_eq!(linked_zlib_version(), "1.4");
}

#[test]
fn self_check_passes() {
    self_check().unwrap();
}

/// The raw DEFLATE data of a zlib stream: without its 2-byte header and its 4-byte Adler-32.
fn raw_deflate(input: &[u8]) -> Vec<u8> {
    let packed = compress_level6(input).unwrap();
    packed[2..packed.len() - 4].to_vec()
}

#[test]
fn raw_deflate_inflates_to_the_exact_length() {
    let input = sample(70_000);
    let raw = raw_deflate(&input);
    assert!(
        raw.len() < input.len(),
        "vacuum guard: the sample compresses"
    );
    assert_eq!(
        inflate_raw_with_limit(&raw, input.len(), input.len()).unwrap(),
        input
    );
    assert_eq!(
        inflate_raw_with_limit(&raw, input.len() - 1, input.len()),
        Err(ZlibError::LengthMismatch {
            expected: input.len() - 1,
            actual: input.len()
        })
    );
    assert_eq!(
        inflate_raw_with_limit(&raw, input.len() + 1, input.len() + 1),
        Err(ZlibError::LengthMismatch {
            expected: input.len() + 1,
            actual: input.len()
        })
    );
}

#[test]
fn raw_deflate_refuses_trailing_bytes_truncation_and_the_zlib_framing() {
    let input = sample(5000);
    let raw = raw_deflate(&input);
    let mut trailing = raw.clone();
    trailing.push(0);
    assert_eq!(
        inflate_raw_with_limit(&trailing, input.len(), input.len()),
        Err(ZlibError::Corrupt)
    );
    assert_eq!(
        inflate_raw_with_limit(&raw[..raw.len() - 1], input.len(), input.len()),
        Err(ZlibError::Corrupt)
    );
    let zlib = compress_level6(&input).unwrap();
    assert!(inflate_raw_with_limit(&zlib, input.len(), input.len()).is_err());
    // The zlib reader refuses the raw data in turn.
    assert!(decompress(&raw, input.len()).is_err());
}

#[test]
fn raw_deflate_checks_its_bounds_before_inflating() {
    let raw = raw_deflate(&sample(100));
    assert_eq!(
        inflate_raw_with_limit(&raw, 100, 99),
        Err(ZlibError::LimitExceeded {
            expected: 100,
            limit: 99
        })
    );
    let impossible = raw.len() * 1032 + 1;
    assert_eq!(
        inflate_raw_with_limit(&raw, impossible, usize::MAX),
        Err(ZlibError::ExpectedLengthImpossible {
            expected: impossible,
            max_possible: raw.len() * 1032
        })
    );
}

/// A stored block (RFC 1951 section 3.2.4: BFINAL 1, BTYPE 00, LEN, NLEN, the bytes) inflates as it is.
#[test]
fn a_stored_raw_block_inflates() {
    let data = b"ROZH stored";
    let len = u16::try_from(data.len()).unwrap();
    let mut raw = vec![0x01];
    raw.extend_from_slice(&len.to_le_bytes());
    raw.extend_from_slice(&(!len).to_le_bytes());
    raw.extend_from_slice(data);
    assert_eq!(
        inflate_raw_with_limit(&raw, data.len(), data.len()).unwrap(),
        data
    );
}

proptest! {
    #[test]
    fn decompress_never_panics_on_arbitrary_bytes(
        bytes in proptest::collection::vec(any::<u8>(), 0..512),
        expected in any::<usize>(),
    ) {
        let _ = decompress(&bytes, expected);
    }

    #[test]
    fn compress_then_decompress_roundtrips(
        bytes in proptest::collection::vec(any::<u8>(), 0..4096),
    ) {
        let packed = compress_level6(&bytes).unwrap();
        prop_assert_eq!(decompress(&packed, bytes.len()).unwrap(), bytes);
    }

    #[test]
    fn raw_inflate_never_panics_on_arbitrary_bytes(
        bytes in proptest::collection::vec(any::<u8>(), 0..512),
        expected in 0usize..1 << 20,
    ) {
        let _ = inflate_raw_with_limit(&bytes, expected, 1 << 20);
    }

    #[test]
    fn mutated_stream_never_panics(
        bytes in proptest::collection::vec(any::<u8>(), 1..1024),
        at in any::<usize>(),
        flip in 1u8..=255,
    ) {
        let mut packed = compress_level6(&bytes).unwrap();
        let index = at % packed.len();
        packed[index] ^= flip;
        let _ = decompress(&packed, bytes.len());
    }
}

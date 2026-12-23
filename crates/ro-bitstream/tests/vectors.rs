//! Byte-exact comparison against the Node oracle (`tests/golden/2026-12-04/vectors/bitstream.json`)
//! plus the behavioural tests of the brief. Format: `tools/node-vectors/README.md`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;

use ro_bitstream::{BitError, BitReader, BitWriter, FName};
use serde::Deserialize;
use serde_json::Value;

const VECTORS_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/golden/2026-12-04/vectors/bitstream.json"
);

/// Writer case groups (name prefix) and the number of cases the file promises.
const WRITER_GROUPS: &[(&str, usize)] = &[
    ("bit", 4),
    ("bits", 62),
    ("bytes", 6),
    ("u16le", 14),
    ("u32le", 14),
    ("f64le", 50),
    ("int_packed", 24),
    ("net_guid", 22),
    ("fvector_f64", 8),
    ("frotator_f64", 4),
    ("raw_bits", 12),
    ("length", 16),
    ("mixed", 7),
    ("random", 240),
];
const WRITER_TOTAL: usize = 483;

/// Reader case groups (`op`) and the number of cases the file promises.
const READER_GROUPS: &[(&str, usize)] = &[
    ("int_wrapped", 69),
    ("int_packed", 23),
    ("fstring", 25),
    ("fname", 18),
];
const READER_TOTAL: usize = 135;

/// Deliberate divergences: Node truncates `read_int_packed` modulo 2^32 and reads up to 10 bytes,
/// the Rust reader is strict (at most 5 bytes, value must fit in u32) and answers `ValueTooLarge`.
const STRICT_INT_PACKED_DIVERGENCES: &[&str] = &[
    "int_packed/high_bits_truncated_mod_2_32",
    "int_packed/ten_byte_cap",
];

/// Reader vectors whose Node run set the sticky error flag, with the Rust error they must give.
const EXPECTED_ERRORS: &[(&str, BitError)] = &[
    ("int_wrapped/past_end_sets_error", overrun_marker()),
    ("int_packed/truncated_input", overrun_marker()),
    ("fstring/ansi/over_limit_default", BitError::ValueTooLarge),
    ("fstring/utf16/over_limit_default", BitError::ValueTooLarge),
    (
        "fstring/ansi/custom_limit_exceeded",
        BitError::ValueTooLarge,
    ),
    ("fstring/utf16/savenum_int32_min", BitError::ValueTooLarge),
    ("fstring/ansi/truncated_body", overrun_marker()),
    ("fname/truncated_after_flag", overrun_marker()),
];

/// Overrun payloads depend on the stream, so the table only fixes the variant.
const fn overrun_marker() -> BitError {
    BitError::Overrun {
        wanted: 0,
        remaining: 0,
    }
}

#[derive(Deserialize)]
struct Vectors {
    cases: Vec<WriterCase>,
    reader_cases: Vec<ReaderCase>,
}

#[derive(Deserialize)]
struct Op {
    op: String,
    args: Vec<Value>,
}

#[derive(Deserialize)]
struct WriterCase {
    name: String,
    ops: Vec<Op>,
    finish_termination: bool,
    hex: String,
    num_bits: usize,
}

#[derive(Deserialize)]
struct ReaderCase {
    name: String,
    op: String,
    args: Vec<Value>,
    start_bit: usize,
    hex: String,
    num_bits: usize,
    value: Value,
    bits_consumed: usize,
    error: bool,
}

fn load() -> Vectors {
    let text = std::fs::read_to_string(VECTORS_PATH).expect("vector file must exist");
    serde_json::from_str(&text).expect("vector file must parse")
}

fn arg_u64(args: &[Value], index: usize) -> u64 {
    args.get(index)
        .and_then(Value::as_u64)
        .unwrap_or_else(|| panic!("argument {index} must be an unsigned integer: {args:?}"))
}

fn arg_u32(args: &[Value], index: usize) -> u32 {
    u32::try_from(arg_u64(args, index)).expect("argument fits u32")
}

fn arg_str(args: &[Value], index: usize) -> &str {
    args.get(index)
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("argument {index} must be a string: {args:?}"))
}

/// Doubles are 16 hex digits of the little-endian bytes.
fn arg_f64(args: &[Value], index: usize) -> f64 {
    let bytes: [u8; 8] = hex::decode(arg_str(args, index))
        .expect("f64 hex")
        .try_into()
        .expect("8 bytes");
    f64::from_le_bytes(bytes)
}

fn apply(writer: &mut BitWriter, op: &Op) {
    let a = &op.args;
    match op.op.as_str() {
        "bit" => writer.write_bit(arg_u64(a, 0) != 0),
        "bits" => writer.write_bits(arg_u64(a, 0), arg_u32(a, 1)),
        "bytes" => writer.write_bytes(&hex::decode(arg_str(a, 0)).expect("hex")),
        "u16le" => writer.write_u16_le(u16::try_from(arg_u64(a, 0)).expect("u16")),
        "u32le" => writer.write_u32_le(arg_u32(a, 0)),
        "f64le" => writer.write_f64_le(arg_f64(a, 0)),
        "int_packed" => writer.write_int_packed(arg_u32(a, 0)),
        "net_guid" => writer.write_net_guid(arg_str(a, 0).parse().expect("u64 decimal")),
        "fvector_f64" => writer.write_fvector_f64(arg_f64(a, 0), arg_f64(a, 1), arg_f64(a, 2)),
        "frotator_f64" => writer.write_frotator_f64(arg_f64(a, 0), arg_f64(a, 1), arg_f64(a, 2)),
        "raw_bits" => writer
            .write_raw_bits(
                &hex::decode(arg_str(a, 0)).expect("hex"),
                usize::try_from(arg_u64(a, 1)).expect("usize"),
            )
            .expect("vector raw_bits slice is long enough"),
        other => panic!("unknown writer op {other:?}"),
    }
}

fn group_of(name: &str) -> &str {
    name.split('/').next().unwrap_or(name)
}

#[test]
fn writer_matches_node_vectors() {
    let v = load();
    let mut per_group: BTreeMap<String, usize> = BTreeMap::new();
    for case in &v.cases {
        let mut writer = BitWriter::new();
        for op in &case.ops {
            apply(&mut writer, op);
        }
        assert_eq!(
            writer.num_bits(),
            case.num_bits,
            "num_bits of {}",
            case.name
        );
        let out = writer.finish(case.finish_termination);
        assert_eq!(hex::encode(&out), case.hex, "hex of {}", case.name);
        *per_group
            .entry(group_of(&case.name).to_owned())
            .or_default() += 1;
    }
    // Vacuum guard (R-TEST-3): every group has at least the promised number of cases.
    assert!(v.cases.len() >= WRITER_TOTAL, "vacuum: {}", v.cases.len());
    for (group, promised) in WRITER_GROUPS {
        let seen = per_group.get(*group).copied().unwrap_or(0);
        assert!(
            seen >= *promised,
            "vacuum: group {group} has {seen} < {promised}"
        );
    }
    let known: usize = WRITER_GROUPS.iter().map(|(_, n)| n).sum();
    assert_eq!(known, WRITER_TOTAL, "group table must cover the file");
}

fn skip_bits(reader: &mut BitReader<'_>, mut count: usize) {
    while count > 0 {
        let step = count.min(64);
        reader
            .read_bits(u32::try_from(step).expect("step <= 64"))
            .expect("prefix is inside the stream");
        count -= step;
    }
}

fn same_variant(a: &BitError, b: &BitError) -> bool {
    std::mem::discriminant(a) == std::mem::discriminant(b)
}

/// The decoded value of a reader case in the JSON shape of the vector file.
fn run_reader_op(reader: &mut BitReader<'_>, case: &ReaderCase) -> Result<Value, BitError> {
    match case.op.as_str() {
        "int_wrapped" => reader
            .read_int_wrapped(arg_u32(&case.args, 0))
            .map(Value::from),
        "int_packed" => reader.read_int_packed().map(Value::from),
        "fstring" => {
            let limit = if case.args.is_empty() {
                2048
            } else {
                usize::try_from(arg_u64(&case.args, 0)).expect("usize")
            };
            reader.read_fstring(limit).map(Value::from)
        }
        "fname" => reader.read_fname().map(|name| match name {
            FName::Hardcoded(index) => serde_json::json!({ "hardcoded": true, "index": index }),
            FName::Text { name, number } => {
                serde_json::json!({ "hardcoded": false, "name": name, "number": number })
            }
        }),
        other => panic!("unknown reader op {other:?}"),
    }
}

#[test]
fn reader_matches_node_vectors() {
    let v = load();
    let mut per_group: BTreeMap<String, usize> = BTreeMap::new();
    let mut errors_met = 0usize;
    let mut divergences_met = 0usize;
    for case in &v.reader_cases {
        let bytes = hex::decode(&case.hex).expect("hex");
        let mut reader = BitReader::from_terminated(&bytes).expect("terminated stream");
        assert_eq!(
            reader.remaining(),
            case.num_bits,
            "derived length of {}",
            case.name
        );
        skip_bits(&mut reader, case.start_bit);
        assert_eq!(reader.position(), case.start_bit, "prefix of {}", case.name);
        let result = run_reader_op(&mut reader, case);
        *per_group.entry(case.op.clone()).or_default() += 1;

        if STRICT_INT_PACKED_DIVERGENCES.contains(&case.name.as_str()) {
            assert!(
                matches!(result, Err(BitError::ValueTooLarge)),
                "{} must be ValueTooLarge, got {result:?}",
                case.name
            );
            divergences_met += 1;
            continue;
        }
        if case.error {
            let expected = EXPECTED_ERRORS
                .iter()
                .find(|(name, _)| *name == case.name)
                .unwrap_or_else(|| panic!("error vector {} has no expected variant", case.name));
            let err = result.expect_err(&case.name);
            assert!(
                same_variant(&err, &expected.1),
                "{}: expected {:?}, got {err:?}",
                case.name,
                expected.1
            );
            errors_met += 1;
            continue;
        }
        let value = result.unwrap_or_else(|e| panic!("{}: unexpected error {e:?}", case.name));
        assert_eq!(value, case.value, "value of {}", case.name);
        assert_eq!(
            reader.position() - case.start_bit,
            case.bits_consumed,
            "bits_consumed of {}",
            case.name
        );
    }
    assert_eq!(
        divergences_met,
        STRICT_INT_PACKED_DIVERGENCES.len(),
        "divergences met"
    );
    assert_eq!(errors_met, EXPECTED_ERRORS.len(), "error vectors met");
    assert!(
        v.reader_cases.len() >= READER_TOTAL,
        "vacuum: {}",
        v.reader_cases.len()
    );
    for (group, promised) in READER_GROUPS {
        let seen = per_group.get(*group).copied().unwrap_or(0);
        assert!(
            seen >= *promised,
            "vacuum: group {group} has {seen} < {promised}"
        );
    }
    let known: usize = READER_GROUPS.iter().map(|(_, n)| n).sum();
    assert_eq!(known, READER_TOTAL, "group table must cover the file");
}

#[test]
fn finish_with_termination_never_ends_in_zero_byte() {
    for n in [0usize, 7, 8, 15, 16, 64, 8191, 8192] {
        let mut w = BitWriter::new();
        for _ in 0..n {
            w.write_bit(false);
        }
        let out = w.finish(true);
        assert_ne!(*out.last().unwrap(), 0, "n={n}");
    }
}

#[test]
fn finish_without_termination_adds_no_byte_when_aligned() {
    let mut w = BitWriter::new();
    w.write_bits(0xAB, 8);
    assert_eq!(w.finish(false), vec![0xAB]);
    assert!(BitWriter::new().finish(false).is_empty());
}

#[test]
fn reader_overrun_is_error_not_panic() {
    let b = [0xFFu8];
    let mut r = BitReader::new(&b, 8);
    assert!(matches!(
        r.read_bits(9),
        Err(BitError::Overrun {
            wanted: 9,
            remaining: 8
        })
    ));
    assert_eq!(r.position(), 0, "a failed primitive read does not advance");
}

#[test]
fn reader_length_is_capped_at_the_buffer() {
    let b = [0xFFu8];
    let r = BitReader::new(&b, usize::MAX);
    assert_eq!(r.remaining(), 8);
}

#[test]
fn from_terminated_rejects_empty_and_zero_last_byte() {
    assert!(matches!(
        BitReader::from_terminated(&[]),
        Err(BitError::MissingTerminationBit)
    ));
    assert!(matches!(
        BitReader::from_terminated(&[0x01, 0x00]),
        Err(BitError::MissingTerminationBit)
    ));
    assert_eq!(BitReader::from_terminated(&[0x80]).unwrap().remaining(), 7);
    assert_eq!(
        BitReader::from_terminated(&[0xFF, 0x01])
            .unwrap()
            .remaining(),
        8
    );
}

#[test]
fn read_bits_rejects_more_than_64_bits() {
    let b = [0xFFu8; 16];
    let mut r = BitReader::new(&b, 128);
    assert!(matches!(
        r.read_bits(65),
        Err(BitError::InvalidBitCount { requested: 65 })
    ));
    assert_eq!(r.read_bits(64).unwrap(), u64::MAX);
}

#[test]
fn write_bits_masks_value_to_n_bits() {
    let mut w = BitWriter::new();
    w.write_bits(0xFF, 3);
    w.write_bits(0, 5);
    assert_eq!(w.num_bits(), 8);
    assert_eq!(w.finish(false), vec![0x07]);
}

#[test]
fn int_wrapped_saturates_and_tiny_max_writes_nothing() {
    let mut w = BitWriter::new();
    w.write_int_wrapped(1000, 5);
    let mut expected = BitWriter::new();
    expected.write_int_wrapped(4, 5);
    assert_eq!(w.num_bits(), expected.num_bits());
    assert_eq!(w.finish(true), expected.finish(true));
    for max in [0u32, 1] {
        let mut w = BitWriter::new();
        w.write_int_wrapped(9, max);
        assert_eq!(w.num_bits(), 0);
    }
}

#[test]
fn raw_bits_with_too_short_slice_fails_without_writing() {
    let mut w = BitWriter::new();
    w.write_bit(true);
    let err = w.write_raw_bits(&[0xFF], 9).unwrap_err();
    assert!(matches!(
        err,
        BitError::Overrun {
            wanted: 9,
            remaining: 8
        }
    ));
    assert_eq!(w.num_bits(), 1);
}

#[test]
fn net_guid_uses_up_to_ten_bytes_and_rejects_oversized_values() {
    let mut w = BitWriter::new();
    w.write_net_guid(u64::MAX);
    assert_eq!(w.num_bits(), 80);
    let out = w.finish(true);
    let mut r = BitReader::from_terminated(&out).unwrap();
    assert_eq!(r.read_net_guid().unwrap(), u64::MAX);
    // Tenth group carries 2 data bits: more than the one bit that fits in u64.
    let mut bad = vec![0xFFu8; 9];
    bad.push(0x04);
    let mut r = BitReader::new(&bad, 80);
    assert!(matches!(r.read_net_guid(), Err(BitError::ValueTooLarge)));
}

#[test]
fn fstring_limits_are_checked_before_allocation() {
    // Length 0x7FFFFFFF with a 1-byte body: must fail on the limit, not allocate 2 GiB.
    let bytes = [0xFF, 0xFF, 0xFF, 0x7F, 0x01];
    let mut r = BitReader::new(&bytes, 40);
    assert!(matches!(r.read_fstring(2048), Err(BitError::ValueTooLarge)));
    // Within the limit but longer than the stream: Overrun, still without a large allocation.
    let mut r = BitReader::new(&bytes, 40);
    assert!(matches!(
        r.read_fstring(usize::MAX),
        Err(BitError::Overrun { .. })
    ));
}

#[test]
fn fstring_rejects_lone_surrogates_and_accepts_missing_nul() {
    // -1 code unit: 0xD800 alone.
    let bytes = [0xFF, 0xFF, 0xFF, 0xFF, 0x00, 0xD8];
    let mut r = BitReader::new(&bytes, 48);
    assert!(matches!(r.read_fstring(16), Err(BitError::InvalidString)));
    // ANSI "ab" without a terminating NUL.
    let bytes = [0x02, 0, 0, 0, b'a', b'b'];
    let mut r = BitReader::new(&bytes, 48);
    assert_eq!(r.read_fstring(16).unwrap(), "ab");
}

#[test]
fn fstring_writer_picks_ansi_or_utf16() {
    let mut w = BitWriter::new();
    w.write_fstring("").unwrap();
    assert_eq!(w.finish(false), vec![0, 0, 0, 0]);
    let mut w = BitWriter::new();
    w.write_fstring("Hi").unwrap();
    assert_eq!(w.finish(false), vec![3, 0, 0, 0, b'H', b'i', 0]);
    let mut w = BitWriter::new();
    w.write_fstring("é").unwrap();
    assert_eq!(
        w.finish(false),
        vec![0xFE, 0xFF, 0xFF, 0xFF, 0xE9, 0x00, 0x00, 0x00]
    );
}

#[test]
fn append_concatenates_at_bit_level() {
    let mut a = BitWriter::new();
    a.write_bits(0b101, 3);
    let mut b = BitWriter::new();
    b.write_bits(0xAB, 8);
    a.append(&b);
    let mut expected = BitWriter::new();
    expected.write_bits(0b101, 3);
    expected.write_bits(0xAB, 8);
    assert_eq!(a.num_bits(), 11);
    assert_eq!(a.finish(true), expected.finish(true));
}

#[test]
fn int_packed_is_strict_about_five_bytes() {
    let mut w = BitWriter::new();
    w.write_int_packed(u32::MAX);
    assert_eq!(w.num_bits(), 40);
    let out = w.finish(true);
    assert_eq!(
        BitReader::from_terminated(&out)
            .unwrap()
            .read_int_packed()
            .unwrap(),
        u32::MAX
    );
    // Fifth byte still has the "more" flag set.
    let bad = [0x01u8, 0x01, 0x01, 0x01, 0x01, 0x00];
    let mut r = BitReader::new(&bad, 48);
    assert!(matches!(r.read_int_packed(), Err(BitError::ValueTooLarge)));
}

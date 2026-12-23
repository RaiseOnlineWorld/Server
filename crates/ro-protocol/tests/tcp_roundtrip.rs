//! Golden round trip (R-PROTO-8, R-TEST-3, R-TEST-4): every captured TCP payload of the sanitized
//! fixture `tests/golden/2026-12-04/tcp-frames.jsonl` decodes with `decode_tcp` and re-encodes to
//! exactly the same bytes. No tolerance: a difference is fixed in the catalog or the generator,
//! never in the fixture.
//!
//! Frames whose opcode/sub-opcode has no layout in the catalog are not failures; they are counted
//! and printed for the gap list (Task 21). Their number is bounded exactly by
//! [`EXPECTED_NO_LAYOUT`], so a catalog regression cannot hide behind the `min_samples` floor of
//! the vacuum guard, which still requires `min_samples` exact round trips.
//!
//! zlib: the 65 s2c 0x04 frames of this fixture were inflated, sanitized and recompressed with
//! stock zlib level 6 by the Task 16 sanitizer (`fixtures.toml`, `zlib_frames_reencoded`). Their
//! byte-exact round trip therefore proves that the codec is consistent with level 6, not that it
//! matches the official server's original compressed bytes. Byte-exactness with stock zlib
//! `compress2` level 6, which the official server uses, is covered by ro-zlib: its self-check
//! vector (`crates/ro-zlib/src/self_check_vector.rs`) and the oracle vectors of
//! `tests/golden/2026-12-04/vectors/zlib.json`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;

use ro_pcap::{assert_non_vacuous, load_fixture};
use ro_protocol::{DecodeError, Dir, decode_tcp};
use serde_json::{Value, json};

/// (opcode, sub-opcode, direction) of a frame without layout, as in `DecodeError::UnknownLayout`.
type LayoutKey = (u8, Option<u8>, Dir);

/// Frames of this fixture that are expected to have no layout, with their exact counts, keyed by
/// (opcode, sub-opcode, direction). Empty: the fixture writer already excluded the frames without
/// a layout (`fixtures.toml`, `[tcp-frames.excluded]`). An entry is added only together with its
/// gap-list item (Task 21).
const EXPECTED_NO_LAYOUT: &[(LayoutKey, usize)] = &[];

fn field<'a>(record: &'a Value, name: &str) -> Result<&'a str, String> {
    record
        .get(name)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("record has no string `{name}`"))
}

fn dir(record: &Value) -> Result<Dir, String> {
    match field(record, "dir")? {
        "c2s" => Ok(Dir::C2S),
        "s2c" => Ok(Dir::S2C),
        other => Err(format!("unknown direction `{other}`")),
    }
}

fn unhex(record: &Value) -> Result<Vec<u8>, String> {
    hex::decode(field(record, "payload_hex")?).map_err(|e| format!("payload_hex: {e}"))
}

#[test]
fn every_pcap_tcp_payload_roundtrips_byte_exact() {
    let fx = load_fixture("2026-12-04", "tcp-frames");
    let mut ok = 0usize;
    let mut fails: Vec<Value> = Vec::new();
    let mut no_layout: BTreeMap<LayoutKey, usize> = BTreeMap::new();

    for r in &fx.records {
        let source_ref = r.get("source_ref").cloned().unwrap_or(Value::Null);
        let (direction, payload) = match dir(r).and_then(|d| unhex(r).map(|p| (d, p))) {
            Ok(v) => v,
            Err(err) => {
                fails.push(json!({ "ref": source_ref, "err": err }));
                continue;
            }
        };
        match decode_tcp(direction, &payload) {
            Ok(message) => {
                let mut out = Vec::new();
                match message.encode(&mut out) {
                    Ok(()) if out == payload => ok += 1,
                    Ok(()) => fails.push(json!({
                        "ref": source_ref,
                        "err": "re-encoded bytes differ",
                        "expected": hex::encode(&payload),
                        "actual": hex::encode(&out),
                    })),
                    Err(e) => {
                        fails.push(json!({ "ref": source_ref, "err": format!("encode: {e}") }))
                    }
                }
            }
            Err(DecodeError::UnknownLayout { opcode, sub, dir }) => {
                *no_layout.entry((opcode, sub, dir)).or_insert(0) += 1;
            }
            Err(e) => fails.push(json!({ "ref": source_ref, "err": format!("decode: {e}") })),
        }
    }

    eprintln!(
        "tcp round trip: {ok} byte-exact of {} records, {} failures, {} without layout",
        fx.records.len(),
        fails.len(),
        no_layout.values().sum::<usize>()
    );
    eprintln!("frames without layout (to the gap list): {no_layout:?}");
    assert!(
        fails.is_empty(),
        "{} failures: {:#?}",
        fails.len(),
        &fails[..fails.len().min(20)]
    );
    let expected_no_layout: BTreeMap<LayoutKey, usize> =
        EXPECTED_NO_LAYOUT.iter().copied().collect();
    assert_eq!(
        no_layout, expected_no_layout,
        "frames without layout differ from the expected list"
    );
    // ok >= min_samples (948) of fixtures.toml.
    assert_non_vacuous(ok, &fx);
}

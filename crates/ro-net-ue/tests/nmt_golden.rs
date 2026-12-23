//! Golden round trip of the control channel (R-PROTO-8, R-TEST-3, R-TEST-4): every captured NMT
//! message of the sanitized fixture `tests/golden/2026-12-04/nmt.jsonl` decodes with
//! [`decode_nmt`], consuming exactly its `bits`, carries the catalog name of the record, and
//! re-encodes with [`encode_nmt`] to exactly the same bits. No tolerance: a difference is fixed in
//! the catalog or the generator, never in the fixture.
//!
//! The fixture has `min_samples = records = 29`, so every record must round trip; a message
//! without layout or codec is a failure here, not a gap to count.
//!
//! The malformed-input part (R-PROTO-8, R-PROTO-7) cuts every corpus message short at every bit
//! and requires an error, never a panic or a message.
//!
//! Failure output names the record by `source_ref` and the first differing bit; it never prints
//! the payload, which carries (sanitized) login options.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ro_bitstream::{BitReader, BitWriter};
use ro_net_ue::{NmtError, decode_nmt, encode_nmt};
use ro_pcap::{assert_non_vacuous, load_fixture};
use ro_protocol::DecodeError;
use ro_protocol::nmt::{MESSAGES, NmtMessage};
use serde_json::Value;

/// One corpus record: catalog name, index byte, bit length and the bytes holding the bits.
struct Record {
    source_ref: String,
    name: String,
    index: u8,
    bits: usize,
    bytes: Vec<u8>,
}

fn parse(record: &Value) -> Result<Record, String> {
    let text = |name: &str| {
        record
            .get(name)
            .and_then(Value::as_str)
            .ok_or_else(|| format!("record has no string `{name}`"))
    };
    let number = |name: &str| {
        record
            .get(name)
            .and_then(Value::as_u64)
            .ok_or_else(|| format!("record has no number `{name}`"))
    };
    let index = u8::try_from(number("index")?).map_err(|e| format!("index: {e}"))?;
    let bits = usize::try_from(number("bits")?).map_err(|e| format!("bits: {e}"))?;
    let bytes = hex::decode(text("hex")?).map_err(|e| format!("hex: {e}"))?;
    if bits > bytes.len() * 8 {
        return Err(format!("{bits} bits but only {} bytes", bytes.len()));
    }
    Ok(Record {
        source_ref: text("source_ref")?.to_owned(),
        name: text("name")?.to_owned(),
        index,
        bits,
        bytes,
    })
}

fn bit(bytes: &[u8], i: usize) -> bool {
    (bytes[i / 8] >> (i % 8)) & 1 == 1
}

fn catalog_name(msg: &NmtMessage) -> Option<&'static str> {
    MESSAGES
        .iter()
        .find(|info| info.index == msg.index())
        .map(|info| info.name)
}

/// Decodes and re-encodes one record; `Err` describes the first mismatch.
fn roundtrip(rec: &Record) -> Result<(), String> {
    let mut r = BitReader::new(&rec.bytes, rec.bits);
    let msg = decode_nmt(&mut r).map_err(|e| format!("decode: {e}"))?;
    if r.position() != rec.bits {
        return Err(format!(
            "decode consumed {} of {} bits",
            r.position(),
            rec.bits
        ));
    }
    if msg.index() != rec.index {
        return Err(format!("index {} != {}", msg.index(), rec.index));
    }
    match catalog_name(&msg) {
        Some(name) if name == rec.name => {}
        other => return Err(format!("name {other:?} != {}", rec.name)),
    }
    let mut w = BitWriter::new();
    encode_nmt(&msg, &mut w).map_err(|e| format!("encode: {e}"))?;
    if w.num_bits() != rec.bits {
        return Err(format!(
            "encoded {} bits, expected {}",
            w.num_bits(),
            rec.bits
        ));
    }
    let out = w.finish(false);
    match (0..rec.bits).find(|&i| bit(&out, i) != bit(&rec.bytes, i)) {
        Some(i) => Err(format!("re-encoded bits differ from bit {i}")),
        None => Ok(()),
    }
}

#[test]
fn every_pcap_nmt_message_roundtrips_bit_exact() {
    let fx = load_fixture("2026-12-04", "nmt");
    let mut ok = 0usize;
    let mut fails: Vec<String> = Vec::new();

    for value in &fx.records {
        let source_ref = value
            .get("source_ref")
            .and_then(Value::as_str)
            .unwrap_or("?")
            .to_owned();
        match parse(value).and_then(|rec| roundtrip(&rec)) {
            Ok(()) => ok += 1,
            Err(err) => fails.push(format!("{source_ref}: {err}")),
        }
    }

    eprintln!(
        "nmt round trip: {ok} bit-exact of {} records, {} failures",
        fx.records.len(),
        fails.len()
    );
    assert!(fails.is_empty(), "{} failures: {fails:#?}", fails.len());
    // ok >= min_samples (29) of fixtures.toml.
    assert_non_vacuous(ok, &fx);
}

#[test]
fn every_truncated_pcap_nmt_message_is_an_error() {
    let fx = load_fixture("2026-12-04", "nmt");
    let mut checked = 0usize;
    let mut fails: Vec<String> = Vec::new();

    // Assumption: no strict prefix of a corpus message is itself a complete message. It holds
    // because every captured message has parameters after its index byte except `Join`, whose
    // only strict prefixes are shorter than the index byte, and every parameter is fixed-size or
    // length-prefixed, so the decoder needs all `bits` bits. If a message ever ends in an
    // optional or open-ended part, this test must expect `Ok` for the cut where it ends.
    for value in &fx.records {
        let rec = parse(value).unwrap();
        for cut in 0..rec.bits {
            let mut r = BitReader::new(&rec.bytes, cut);
            match decode_nmt(&mut r) {
                Err(NmtError::Decode(_)) => checked += 1,
                other => fails.push(format!(
                    "{}: cut at bit {cut} of {}: {:?}",
                    rec.source_ref,
                    rec.bits,
                    other.map(|m| m.index())
                )),
            }
        }
    }

    eprintln!(
        "nmt truncation: {checked} cuts rejected, {} failures",
        fails.len()
    );
    assert!(
        fails.is_empty(),
        "{} failures: {:#?}",
        fails.len(),
        &fails[..fails.len().min(20)]
    );
    // Every record has at least one bit, so at least one cut each.
    assert_non_vacuous(checked, &fx);
}

/// Messages of the catalog (`catalog/udp/nmt.toml`), with and without codec.
const CATALOG_LEN: usize = 21;
/// Indices of catalog messages without codec: `DestructionInfo` (opaque `FActorDestructionInfo`).
const CODECLESS: &[u8] = &[22];
/// Indices whose message has no parameters, so the index byte alone is a whole message:
/// `Join` and `EncryptionAck`.
const WITHOUT_PARAMS: &[u8] = &[9, 21];

#[test]
fn unknown_and_codecless_indices_are_errors() {
    assert_eq!(MESSAGES.len(), CATALOG_LEN, "catalog length");
    let codecless: Vec<u8> = MESSAGES
        .iter()
        .filter(|info| !info.has_codec)
        .map(|info| info.index)
        .collect();
    assert_eq!(codecless, CODECLESS, "messages without codec");

    let (mut unknown, mut no_codec, mut whole, mut short) = (0usize, 0usize, Vec::new(), 0usize);
    for index in 0..=u8::MAX {
        let bytes = [index];
        let mut r = BitReader::new(&bytes, 8);
        let result = decode_nmt(&mut r);
        match MESSAGES.iter().find(|info| info.index == index) {
            None => {
                assert_eq!(
                    result,
                    Err(NmtError::Decode(DecodeError::UnknownNmt { index })),
                    "index {index}"
                );
                unknown += 1;
            }
            Some(info) if !info.has_codec => {
                assert_eq!(
                    result,
                    Err(NmtError::Decode(DecodeError::NmtNoCodec { index })),
                    "index {index}"
                );
                no_codec += 1;
            }
            // A known message with a codec: the index byte alone is either the whole message (no
            // parameters) or too short, never an unknown or codecless index.
            Some(info) => match result {
                Ok(msg) => {
                    assert_eq!(msg.index(), index, "{}", info.name);
                    assert_eq!(r.remaining(), 0, "{}", info.name);
                    whole.push(index);
                }
                Err(NmtError::Decode(
                    DecodeError::UnknownNmt { .. } | DecodeError::NmtNoCodec { .. },
                )) => panic!("{} ({index}) reported as unknown or codecless", info.name),
                Err(NmtError::Decode(_)) => short += 1,
                Err(e) => panic!("{} ({index}): {e}", info.name),
            },
        }
    }
    assert_eq!(unknown, 256 - CATALOG_LEN, "unknown indices");
    assert_eq!(no_codec, CODECLESS.len(), "codecless indices");
    assert_eq!(
        whole, WITHOUT_PARAMS,
        "messages complete without parameters"
    );
    assert_eq!(
        short,
        CATALOG_LEN - CODECLESS.len() - WITHOUT_PARAMS.len(),
        "messages too short as one byte"
    );
}

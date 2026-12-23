//! `load_fixture` and `assert_non_vacuous`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ro_pcap::{Fixture, FixtureError, assert_non_vacuous, load_fixture, load_fixture_from};
use std::path::Path;

fn fx_with_min(min: usize) -> Fixture {
    Fixture {
        records: vec![],
        min_samples: min,
    }
}

fn write_build(root: &Path, files: &[(&str, &str)]) {
    let dir = root.join("2026-12-04");
    std::fs::create_dir_all(&dir).unwrap();
    for (name, text) in files {
        std::fs::write(dir.join(name), text).unwrap();
    }
}

#[test]
#[should_panic(expected = "vacuum: 10 < 948")]
fn too_few_compared_samples_panics_with_the_documented_message() {
    assert_non_vacuous(10, &fx_with_min(948));
}

#[test]
fn enough_compared_samples_pass_including_the_exact_minimum() {
    assert_non_vacuous(948, &fx_with_min(948));
    assert_non_vacuous(1042, &fx_with_min(948));
}

#[test]
#[should_panic(expected = "min_samples")]
fn a_min_samples_of_zero_is_refused() {
    assert_non_vacuous(5, &fx_with_min(0));
}

#[test]
fn loads_records_and_min_samples_from_a_build_directory() {
    let root = tempfile::tempdir().unwrap();
    write_build(
        root.path(),
        &[
            ("tcp-frames.jsonl", "{\"a\":1}\n{\"a\":2}\n"),
            ("fixtures.toml", "[tcp-frames]\nmin_samples = 2\n"),
        ],
    );
    let fx = load_fixture_from(root.path(), "2026-12-04", "tcp-frames").unwrap();
    assert_eq!(fx.records.len(), 2);
    assert_eq!(fx.min_samples, 2);
}

#[test]
fn every_kind_of_broken_fixture_is_an_error() {
    let root = tempfile::tempdir().unwrap();
    let r = root.path();
    write_build(r, &[("fixtures.toml", "[tcp-frames]\nmin_samples = 2\n")]);
    assert!(matches!(
        load_fixture_from(r, "2026-12-04", "tcp-frames"),
        Err(FixtureError::MissingFile { .. })
    ));
    write_build(r, &[("tcp-frames.jsonl", "{}\n")]);
    assert!(matches!(
        load_fixture_from(r, "2026-12-04", "tcp-frames"),
        Err(FixtureError::TooFewRecords { .. })
    ));
    assert!(matches!(
        load_fixture_from(r, "2026-12-04", "unknown"),
        Err(FixtureError::UnknownName)
    ));
    write_build(
        r,
        &[
            ("fixtures.toml", "[nmt]\nmin_samples = 1\n"),
            ("tcp-frames.jsonl", "{}\n"),
        ],
    );
    assert!(matches!(
        load_fixture_from(r, "2026-12-04", "tcp-frames"),
        Err(FixtureError::UnknownName)
    ));
    write_build(r, &[("fixtures.toml", "[tcp-frames]\nrecords = 1\n")]);
    assert!(matches!(
        load_fixture_from(r, "2026-12-04", "tcp-frames"),
        Err(FixtureError::MissingMinSamples)
    ));
    write_build(r, &[("fixtures.toml", "[tcp-frames]\nmin_samples = 0\n")]);
    assert!(matches!(
        load_fixture_from(r, "2026-12-04", "tcp-frames"),
        Err(FixtureError::MissingMinSamples)
    ));
    write_build(
        r,
        &[
            ("fixtures.toml", "[tcp-frames]\nmin_samples = 1\n"),
            ("tcp-frames.jsonl", "{}\nnot json\n"),
        ],
    );
    assert!(matches!(
        load_fixture_from(r, "2026-12-04", "tcp-frames"),
        Err(FixtureError::BadJson { .. })
    ));
    assert!(matches!(
        load_fixture_from(r, "2026-12-05", "tcp-frames"),
        Err(FixtureError::MissingFile { .. })
    ));
}

#[test]
fn names_that_try_to_leave_the_golden_directory_are_refused() {
    let root = tempfile::tempdir().unwrap();
    for (b, n) in [
        ("..", "x"),
        ("2026-12-04", "../x"),
        ("2026/12", "x"),
        ("2026-12-04", "a\\b"),
        ("", "x"),
    ] {
        assert!(
            matches!(
                load_fixture_from(root.path(), b, n),
                Err(FixtureError::BadName { .. })
            ),
            "{b} {n}"
        );
    }
}

#[test]
#[should_panic(expected = "load_fixture")]
fn load_fixture_panics_loudly_for_an_unknown_name() {
    let _ = load_fixture("2026-12-04", "no-such-fixture");
}

#[test]
fn the_committed_fixtures_load_from_any_working_directory_and_are_not_vacuous() {
    let tcp = load_fixture("2026-12-04", "tcp-frames");
    let nmt = load_fixture("2026-12-04", "nmt");
    assert_eq!(tcp.min_samples, 948);
    assert_eq!(nmt.min_samples, 29);
    assert_non_vacuous(tcp.records.len(), &tcp);
    assert_non_vacuous(nmt.records.len(), &nmt);
    assert_eq!(tcp.records.len(), 991);
    assert_eq!(nmt.records.len(), 29);
}

#[test]
fn the_committed_fixtures_say_they_are_sanitized() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/golden/2026-12-04/fixtures.toml"
    ))
    .unwrap();
    let t: toml::Table = text.parse().unwrap();
    assert_eq!(t["sanitization"]["sanitized"].as_bool(), Some(true));
    assert!(t["sanitization"]["counts"].as_table().unwrap().len() >= 5);
    assert!(!text.contains('\r'));
}

#[test]
fn the_phase_2_fixtures_load_and_record_their_sanitization() {
    let teleport = load_fixture("2026-12-04", "udp-teleport");
    let chat = load_fixture("2026-12-04", "sio-chat");
    assert_non_vacuous(teleport.records.len(), &teleport);
    assert_non_vacuous(chat.records.len(), &chat);
    for record in &teleport.records {
        assert_eq!(record["replaced"].as_array().unwrap().len(), 4);
    }
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/golden/2026-12-04/fixtures.toml"
    ))
    .unwrap();
    let t: toml::Table = text.parse().unwrap();
    for (name, kinds) in [("udp-teleport", 4), ("sio-chat", 4)] {
        let sanitization = &t[name]["sanitization"];
        assert!(sanitization["method"].as_str().is_some(), "{name}");
        assert!(
            sanitization["counts"].as_table().unwrap().len() >= kinds,
            "{name}"
        );
        assert_eq!(
            t[name]["records"].as_integer(),
            Some(
                i64::try_from(if name == "sio-chat" {
                    chat.records.len()
                } else {
                    teleport.records.len()
                })
                .unwrap()
            ),
            "{name}"
        );
    }
}

#[test]
fn the_zlib_oracle_vectors_use_the_sanitized_fixture_payloads() {
    // vectors/zlib.json is generated from tcp-frames.jsonl: its 65 pcap inputs are the inflated
    // 0x04 frames of the fixture, and its outputs are the fixture's compressed bytes.
    let tcp = load_fixture("2026-12-04", "tcp-frames");
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/golden/2026-12-04/vectors/zlib.json"
    ))
    .unwrap();
    let vectors: serde_json::Value = serde_json::from_str(&text).unwrap();
    let pcap: Vec<&serde_json::Value> = vectors["cases"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["name"].as_str().unwrap().starts_with("pcap/"))
        .collect();
    let frames: Vec<Vec<u8>> = tcp
        .records
        .iter()
        .filter(|r| r["opcode"] == 4)
        .map(|r| hex::decode(r["payload_hex"].as_str().unwrap()).unwrap())
        .collect();
    assert_eq!(pcap.len(), 65);
    assert_eq!(frames.len(), 65);
    for (case, frame) in pcap.iter().zip(&frames) {
        let inner = hex::decode(case["input_hex"].as_str().unwrap()).unwrap();
        assert_eq!(
            usize::from(u16::from_le_bytes([frame[1], frame[2]])),
            inner.len()
        );
        assert_eq!(
            case["output_hex"].as_str().unwrap(),
            hex::encode(&frame[3..])
        );
        assert_eq!(ro_zlib::compress_level6(&inner).unwrap(), &frame[3..]);
    }
}

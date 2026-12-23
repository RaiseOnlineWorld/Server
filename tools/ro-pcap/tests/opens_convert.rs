//! `ro-pcap convert-opens` (Phase 3 Task 17): the committed fixture of the spawned NPCs' and the
//! loot boxes' opens (`tests/golden/2026-12-04/phase3/official/udp-opens.jsonl`) is whole and
//! sanitized; the `full` test converts the official session of 2026-12-12 again (`RO_LEGACY_ROOT`,
//! default `C:/riseonlinepoc`) and compares byte for byte. The tapes themselves are compared with
//! the generated codecs in `ro-protocol::udp_phase3_golden`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests"
)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ro_pcap::{Fixture, OpensConvertOptions, assert_non_vacuous, convert_opens, load_fixture_from};

/// The capture the fixture is cut from.
const CAPTURE: &str = "phase3-official-20261212-173003_00001_20261212173003.pcapng";

/// The opens per class: the first 120 spawned NPCs and every loot box of the capture (117).
const PER_CLASS: [(&str, usize); 2] = [("BP_NPC_Base_C", 120), ("DropBox_C", 117)];

fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden/2026-12-04/phase3/official")
}

fn fixture() -> Fixture {
    load_fixture_from(golden_dir().parent().unwrap(), "official", "udp-opens").unwrap()
}

#[test]
fn the_committed_opens_fixture_is_whole_and_its_owner_names_replaced() {
    let fx = fixture();
    let mut per_class: BTreeMap<String, usize> = BTreeMap::new();
    for r in &fx.records {
        let class = r["class"].as_str().unwrap();
        *per_class.entry(class.to_owned()).or_default() += 1;
        assert_eq!(r["dir"], "s2c");
        assert!(r["source_ref"].as_str().unwrap().starts_with(CAPTURE));
        let bits = usize::try_from(r["tape_bits"].as_u64().unwrap()).unwrap();
        let hex = hex::decode(r["tape_hex"].as_str().unwrap()).unwrap();
        assert_eq!(hex.len(), bits.div_ceil(8), "{r}");
        // Every loot box names its owner, and every owner name is a placeholder.
        let replaced: Vec<&str> = r["replaced"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        match class {
            "DropBox_C" => assert_eq!(replaced, ["OwnerID"], "{r}"),
            "BP_NPC_Base_C" => assert!(replaced.is_empty(), "{r}"),
            other => panic!("class {other}"),
        }
    }
    let expected: BTreeMap<String, usize> = PER_CLASS
        .iter()
        .map(|(class, n)| ((*class).to_owned(), *n))
        .collect();
    assert_eq!(per_class, expected);
    // The tables agree with the records.
    let toml: toml::Table = std::fs::read_to_string(golden_dir().join("fixtures.toml"))
        .unwrap()
        .parse()
        .unwrap();
    let table = &toml["udp-opens"];
    assert_eq!(table["records"].as_integer(), Some(237));
    assert_eq!(table["source"].as_str(), Some(CAPTURE));
    for (class, n) in PER_CLASS {
        assert_eq!(
            table["records_per_class"][class].as_integer(),
            Some(i64::try_from(n).unwrap())
        );
    }
    assert!(table["sanitization"]["owner_names"].as_integer().unwrap() > 0);
    assert_non_vacuous(fx.records.len(), &fx);
}

#[test]
fn a_capture_that_is_not_there_or_a_zero_limit_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let options = |capture: PathBuf, per_class: usize| OpensConvertOptions {
        capture,
        build: "2026-12-04".into(),
        out: dir.path().to_path_buf(),
        min_samples: 1,
        per_class,
    };
    assert!(convert_opens(&options(dir.path().join("none.pcapng"), 5)).is_err());
    assert!(convert_opens(&options(dir.path().join("none.pcapng"), 0)).is_err());
    let mut bad_build = options(dir.path().join("none.pcapng"), 5);
    bad_build.build = "../x".into();
    assert!(convert_opens(&bad_build).is_err());
    // Nothing was written.
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

// --- the official capture (full data) ------------------------------------------------------

fn legacy(relative: &str) -> PathBuf {
    let root = std::env::var("RO_LEGACY_ROOT").unwrap_or_else(|_| "C:/riseonlinepoc".to_owned());
    Path::new(&root).join(relative)
}

#[test]
#[ignore = "full data: reads captures/ of RO_LEGACY_ROOT (default C:/riseonlinepoc)"]
fn the_official_capture_reproduces_the_committed_opens_fixture() {
    let fx = fixture();
    let committed = golden_dir();
    let dir = tempfile::tempdir().unwrap();
    std::fs::copy(
        committed.join("fixtures.toml"),
        dir.path().join("fixtures.toml"),
    )
    .unwrap();
    let summary = convert_opens(&OpensConvertOptions {
        capture: legacy(&format!("captures/{CAPTURE}")),
        build: "2026-12-04".into(),
        out: dir.path().to_path_buf(),
        min_samples: fx.min_samples,
        per_class: 120,
    })
    .unwrap();
    let written: usize = summary.written.values().sum();
    assert_eq!(written, fx.records.len());
    for file in ["udp-opens.jsonl", "fixtures.toml"] {
        assert_eq!(
            std::fs::read_to_string(dir.path().join(file)).unwrap(),
            std::fs::read_to_string(committed.join(file)).unwrap(),
            "{file}"
        );
    }
    assert_non_vacuous(written, &fx);
}

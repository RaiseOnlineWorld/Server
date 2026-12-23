//! `ro-pcap convert-death` (Phase 3 Task 26, fix rounds 1 to 3): the committed fixtures of the
//! death and revive RPC fields (`tests/golden/2026-12-04/phase3/{official,existing}/udp-death.jsonl`)
//! are whole and sanitized, every name a fixed-form placeholder (review S-1); the `full` test converts the captures again (`RO_LEGACY_ROOT`, default
//! `C:/riseonlinepoc`) into a copy of each `fixtures.toml` and compares byte for byte, so the other
//! tables of the file are kept. The fields themselves are compared with the entity writers in
//! `ro-game::death_golden`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use ro_bitstream::BitReader;
use ro_net_ue::rpc::read_field_header;
use ro_pcap::{
    ConvertError, DeathConvertOptions, Fixture, assert_non_vacuous, convert_death,
    is_name_placeholder, load_fixture_from,
};
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::udp;

/// The official session of 2026-12-12: the monster deaths, the own death and the revive.
const OFFICIAL: &str = "phase3-official-20261212-173003_00001_20261212173003.pcapng";
/// The 2026-12-06 capture D6A: the PvP death notices of Death Valley.
const D6A: &str = "full-proxy-20261206-190608_00001_20261206190615.pcapng";
/// The 2026-12-06 capture D6B: three monster deaths.
const D6B: &str = "proxy-20261206-195717_00001_20261206195720.pcapng";

/// One committed fixture: its directory, its captures, its fields per RPC and its distinct
/// player names (each death notice names two players).
struct Expected {
    dir: &'static str,
    captures: &'static [&'static str],
    per_rpc: &'static [(&'static str, usize)],
    player_names: usize,
}

/// The two fixtures.
const FIXTURES: [Expected; 2] = [
    Expected {
        dir: "official",
        captures: &[OFFICIAL],
        per_rpc: &[
            ("BP_NPC_Base_C.DeathNotify", 35),
            ("ModularPlayerCharacter_C.DeathNotify", 1),
            ("ModularPlayerCharacter_C.RespawnClient", 1),
        ],
        player_names: 0,
    },
    Expected {
        dir: "existing",
        captures: &[D6A, D6B],
        per_rpc: &[
            ("BP_NPC_Base_C.DeathNotify", 3),
            ("ModularPlayerCharacter_C.ClinetNativeDeatNotice", 14),
        ],
        player_names: 25,
    },
];

fn phase3() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden/2026-12-04/phase3")
}

fn fixture(dir: &str) -> Fixture {
    load_fixture_from(&phase3(), dir, "udp-death").unwrap()
}

fn tables(dir: &str) -> toml::Table {
    std::fs::read_to_string(phase3().join(dir).join("fixtures.toml"))
        .unwrap()
        .parse()
        .unwrap()
}

#[test]
fn the_committed_death_fixtures_are_whole_and_their_names_replaced() {
    for Expected {
        dir,
        captures,
        per_rpc,
        player_names,
    } in FIXTURES
    {
        let fx = fixture(dir);
        let mut counted: BTreeMap<String, usize> = BTreeMap::new();
        let mut notices = 0;
        let mut names: Vec<Vec<u8>> = Vec::new();
        for r in &fx.records {
            let key = format!(
                "{}.{}",
                r["class"].as_str().unwrap(),
                r["rpc"].as_str().unwrap()
            );
            *counted.entry(key).or_default() += 1;
            assert_eq!(r["dir"], "s2c");
            let source = r["source_ref"].as_str().unwrap();
            assert!(captures.iter().any(|c| source.starts_with(c)), "{r}");
            let bits = usize::try_from(r["bits"].as_u64().unwrap()).unwrap();
            let hex = hex::decode(r["hex"].as_str().unwrap()).unwrap();
            assert_eq!(hex.len(), bits.div_ceil(8), "{r}");
            // A death notice's two names are placeholders; nothing else holds one.
            let replaced: Vec<&str> = r["replaced"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap())
                .collect();
            if r["rpc"] == "ClinetNativeDeatNotice" {
                notices += 1;
                assert_eq!(replaced, ["DeatPlayerName", "KillerActor"], "{r}");
                let mut reader = BitReader::new(&hex, bits);
                read_field_header(&mut reader, &udp::MODULAR_PLAYER_CHARACTER_C).unwrap();
                let notice = pawn::ClinetNativeDeatNoticeParams::decode(&mut reader).unwrap();
                for name in [notice.deat_player_name, notice.killer_actor] {
                    names.push(name.unwrap().to_text().unwrap().into_bytes());
                }
            } else {
                assert!(replaced.is_empty(), "{r}");
            }
        }
        let expected: BTreeMap<String, usize> = per_rpc
            .iter()
            .map(|(rpc, n)| ((*rpc).to_owned(), *n))
            .collect();
        assert_eq!(counted, expected, "{dir}");
        // The tables agree with the records.
        let toml = tables(dir);
        let table = &toml["udp-death"];
        assert_eq!(
            table["records"].as_integer(),
            Some(i64::try_from(fx.records.len()).unwrap())
        );
        assert_eq!(table["source"].as_str(), Some(captures.join(", ").as_str()));
        for (rpc, n) in &expected {
            assert_eq!(
                table["records_per_rpc"][rpc.as_str()].as_integer(),
                Some(i64::try_from(*n).unwrap())
            );
        }
        // Review m-1: two names per notice, as many distinct ones as the table counts, each in
        // the fixed name form (review S-1; counts only, never a text).
        assert_eq!(names.len(), 2 * notices, "{dir}");
        let distinct: BTreeSet<&Vec<u8>> = names.iter().collect();
        assert_eq!(distinct.len(), player_names, "{dir}");
        assert_eq!(
            table["sanitization"]["player_names"].as_integer(),
            Some(i64::try_from(player_names).unwrap())
        );
        let shaped = names.iter().filter(|n| !is_name_placeholder(n)).count();
        assert_eq!(shaped, 0, "{dir}: names not in the fixed form");
        assert_non_vacuous(fx.records.len(), &fx);
    }
}

#[test]
fn a_capture_that_is_not_there_a_zero_limit_or_a_bad_build_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let options = |min_samples: usize| DeathConvertOptions {
        captures: vec![dir.path().join("none.pcapng")],
        build: "2026-12-04".into(),
        out: dir.path().to_path_buf(),
        min_samples,
    };
    assert!(convert_death(&options(3)).is_err());
    assert!(matches!(
        convert_death(&options(0)),
        Err(ConvertError::ZeroMinSamples)
    ));
    let mut bad_build = options(3);
    bad_build.build = "../x".into();
    assert!(matches!(
        convert_death(&bad_build),
        Err(ConvertError::BadBuild)
    ));
    // Nothing was written.
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

// --- the captures (full data) ---------------------------------------------------------------

fn legacy(relative: &str) -> PathBuf {
    let root = std::env::var("RO_LEGACY_ROOT").unwrap_or_else(|_| "C:/riseonlinepoc".to_owned());
    Path::new(&root).join(relative)
}

#[test]
#[ignore = "full data: reads captures/ of RO_LEGACY_ROOT (default C:/riseonlinepoc)"]
fn the_captures_reproduce_the_committed_death_fixtures() {
    for Expected { dir, captures, .. } in FIXTURES {
        let fx = fixture(dir);
        let committed = phase3().join(dir);
        let out = tempfile::tempdir().unwrap();
        std::fs::copy(
            committed.join("fixtures.toml"),
            out.path().join("fixtures.toml"),
        )
        .unwrap();
        let options = DeathConvertOptions {
            captures: captures
                .iter()
                .map(|c| legacy(&format!("captures/{c}")))
                .collect(),
            build: "2026-12-04".into(),
            out: out.path().to_path_buf(),
            min_samples: fx.min_samples,
        };
        // One field more than the captures hold is refused, and nothing is written (review m-2):
        // no fixture file, the copied tables as they were.
        let mut too_many = options.clone();
        too_many.min_samples = fx.records.len() + 1;
        assert!(matches!(
            convert_death(&too_many),
            Err(ConvertError::TooFewSamples { .. })
        ));
        assert!(!out.path().join("udp-death.jsonl").exists(), "{dir}");
        assert_eq!(
            std::fs::read_to_string(out.path().join("fixtures.toml")).unwrap(),
            std::fs::read_to_string(committed.join("fixtures.toml")).unwrap(),
            "{dir}"
        );
        let summary = convert_death(&options).unwrap();
        assert_eq!(summary.written, fx.records.len());
        for file in ["udp-death.jsonl", "fixtures.toml"] {
            assert_eq!(
                std::fs::read_to_string(out.path().join(file)).unwrap(),
                std::fs::read_to_string(committed.join(file)).unwrap(),
                "{dir}/{file}"
            );
        }
        assert_non_vacuous(summary.written, &fx);
    }
}

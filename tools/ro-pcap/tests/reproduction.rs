//! The committed fixtures of the converters that have no reproduction test of their own are fixed
//! points of their converters (follow-up of the `fixtures.toml` fixed-point fix, review M5 and §4):
//! `convert` (the main `fixtures.toml` with `tcp-frames`, `nmt`, `udp-packets` and `udp-bunches`),
//! `convert-teleport` and `convert-sio-chat` (all in `tests/golden/2026-12-04/`), `convert-loot`
//! (`phase3/official`), `convert-progression` (`phase3/official` and `phase3/existing`) and
//! `convert-rob-item` (`phase3/official`, Phase 4 Task 22) and `convert-player-helper` (`phase3/official`,
//! Phase 4 Task 33).
//!
//! `convert-http` has none: its inputs were lost on 2026-12-08 (the prototype's login cache is
//! empty, `logs/server_gm.log` was overwritten), so `http.jsonl` and its `[http]` tables are frozen
//! as committed; a new capture would replace them (G-P3-142).
//!
//! Each `full` test copies the committed `fixtures.toml` into a temporary directory, runs the
//! converter there on the inputs the fixture was converted from, and compares every file it writes
//! with the committed one byte for byte: its own `.jsonl` files and `fixtures.toml`, whose other
//! writers' tables must come back unchanged; the output directory must hold no other file. The
//! inputs are the Node prototype's (`RO_LEGACY_ROOT`, default `C:/riseonlinepoc`) and, for the
//! chat, a copy of this server's development wire log of 2026-12-10 (`RO_WIRE_LOG_DIR`, default
//! `.superpowers/inputs/wire` of the main checkout; never the live `logs/`, which the development
//! server prunes). A missing input fails the test by name; nothing skips (R-TEST-2). A failure
//! names files, line numbers and counts, never the content of an input or an output line
//! (R-SEC-1).
//!
//! The test that is not ignored checks, without the inputs, that the inputs listed here are the
//! ones the committed fixtures name.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests"
)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use ro_pcap::{
    ConvertOptions, Fixture, LootConvertOptions, PlayerHelperConvertOptions,
    ProgressionConvertOptions, RobItemConvertOptions, SioChatConvertOptions,
    TeleportConvertOptions, assert_non_vacuous, convert, convert_loot, convert_player_helper,
    convert_progression, convert_rob_item, convert_sio_chat, convert_teleport, load_fixture_from,
};

/// The build of every fixture here.
const BUILD: &str = "2026-12-04";

/// The official session of 2026-12-12 (`phase3/official`).
const OFFICIAL: &str = "phase3-official-20261212-173003_00001_20261212173003.pcapng";
/// The 2026-12-06 capture D6B (`phase3/existing`).
const D6B: &str = "proxy-20261206-195717_00001_20261206195720.pcapng";
/// Official session 2 (Phase 2): its two zone changes.
const SESSION_TWO: &str = "session2-game.pcapng";

/// The inputs of `convert`, under the prototype (Phase 0 Task 16 and Phase 1 Task 17): the TCP
/// plaintexts, the NMT corpus, the prototype's `data/` directory and the zone captures.
const CONVERT_FRAMES: &str = "tests/pcap-golden/frames.jsonl";
const CONVERT_NMT: &str = "data/nmt-corpus.jsonl";
const CONVERT_UDP_DATA: &str = "data";
const CONVERT_UDP: [&str; 4] = [
    "pcap/zone-20261204-141121-multi_00001_20261204141122.pcap",
    "logs/pcap/zone-full-20261204-194822-ALLIFACES_00001_20261204194824.pcap",
    "captures/full-proxy-20261206-190608_00001_20261206190615.pcapng",
    "captures/proxy-20261206-195717_00001_20261206195720.pcapng",
];
/// The files `convert` writes.
const CONVERT_FIXTURES: [&str; 4] = ["tcp-frames", "nmt", "udp-packets", "udp-bunches"];

/// The inputs of `convert-sio-chat`: the prototype's proxy records of official session 3 and this
/// server's development wire log (a record's `source_ref` is `<file name>:<line>`).
const SIO_CHAT_RECORDS: [&str; 2] = [
    "logs/pcap/chat-1796929285264.jsonl",
    "logs/pcap/chat-1796929672036.jsonl",
];
const WIRE_LOG: &str = "wire.log.2026-12-10";

fn golden() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden")
}

fn main_dir() -> PathBuf {
    golden().join(BUILD)
}

fn phase3() -> PathBuf {
    main_dir().join("phase3")
}

fn main_fixture(name: &str) -> Fixture {
    load_fixture_from(&golden(), BUILD, name).unwrap()
}

fn phase3_fixture(dir: &str, name: &str) -> Fixture {
    load_fixture_from(&phase3(), dir, name).unwrap()
}

fn tables(dir: &Path) -> toml::Table {
    std::fs::read_to_string(dir.join("fixtures.toml"))
        .unwrap()
        .parse()
        .unwrap()
}

/// The file name of a `/`-separated input path.
fn file_name(relative: &str) -> &str {
    relative.rsplit('/').next().unwrap()
}

/// The file part of every `source_ref` of `fx` (before `#<frame>` or `:<line>`).
fn source_files(fx: &Fixture) -> BTreeSet<String> {
    fx.records
        .iter()
        .map(|r| {
            let source = r["source_ref"].as_str().unwrap();
            let end = source.find(['#', ':']).unwrap_or(source.len());
            source[..end].to_owned()
        })
        .collect()
}

#[test]
fn the_inputs_of_the_reproduction_tests_are_the_ones_the_fixtures_name() {
    // `convert`: the capture of every UDP session.
    let main = tables(&main_dir());
    let captures: BTreeSet<&str> = main["udp-packets"]["session_refs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r.as_str().unwrap().split('#').next().unwrap())
        .collect();
    let listed: BTreeSet<&str> = CONVERT_UDP.iter().map(|c| file_name(c)).collect();
    assert_eq!(captures, listed);
    for name in CONVERT_FIXTURES {
        let fx = main_fixture(name);
        assert_non_vacuous(fx.records.len(), &fx);
    }
    // `convert-sio-chat`: both proxy record files and the wire log, nothing else.
    let chat = main_fixture("sio-chat");
    let mut inputs: BTreeSet<String> = SIO_CHAT_RECORDS
        .iter()
        .map(|r| file_name(r).to_owned())
        .collect();
    inputs.insert(WIRE_LOG.to_owned());
    assert_eq!(source_files(&chat), inputs);
    assert_non_vacuous(chat.records.len(), &chat);
    // `convert-teleport`, `convert-loot`, `convert-progression`: their capture.
    let teleport = main_fixture("udp-teleport");
    assert_eq!(main["udp-teleport"]["source"].as_str(), Some(SESSION_TWO));
    assert_eq!(
        source_files(&teleport),
        BTreeSet::from([SESSION_TWO.to_owned()])
    );
    assert_non_vacuous(teleport.records.len(), &teleport);
    for (dir, name, capture) in [
        ("official", "udp-loot", OFFICIAL),
        ("official", "udp-progression", OFFICIAL),
        ("official", "udp-rob-item", OFFICIAL),
        ("existing", "udp-progression", D6B),
    ] {
        let fx = phase3_fixture(dir, name);
        assert_eq!(
            tables(&phase3().join(dir))[name]["source"].as_str(),
            Some(capture),
            "{dir}/{name}"
        );
        assert_eq!(
            source_files(&fx),
            BTreeSet::from([capture.to_owned()]),
            "{dir}/{name}"
        );
        assert_non_vacuous(fx.records.len(), &fx);
    }
}

/// The captures of `player-helper` (Phase 4 Task 33), in the order they are converted in.
const HELPER_CAPTURES: [&str; 3] = [
    SESSION_TWO,
    "proxy-20261210-220526_00001_20261210220537.pcapng",
    OFFICIAL,
];

#[test]
fn the_player_helper_fixture_names_its_captures() {
    let fx = phase3_fixture("official", "player-helper");
    let table = &tables(&phase3().join("official"))["player-helper"];
    assert_eq!(
        table["source"].as_str(),
        Some(HELPER_CAPTURES.join(", ").as_str())
    );
    assert_eq!(
        source_files(&fx),
        HELPER_CAPTURES.map(str::to_owned).into_iter().collect()
    );
    assert_non_vacuous(fx.records.len(), &fx);
}

// --- the inputs (full data) -------------------------------------------------------------------

fn legacy_root() -> PathBuf {
    PathBuf::from(std::env::var("RO_LEGACY_ROOT").unwrap_or_else(|_| "C:/riseonlinepoc".to_owned()))
}

/// `relative` under the prototype; a missing input fails the test by name.
fn legacy(relative: &str) -> PathBuf {
    let path = legacy_root().join(relative);
    assert!(
        path.exists(),
        "missing input of this full-data test: {relative} under RO_LEGACY_ROOT ({}); the test \
         never skips (R-TEST-2)",
        legacy_root().display()
    );
    path
}

/// A zone capture of the prototype's `captures/`.
fn capture(name: &str) -> PathBuf {
    legacy(&format!("captures/{name}"))
}

/// Where the chat's wire log lies: `RO_WIRE_LOG_DIR` (an empty value counts as unset, as in the CI
/// scripts), else `.superpowers/inputs/wire` of the main checkout. It is a kept copy, not the live
/// `logs/` of the development server, which deletes its oldest `wire.log*` files (`max_files`).
/// The copy is not in git, so a worktree has none; its `.git` file names the main repository's
/// git directory (`<main>/.git/worktrees/<name>`).
fn wire_log_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("RO_WIRE_LOG_DIR").filter(|d| !d.is_empty()) {
        return PathBuf::from(dir);
    }
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let git = workspace.join(".git");
    let main = if git.is_file() {
        let text = std::fs::read_to_string(&git).unwrap();
        let gitdir = text
            .trim()
            .strip_prefix("gitdir:")
            .expect("a worktree's .git file starts with `gitdir:`")
            .trim();
        let gitdir = workspace.join(gitdir);
        gitdir
            .ancestors()
            .nth(3)
            .expect("the git directory of a worktree is <main>/.git/worktrees/<name>")
            .to_path_buf()
    } else {
        workspace
    };
    main.join(".superpowers/inputs/wire")
}

/// A temporary output directory holding a copy of the committed `fixtures.toml` of `committed`.
fn copy_of_tables(committed: &Path) -> tempfile::TempDir {
    let out = tempfile::tempdir().unwrap();
    std::fs::copy(
        committed.join("fixtures.toml"),
        out.path().join("fixtures.toml"),
    )
    .unwrap();
    out
}

/// The converter wrote exactly `files` to `out`, and each is the committed one of `committed`,
/// byte for byte. A difference is reported by its first line number and the line counts only.
fn assert_reproduced(out: &Path, committed: &Path, files: &[&str]) {
    let mut written: Vec<String> = std::fs::read_dir(out)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    written.sort();
    let mut listed: Vec<String> = files.iter().map(|f| (*f).to_owned()).collect();
    listed.sort();
    assert_eq!(written, listed, "the files the converter wrote");
    for file in files {
        let written =
            std::fs::read(out.join(file)).unwrap_or_else(|e| panic!("{file} was not written: {e}"));
        let expected = std::fs::read(committed.join(file)).unwrap();
        if written == expected {
            continue;
        }
        let lines = |bytes: &[u8]| bytes.iter().filter(|&&c| c == b'\n').count();
        let (ours, theirs) = (lines(&written), lines(&expected));
        let first = written
            .split(|&c| c == b'\n')
            .zip(expected.split(|&c| c == b'\n'))
            .position(|(x, y)| x != y)
            .unwrap_or(ours.min(theirs))
            + 1;
        panic!(
            "{} no longer reproduces the committed fixture: first difference at line {first} \
             ({ours} lines written, {theirs} committed; {} bytes written, {} committed)",
            committed.join(file).display(),
            written.len(),
            expected.len()
        );
    }
}

#[test]
#[ignore = "full data: reads the prototype's corpora and captures of RO_LEGACY_ROOT (default C:/riseonlinepoc)"]
fn the_prototype_corpora_reproduce_the_main_fixtures() {
    let committed = main_dir();
    let fixtures: Vec<Fixture> = CONVERT_FIXTURES.iter().map(|n| main_fixture(n)).collect();
    let out = copy_of_tables(&committed);
    let options = ConvertOptions::brief(
        legacy(CONVERT_FRAMES),
        legacy(CONVERT_NMT),
        BUILD.into(),
        out.path().to_path_buf(),
    )
    .with_udp(
        CONVERT_UDP.iter().map(|c| legacy(c)).collect(),
        legacy(CONVERT_UDP_DATA),
    );
    let summary = convert(&options).unwrap();
    let udp = summary.udp.expect("the UDP fixtures were built");
    let written = [
        summary.tcp_written,
        summary.nmt_written,
        udp.packets,
        udp.bunches,
    ];
    let files: Vec<String> = CONVERT_FIXTURES
        .iter()
        .map(|n| format!("{n}.jsonl"))
        .chain(["fixtures.toml".to_owned()])
        .collect();
    let files: Vec<&str> = files.iter().map(String::as_str).collect();
    assert_reproduced(out.path(), &committed, &files);
    for ((name, fx), n) in CONVERT_FIXTURES.iter().zip(&fixtures).zip(written) {
        assert_eq!(n, fx.records.len(), "{name}");
        assert_non_vacuous(n, fx);
    }
}

#[test]
#[ignore = "full data: reads captures/ of RO_LEGACY_ROOT (default C:/riseonlinepoc)"]
fn official_session_two_reproduces_the_committed_teleport_fixture() {
    let fx = main_fixture("udp-teleport");
    let committed = main_dir();
    let out = copy_of_tables(&committed);
    let summary = convert_teleport(&TeleportConvertOptions {
        capture: capture(SESSION_TWO),
        build: BUILD.into(),
        out: out.path().to_path_buf(),
        min_samples: fx.min_samples,
    })
    .unwrap();
    assert_reproduced(
        out.path(),
        &committed,
        &["udp-teleport.jsonl", "fixtures.toml"],
    );
    assert_eq!(summary.written, fx.records.len());
    assert_non_vacuous(summary.written, &fx);
}

#[test]
#[ignore = "full data: reads logs/pcap/ of RO_LEGACY_ROOT (default C:/riseonlinepoc) and this server's wire log (RO_WIRE_LOG_DIR)"]
fn the_chat_records_and_the_wire_log_reproduce_the_committed_chat_fixture() {
    let fx = main_fixture("sio-chat");
    let wire_log = wire_log_dir().join(WIRE_LOG);
    assert!(
        wire_log.is_file(),
        "missing input of this full-data test: {WIRE_LOG} in {} (RO_WIRE_LOG_DIR, default \
         .superpowers/inputs/wire of the main checkout); the test never skips (R-TEST-2)",
        wire_log_dir().display()
    );
    let committed = main_dir();
    let out = copy_of_tables(&committed);
    let summary = convert_sio_chat(&SioChatConvertOptions {
        records: SIO_CHAT_RECORDS.iter().map(|r| legacy(r)).collect(),
        wire_logs: vec![wire_log],
        build: BUILD.into(),
        out: out.path().to_path_buf(),
        min_samples: fx.min_samples,
    })
    .unwrap();
    assert_reproduced(out.path(), &committed, &["sio-chat.jsonl", "fixtures.toml"]);
    assert_eq!(summary.written, fx.records.len());
    assert_non_vacuous(summary.written, &fx);
}

#[test]
#[ignore = "full data: reads captures/ of RO_LEGACY_ROOT (default C:/riseonlinepoc)"]
fn the_official_capture_reproduces_the_committed_loot_fixture() {
    let fx = phase3_fixture("official", "udp-loot");
    let committed = phase3().join("official");
    let out = copy_of_tables(&committed);
    let summary = convert_loot(&LootConvertOptions {
        captures: vec![capture(OFFICIAL)],
        build: BUILD.into(),
        out: out.path().to_path_buf(),
        min_samples: fx.min_samples,
    })
    .unwrap();
    assert_reproduced(out.path(), &committed, &["udp-loot.jsonl", "fixtures.toml"]);
    assert_eq!(summary.written, fx.records.len());
    assert_non_vacuous(summary.written, &fx);
}

#[test]
#[ignore = "full data: reads captures/ of RO_LEGACY_ROOT (default C:/riseonlinepoc)"]
fn the_official_capture_reproduces_the_committed_rob_item_fixture() {
    let fx = phase3_fixture("official", "udp-rob-item");
    let committed = phase3().join("official");
    let out = copy_of_tables(&committed);
    let summary = convert_rob_item(&RobItemConvertOptions {
        capture: capture(OFFICIAL),
        build: BUILD.into(),
        out: out.path().to_path_buf(),
        min_samples: fx.min_samples,
    })
    .unwrap();
    assert_reproduced(
        out.path(),
        &committed,
        &["udp-rob-item.jsonl", "fixtures.toml"],
    );
    assert_eq!(summary.written, fx.records.len());
    assert_non_vacuous(summary.written, &fx);
}

#[test]
#[ignore = "full data: reads captures/ of RO_LEGACY_ROOT (default C:/riseonlinepoc)"]
fn the_captures_reproduce_both_committed_progression_fixtures() {
    for (dir, name) in [("official", OFFICIAL), ("existing", D6B)] {
        let fx = phase3_fixture(dir, "udp-progression");
        let committed = phase3().join(dir);
        let out = copy_of_tables(&committed);
        let summary = convert_progression(&ProgressionConvertOptions {
            capture: capture(name),
            build: BUILD.into(),
            out: out.path().to_path_buf(),
            min_samples: fx.min_samples,
        })
        .unwrap();
        assert_reproduced(
            out.path(),
            &committed,
            &["udp-progression.jsonl", "fixtures.toml"],
        );
        assert_eq!(summary.written, fx.records.len(), "{dir}");
        assert_non_vacuous(summary.written, &fx);
    }
}

#[test]
#[ignore = "full data: reads captures/ of RO_LEGACY_ROOT (default C:/riseonlinepoc)"]
fn three_official_sessions_reproduce_the_player_helper_fixture() {
    let fx = phase3_fixture("official", "player-helper");
    let committed = phase3().join("official");
    let out = copy_of_tables(&committed);
    let summary = convert_player_helper(&PlayerHelperConvertOptions {
        captures: HELPER_CAPTURES.iter().map(|c| capture(c)).collect(),
        build: BUILD.into(),
        out: out.path().to_path_buf(),
        min_samples: fx.min_samples,
    })
    .unwrap();
    assert_reproduced(
        out.path(),
        &committed,
        &["player-helper.jsonl", "fixtures.toml"],
    );
    assert_eq!(summary.written, fx.records.len());
    assert_non_vacuous(summary.written, &fx);
}

//! `ro-pcap walk-zone` of Phase 3 Task 15a: the parameters and frames of the loot, gold, shop,
//! experience and death RPCs (T4-G2) and the archetype of every actor channel open and close
//! (T4-G3, T4-G4).
//!
//! The walker reads UDP of official captures, which are not committed (K125): the checks against
//! the offline inventory (`docs/phase-3/observation-offline.md` §1.2, §2, §6) are `full` tests
//! (`RO_LEGACY_ROOT`, default `C:/riseonlinepoc`). The unit tests of the walker's own state
//! (`src/zone_walk.rs`, `src/zone_walk/`, `src/udp/session.rs`) cover the unresolved parameter
//! type, the class that is not in the catalog and the session whose route changes, on built
//! bunches and datagrams.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests"
)]

mod common;

use common::tcp_capture::Zone;
use ro_pcap::walk_zone;
use std::path::{Path, PathBuf};

fn legacy(relative: &str) -> PathBuf {
    let root = std::env::var("RO_LEGACY_ROOT").unwrap_or_else(|_| "C:/riseonlinepoc".to_owned());
    Path::new(&root).join(relative)
}

/// The captures of observation O-0 with zone UDP (offline §0), relative to the legacy root.
const CAPTURES: [&str; 7] = [
    "pcap/zone-20261204-141121-multi_00001_20261204141122.pcap",
    "logs/pcap/zone-full-20261204-194822-ALLIFACES_00001_20261204194824.pcap",
    "captures/full-proxy-20261206-190608_00001_20261206190615.pcapng",
    "captures/proxy-20261206-195717_00001_20261206195720.pcapng",
    "captures/session1-game.pcapng",
    "captures/session2-game.pcapng",
    "captures/proxy-20261210-220526_00001_20261210220537.pcapng",
];

/// The numbers after `needle` in `text`, summed: `Relevancy)": 4` adds 4.
fn sum_after(text: &str, needle: &str) -> usize {
    text.match_indices(needle)
        .filter_map(|(at, _)| {
            let rest = &text[at + needle.len()..];
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            digits.parse::<usize>().ok()
        })
        .sum()
}

#[test]
fn a_capture_without_zone_udp_or_cut_short_is_walked_without_a_panic() {
    let dir = tempfile::tempdir().unwrap();
    let mut zone = Zone::new(22_000);
    zone.s2c(&[0x06, 0x01]);
    let file = zone.finish();
    let capture = dir.path().join("tcp-only.pcapng");
    std::fs::write(&capture, &file).unwrap();
    let report = walk_zone(&capture).unwrap();
    assert!(
        report.contains("0 zone sessions"),
        "a capture without zone UDP shows sessions"
    );
    for cut in [file.len() - 5, file.len() / 2, 20, 0] {
        let path = dir.path().join(format!("cut-{cut}.pcapng"));
        std::fs::write(&path, &file[..cut]).unwrap();
        let _ = walk_zone(&path);
    }
    let junk = dir.path().join("junk.pcapng");
    std::fs::write(&junk, b"not a capture").unwrap();
    assert!(walk_zone(&junk).is_err());
}

/// The sessions of a `walk-zone` report: the lines of each, the `session` line first.
fn sessions(report: &str) -> Vec<Vec<&str>> {
    let mut out: Vec<Vec<&str>> = Vec::new();
    for line in report.lines() {
        if line.starts_with("session ") {
            out.push(Vec::new());
        }
        if let Some(session) = out.last_mut() {
            session.push(line);
        }
    }
    out
}

/// The archetype lines of a session: (label, the line).
fn archetype_lines<'a>(session: &[&'a str]) -> Vec<(&'a str, &'a str)> {
    session
        .iter()
        .filter(|l| l.starts_with("    ") && l.contains(", closes {"))
        .filter_map(|l| {
            let (label, _) = l.trim_start().split_once(": opens ")?;
            Some((label, *l))
        })
        .collect()
}

#[test]
#[ignore = "full data: reads captures/ of RO_LEGACY_ROOT (default C:/riseonlinepoc)"]
fn walk_zone_prints_gold_and_loot_parameters() {
    // Offline §1.2 and §2, official session of 2026-12-10 (S3-L and S3-D): c2s TryToLootBox 4 + 2,
    // s2c OpenLootContainer 4 + 2, ChangeGoldClinetSend 1 + 1, ClientReceiveLoot 1; the client
    // sends Server_SetDisableXPGain once per login.
    let report = walk_zone(&legacy(
        "captures/proxy-20261210-220526_00001_20261210220537.pcapng",
    ))
    .unwrap();
    // A report holds the official servers' addresses: assertions print counts and single RPC
    // lines only, never the report.
    let lines = |what: &str| -> Vec<&str> { report.lines().filter(|l| l.contains(what)).collect() };
    let class = "ModularPlayerCharacter_C";
    let mut compared = 0;
    for (what, expected) in [
        (format!("c2s {class}.TryToLootBox ("), 6),
        (format!("s2c {class}.OpenLootContainer ("), 6),
        (format!("s2c {class}.ChangeGoldClinetSend ("), 2),
        (format!("s2c {class}.ClientReceiveLoot ("), 1),
        (format!("c2s {class}.Server_SetDisableXPGain ("), 2),
    ] {
        assert_eq!(lines(&what).len(), expected, "{what}");
        compared += expected;
    }
    assert_eq!(compared, 17, "vacuum guard");
    // Every such line names its frame.
    for line in lines(&format!("{class}.ChangeGoldClinetSend (")) {
        // The gold change prints its decoded parameters.
        assert!(
            line.contains(" frame ")
                && line.contains("Type=")
                && line.contains("newGold=")
                && line.contains("CurrentGold=")
                && line.ends_with("(0 bits left)"),
            "{line}"
        );
    }
    // XP gain is not disabled (docs/phase-3/blockers.md R3-09: the value on the wire is false).
    for line in lines(&format!("{class}.Server_SetDisableXPGain (")) {
        assert!(line.ends_with("nValue=false (0 bits left)"), "{line}");
    }
    // The loot container decodes since Phase 3 Task 30 (its FText title is the empty text, never
    // sent: the empty text, G-P3-35, P9-278): its parameters, the title absent.
    for line in lines(&format!("{class}.OpenLootContainer (")) {
        assert!(
            line.contains("Name=<not sent>")
                && line.contains("IsSpecial=false")
                && line.ends_with("(0 bits left)"),
            "{line}"
        );
    }
    // The looted box is an object reference.
    for line in lines(&format!("{class}.TryToLootBox (")) {
        assert!(line.contains("TargetBox="), "{line}");
    }
}

/// The sessions of the seven captures in capture order (offline §2), each with the closes of its
/// spawned-NPC channels (`BP_NPC_Base_C`) by `Relevancy` and the `Destroyed` closes of all its
/// actor channels. They are the numbers of offline §2 and §6 except in two sessions of the D6B
/// capture, whose connection went on over a second capture interface: offline §6 walked the
/// first interface only and has 4 NPC closes for D6B-L1 and 11 `Destroyed` closes for D6B-D2.
const CLOSES: [(&str, usize, usize); 15] = [
    ("D4-D", 0, 0),
    ("D4-L", 4, 0),
    ("D6A-V", 0, 3),
    ("D6A-L", 14, 1),
    ("D6B-L1", 6, 0),
    ("D6B-D1", 0, 1),
    ("D6B-L2", 15, 0),
    ("D6B-D2", 0, 21),
    ("S1-D", 0, 0),
    ("S1 (second session)", 0, 0),
    ("S2-D1", 0, 2),
    ("S2-D2", 0, 0),
    ("S2-L", 38, 3),
    ("S3-L", 48, 11),
    ("S3-D", 14, 19),
];

/// The archetypes of the `Destroyed` closes of all sessions, which offline §6 could not name.
const DESTROYED: [(&str, usize); 3] = [
    ("DropBox_C", 11),
    ("MerchantProxyLite_C", 5),
    ("ModularPlayerCharacter_C", 45),
];

#[test]
#[ignore = "full data: reads captures/ of RO_LEGACY_ROOT (default C:/riseonlinepoc)"]
fn walk_zone_names_the_closed_archetype() {
    // Offline §6: every close of a spawned-NPC channel carries `Relevancy`, none `Destroyed`,
    // also in the sessions with kills; the `Destroyed` closes are other archetypes, which the
    // walker counted without a name. Every close now belongs to an archetype line, and every
    // archetype with a `Destroyed` close has a name. A report holds the official servers'
    // addresses: the assertions print the session's tag and counts only.
    let mut walked = Vec::new();
    let mut destroyed: Vec<(String, usize)> = Vec::new();
    for capture in CAPTURES {
        let report = walk_zone(&legacy(capture)).unwrap();
        for session in sessions(&report) {
            let (tag, _, _) = CLOSES[walked.len().min(CLOSES.len() - 1)];
            let totals = session
                .iter()
                .find(|l| l.starts_with("  actor channel closes by reason: "))
                .unwrap_or_else(|| panic!("{tag}: no close totals"));
            let lines = archetype_lines(&session);
            for reason in ["Destroyed", "Relevancy"] {
                let needle = format!("{reason})\": ");
                let by_archetype: usize = lines.iter().map(|(_, l)| sum_after(l, &needle)).sum();
                assert_eq!(
                    by_archetype,
                    sum_after(totals, &needle),
                    "{tag}: every {reason} close has an archetype line"
                );
            }
            let mut npc_relevancy = 0;
            for (label, line) in &lines {
                let closed = sum_after(line, "Destroyed)\": ");
                assert!(
                    closed == 0 || (*label != "?" && !label.is_empty()),
                    "{tag}: a Destroyed close without an archetype name"
                );
                if closed > 0 {
                    match destroyed.iter_mut().find(|(name, _)| name == label) {
                        Some((_, count)) => *count += closed,
                        None => destroyed.push(((*label).to_owned(), closed)),
                    }
                }
                if *label == "BP_NPC_Base_C" {
                    assert_eq!(
                        closed, 0,
                        "{tag}: a spawned NPC's channel closed as Destroyed"
                    );
                    npc_relevancy += sum_after(line, "Relevancy)\": ");
                }
            }
            walked.push((tag, npc_relevancy, sum_after(totals, "Destroyed)\": ")));
        }
    }
    assert_eq!(
        walked, CLOSES,
        "(session, NPC Relevancy closes, Destroyed closes)"
    );
    destroyed.sort();
    let named: Vec<(&str, usize)> = destroyed.iter().map(|(n, c)| (n.as_str(), *c)).collect();
    assert_eq!(named, DESTROYED);
    // Vacuum guard (R-TEST-3): 139 NPC closes and 61 Destroyed closes were attributed.
    let compared: usize = walked.iter().map(|(_, npc, all)| npc + all).sum();
    assert_eq!(compared, 139 + 61);
}

#[test]
#[ignore = "full data: reads captures/ of RO_LEGACY_ROOT (default C:/riseonlinepoc)"]
fn the_sessions_of_the_d6b_capture_are_walked_whole() {
    // T4-G4: the walker resolved no class in D6B's fourth session (429 opens of an unknown
    // class). No class is unknown there: the capture was taken on several interfaces and the
    // client's route changed during three of its four sessions, so the connection went on over
    // another interface (the server's RestartHandshake, the client's restarted handshake). The
    // fourth session's object names travelled there. The walker now takes a session's datagrams
    // from every interface.
    let report = walk_zone(&legacy(
        "captures/proxy-20261206-195717_00001_20261206195720.pcapng",
    ))
    .unwrap();
    let all = sessions(&report);
    assert_eq!(all.len(), 4);
    let joined: Vec<usize> = all
        .iter()
        .map(|session| sum_after(session[0], " s2c), "))
        .collect();
    assert_eq!(
        joined,
        [637, 681, 0, 2059],
        "datagrams over another interface"
    );
    let mut opens = Vec::new();
    for (n, session) in all.iter().enumerate() {
        let lines = archetype_lines(session);
        opens.push(0);
        for (label, line) in &lines {
            assert!(
                *label != "?",
                "session {n}: an open without an archetype name"
            );
            opens[n] += sum_after(line, ": opens ");
            // A class that is not in the catalog shows its block numbers only.
            if line.contains(", class not in the catalog, ") {
                assert!(
                    line.contains(" bunches with content blocks (") && line.contains("; actor: "),
                    "session {n}: {label}"
                );
            }
        }
        let has = |label: &str| lines.iter().any(|(l, _)| *l == label);
        // Every session resolves the player's own classes.
        assert!(
            has("MMOPlayerController_C") && has("ModularPlayerCharacter_C"),
            "session {n}"
        );
    }
    // The actor channel opens of each session, every one with its archetype (the fourth
    // session's were 429 opens of an unknown class while the walker read one piece of it).
    assert_eq!(opens, [24, 582, 44, 966]);
    // The first session's two kills (K1, K2) happened while its datagrams used the second
    // interface: their loot boxes and the gold change are in the whole session only.
    let first = archetype_lines(&all[0]);
    let boxes = first
        .iter()
        .find(|(label, _)| *label == "DropBox_C")
        .unwrap();
    assert_eq!(sum_after(boxes.1, ": opens "), 2);
    assert_eq!(
        all[0]
            .iter()
            .filter(|l| l.contains("s2c ModularPlayerCharacter_C.ChangeGoldClinetSend ("))
            .count(),
        1
    );
}

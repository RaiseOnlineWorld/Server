//! `ro-pcap walk-zone` on the recordings of client build 2026-12-04 that only the code generated for
//! that build reads (P9-536, P9-537): the call indexes of the served build 17.0.1 no longer name
//! their RPCs (c2s `TryToLootBox` was found 0 times of 6 in the 2026-12-10 session, the D6B capture's
//! gold change 0 times of 1). The binary is in the `build-2026-12-04` category, whose scope generates
//! that build's code first (`docs/tools/ci.md`); the walk of the closed archetypes, which reads no call
//! index, stays in `zone_walk_phase3`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests"
)]

mod common;

use common::walk_report::{archetype_lines, legacy, sessions, sum_after};
use ro_pcap::walk_zone;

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

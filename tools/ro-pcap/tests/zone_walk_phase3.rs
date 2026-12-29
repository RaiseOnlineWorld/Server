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
use common::walk_report::{CAPTURES, archetype_lines, legacy, sessions, sum_after};
use ro_pcap::walk_zone;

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

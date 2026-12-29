//! Reading a `ro-pcap walk-zone` report in the tests: the captures of the legacy root, the sessions of
//! a report and the archetype lines of a session (shared by `zone_walk_phase3` and
//! `zone_walk_2026_12_04`).

use std::path::{Path, PathBuf};

/// A file below the legacy root (`RO_LEGACY_ROOT`, default `C:/riseonlinepoc`).
pub fn legacy(relative: &str) -> PathBuf {
    let root = std::env::var("RO_LEGACY_ROOT").unwrap_or_else(|_| "C:/riseonlinepoc".to_owned());
    Path::new(&root).join(relative)
}

/// The captures of observation O-0 with zone UDP (offline §0), relative to the legacy root.
pub const CAPTURES: [&str; 7] = [
    "pcap/zone-20261204-141121-multi_00001_20261204141122.pcap",
    "logs/pcap/zone-full-20261204-194822-ALLIFACES_00001_20261204194824.pcap",
    "captures/full-proxy-20261206-190608_00001_20261206190615.pcapng",
    "captures/proxy-20261206-195717_00001_20261206195720.pcapng",
    "captures/session1-game.pcapng",
    "captures/session2-game.pcapng",
    "captures/proxy-20261210-220526_00001_20261210220537.pcapng",
];

/// The numbers after `needle` in `text`, summed: `Relevancy)": 4` adds 4.
pub fn sum_after(text: &str, needle: &str) -> usize {
    text.match_indices(needle)
        .filter_map(|(at, _)| {
            let rest = &text[at + needle.len()..];
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            digits.parse::<usize>().ok()
        })
        .sum()
}

/// The sessions of a `walk-zone` report: the lines of each, the `session` line first.
pub fn sessions(report: &str) -> Vec<Vec<&str>> {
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
pub fn archetype_lines<'a>(session: &[&'a str]) -> Vec<(&'a str, &'a str)> {
    session
        .iter()
        .filter(|l| l.starts_with("    ") && l.contains(", closes {"))
        .filter_map(|l| {
            let (label, _) = l.trim_start().split_once(": opens ")?;
            Some((label, *l))
        })
        .collect()
}

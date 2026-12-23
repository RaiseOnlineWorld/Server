//! The zone TCP inventory of the official captures (Phase 3 Task 15a, T4-G5).
//!
//! The golden test reads the committed inventory
//! (`tests/golden/2026-12-04/phase3/existing/tcp-inventory.toml`: what `ro-pcap walk-tcp` counts
//! in the 14 streams of `docs/phase-3/observation-offline.md` §2, as counts and frame numbers).
//! The `full` test walks the official captures (`RO_LEGACY_ROOT`, default `C:/riseonlinepoc`) and
//! compares every number with it. No test prints a line of a walker report.
//!
//! The same test is the file's generator: it renders the walk in the file's form and compares the
//! text byte for byte. With `RO_PCAP_WRITE_INVENTORY=<path>` set it also writes that text to the
//! path (counts and frame numbers only), before it compares; replace the committed file with it
//! after a change of the walker, and correct `PINNED`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests"
)]

use ro_pcap::walk_tcp;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn legacy(relative: &str) -> PathBuf {
    let root = std::env::var("RO_LEGACY_ROOT").unwrap_or_else(|_| "C:/riseonlinepoc".to_owned());
    Path::new(&root).join(relative)
}

/// The committed inventory: what the walker counts in the 14 streams of
/// `docs/phase-3/observation-offline.md` §2, as counts and frame numbers.
const INVENTORY: &str = "../../tests/golden/2026-12-04/phase3/existing/tcp-inventory.toml";

/// The streams of the inventory, in the order of the document's table.
const TAGS: [&str; 14] = [
    "D4-D", "D4-L", "D6A-V", "D6A-L", "D6B-L1", "D6B-D1", "D6B-L2", "D6B-D2", "S1-D", "S2-D1",
    "S2-D2", "S2-L", "S3-L", "S3-D",
];

/// The numbers the inventory pins: per stream its record count, its count lines, its s2c 0x18
/// flags and its spawn list entries (R-TEST-3: a file that lost a line fails here).
const PINNED: usize = 304;

/// The environment variable that names where the full test writes the inventory it rendered.
const WRITE_TO: &str = "RO_PCAP_WRITE_INVENTORY";

/// The line that begins a stream of the inventory file; the text before the first one (comments,
/// build, description, families) is the file's head.
const STREAM_TABLE: &str = "\n[[stream]]\n";

/// A count with the first and the last frame.
type Counted = (usize, u64, u64);

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Inventory {
    build: String,
    description: String,
    sanitization: String,
    /// The record families of the inventory: direction and opcode (`s2c 0x18`).
    families: Vec<String>,
    stream: Vec<Expected>,
}

/// One stream of the inventory.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Expected {
    tag: String,
    /// The capture, relative to the legacy root.
    capture: String,
    port: u16,
    /// The first and the last frame of the stream's records.
    frames: (u64, u64),
    records: usize,
    client_records: usize,
    /// The s2c 0x18 records by their `state_flag`.
    flags: BTreeMap<String, Counted>,
    /// The spawn list entries by unit type.
    entries: BTreeMap<String, Counted>,
    /// Every count line of a listed family: `s2c 0x34/0x00`.
    counts: BTreeMap<String, Counted>,
}

impl Expected {
    /// The numbers the stream pins.
    fn pinned(&self) -> usize {
        1 + self.counts.len() + self.flags.len() + self.entries.len()
    }
}

/// The text of the committed inventory.
fn committed() -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(INVENTORY)).unwrap()
}

fn inventory() -> Inventory {
    toml::from_str(&committed()).unwrap()
}

/// `[count, first, last]`.
fn triple((count, first, last): &Counted) -> String {
    format!("[{count}, {first}, {last}]")
}

/// An inline table of counts: `{ "1" = [7, 3264, 7155] }` with quoted keys, `{ UnitNpc = [..] }`
/// without.
fn inline(counts: &BTreeMap<String, Counted>, quoted: bool) -> String {
    if counts.is_empty() {
        return "{}".to_owned();
    }
    let items: Vec<String> = counts
        .iter()
        .map(|(key, count)| {
            if quoted {
                format!("\"{key}\" = {}", triple(count))
            } else {
                format!("{key} = {}", triple(count))
            }
        })
        .collect();
    format!("{{ {} }}", items.join(", "))
}

/// One stream of the inventory file as a walk gives it: the stream's name from the inventory
/// (tag, capture, port), every number from the walker.
fn rendered(expected: &Expected, stream: &Walked, families: &[String]) -> String {
    let mut text = format!(
        "{STREAM_TABLE}tag = \"{}\"\ncapture = \"{}\"\nport = {}\nframes = [{}, {}]\nrecords = {}\nclient_records = {}\nflags = {}\nentries = {}\n\n[stream.counts]\n",
        expected.tag,
        expected.capture,
        expected.port,
        stream.frames.0,
        stream.frames.1,
        stream.records,
        stream.client_records,
        inline(&stream.flags, true),
        inline(&stream.entries, false),
    );
    for (what, count) in &stream.counts {
        if families.iter().any(|family| family == opcode_of(what)) {
            let _ = writeln!(text, "\"{what}\" = {}", triple(count));
        }
    }
    text
}

/// One stream of a walker report: its header numbers, its count lines, its spawn list entries by
/// unit type and its s2c 0x18 records by their `state_flag`.
#[derive(Debug, Default, PartialEq, Eq)]
struct Walked {
    port: u16,
    frames: (u64, u64),
    records: usize,
    client_records: usize,
    counts: BTreeMap<String, Counted>,
    entries: BTreeMap<String, Counted>,
    flags: BTreeMap<String, Counted>,
}

/// `(count, first, last)` of `"<count> (<first>..<last>)"`.
fn counted(text: &str) -> Option<Counted> {
    let (count, range) = text.trim().split_once(" (")?;
    let (first, last) = range.strip_suffix(')')?.split_once("..")?;
    Some((count.parse().ok()?, first.parse().ok()?, last.parse().ok()?))
}

/// The number that follows `before` in `line`, up to the next character that is no digit.
fn number_after<T: std::str::FromStr>(line: &str, before: &str) -> Option<T> {
    let rest = line.split_once(before)?.1;
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    rest.get(..end)?.parse().ok()
}

/// One more record at `frame`.
fn bump(counts: &mut BTreeMap<String, Counted>, what: String, frame: u64) {
    let count = counts.entry(what).or_insert((0, frame, frame));
    *count = (count.0 + 1, count.1.min(frame), count.2.max(frame));
}

/// The streams of a walker report. A line that is none of the report's kinds is a panic that
/// names the kind missing, never the line.
fn streams_of(report: &str) -> Vec<Walked> {
    let mut streams: Vec<Walked> = Vec::new();
    let mut zone = false;
    for line in report.lines() {
        if line.starts_with("stream ") {
            // A connection that only begins with a nonce frame has no zone port in its header;
            // it is no stream of the inventory and its lines are not read.
            zone = line.contains(": zone port ");
            if !zone {
                continue;
            }
            let first: u64 = number_after(line, ", frames ").expect("a stream's first frame");
            streams.push(Walked {
                port: number_after(line, ": zone port ").expect("a stream's port"),
                frames: (
                    first,
                    number_after(line, &format!(", frames {first}..")).expect("the last frame"),
                ),
                records: number_after(line, ", ").expect("a stream's record count"),
                client_records: number_after(line, " records (").expect("the client's records"),
                ..Walked::default()
            });
            continue;
        }
        let Some(stream) = streams.last_mut().filter(|_| zone) else {
            continue;
        };
        if let Some(detail) = line.strip_prefix("  frame ") {
            if detail.contains(" s2c 0x18 actor_state_flag_broadcast: ") {
                let frame = number_after(line, "  frame ").expect("a detail line's frame");
                let flag: u8 = number_after(detail, "state_flag: ").expect("the state flag");
                bump(&mut stream.flags, flag.to_string(), frame);
            }
        } else if let Some(entries) = line.strip_prefix("  spawn list entries ") {
            let (unit, numbers) = entries.split_once(": ").expect("an entries line");
            stream.entries.insert(
                unit.to_owned(),
                counted(numbers).expect("the numbers of an entries line"),
            );
        } else if let Some((what, rest)) = line.trim().split_once(": ")
            && line.starts_with("  ")
        {
            let numbers = rest.split(" [").next().unwrap_or_default();
            stream.counts.insert(
                what.to_owned(),
                counted(numbers).expect("the numbers of a count line"),
            );
        }
    }
    streams
}

/// `s2c 0x18` of `s2c 0x18/0x01`.
fn opcode_of(what: &str) -> &str {
    what.split_once('/').map_or(what, |(opcode, _)| opcode)
}

#[test]
fn the_report_lines_are_read_as_counts() {
    let report = "x.pcapng: 2 zone TCP streams, 1 other connections that begin with a nonce frame (counted by first byte only)\na text is shown as its character count; shown as text: tcp:0x03:actor_spawn_full_list, entries (monsters)\nids of players are shown as numbers\n\nstream 0: zone port 27000, 9 records (2 c2s), frames 2..9, bytes after the last whole frame: s2c 0, c2s 0, bytes behind a capture gap: s2c 0, c2s 0\n  s2c 0x12/0x02: 4 (10..40) [a 4]\n\nstream 1: port 51000, no zone login after the nonce frame, 3 records (2 c2s), frames 41..44: counted by first byte, no field and no byte is shown\n  s2c 0x12: 1 (44..44)\n  c2s 0x29: 2 (41..43)\n\nstream 2: zone port 22000, 15 records (3 c2s), frames 50..90, bytes after the last whole frame: s2c 0, c2s 7, bytes behind a capture gap: s2c 0, c2s 0\n  s2c 0x12/0x02: 2 (50..60) [a 2]\n  s2c 0x12/0xee: 3 (55..90) [a 1, open 2]\n  s2c 0x18: 3 (61..88) [actor_state_flag_broadcast 3]\n  c2s 0x06: 1 (70..70) [open 1]\n  spawn list entries UnitNpc: 3 (70..70)\n  spawn list entries UnitPlayer: 2 (70..80)\n  frame 61 s2c 0x18 actor_state_flag_broadcast: ActorStateFlagBroadcast(ActorStateFlagBroadcast { state_flag: 1, actor_id: 5 })\n  frame 70 s2c 0x03/0x05 actor_spawn_full_list: [selector 1 actor_id 5 unit_type UnitNpc nation All]\n  frame 77 s2c 0x18 actor_state_flag_broadcast: ActorStateFlagBroadcast(ActorStateFlagBroadcast { state_flag: 0, actor_id: 5 })\n  frame 88 s2c 0x18 actor_state_flag_broadcast: ActorStateFlagBroadcast(ActorStateFlagBroadcast { state_flag: 1, actor_id: 6 })\n";
    let map = |items: &[(&str, Counted)]| -> BTreeMap<String, Counted> {
        items
            .iter()
            .map(|(what, count)| ((*what).to_owned(), *count))
            .collect()
    };
    assert_eq!(
        streams_of(report),
        [
            Walked {
                port: 27_000,
                frames: (2, 9),
                records: 9,
                client_records: 2,
                counts: map(&[("s2c 0x12/0x02", (4, 10, 40))]),
                ..Walked::default()
            },
            Walked {
                port: 22_000,
                frames: (50, 90),
                records: 15,
                client_records: 3,
                counts: map(&[
                    ("s2c 0x12/0x02", (2, 50, 60)),
                    ("s2c 0x12/0xee", (3, 55, 90)),
                    ("s2c 0x18", (3, 61, 88)),
                    ("c2s 0x06", (1, 70, 70)),
                ]),
                entries: map(&[("UnitNpc", (3, 70, 70)), ("UnitPlayer", (2, 70, 80))]),
                flags: map(&[("0", (1, 77, 77)), ("1", (2, 61, 88))]),
            },
        ]
    );
    assert_eq!(opcode_of("s2c 0x12/0xee"), "s2c 0x12");
    assert_eq!(opcode_of("c2s 0x06"), "c2s 0x06");
    assert_eq!(counted("7 (3..9)"), Some((7, 3, 9)));
    assert_eq!(counted("7 (3)"), None);
}

#[test]
fn a_walked_stream_is_rendered_in_the_form_of_the_inventory_file() {
    let map = |items: &[(&str, Counted)]| -> BTreeMap<String, Counted> {
        items
            .iter()
            .map(|(what, count)| ((*what).to_owned(), *count))
            .collect()
    };
    let expected: Expected = toml::from_str(
        "tag = \"S9-X\"\ncapture = \"captures/x.pcapng\"\nport = 22000\nframes = [1, 2]\nrecords = 3\nclient_records = 1\nflags = {}\nentries = {}\n[counts]\n",
    )
    .unwrap();
    let families = ["c2s 0x06".to_owned(), "s2c 0x18".to_owned()];
    let walked = Walked {
        port: 22_000,
        frames: (50, 90),
        records: 15,
        client_records: 3,
        counts: map(&[
            // Not of a listed family: left out.
            ("s2c 0x12/0x02", (2, 50, 60)),
            ("s2c 0x18", (3, 61, 88)),
            ("c2s 0x06", (1, 70, 70)),
        ]),
        entries: map(&[("UnitNpc", (3, 70, 70)), ("UnitPlayer", (2, 70, 80))]),
        flags: map(&[("0", (1, 77, 77)), ("1", (2, 61, 88))]),
    };
    assert_eq!(
        rendered(&expected, &walked, &families),
        "\n[[stream]]\ntag = \"S9-X\"\ncapture = \"captures/x.pcapng\"\nport = 22000\nframes = [50, 90]\nrecords = 15\nclient_records = 3\nflags = { \"0\" = [1, 77, 77], \"1\" = [2, 61, 88] }\nentries = { UnitNpc = [3, 70, 70], UnitPlayer = [2, 70, 80] }\n\n[stream.counts]\n\"c2s 0x06\" = [1, 70, 70]\n\"s2c 0x18\" = [3, 61, 88]\n"
    );
    let empty = Walked {
        counts: map(&[("s2c 0x18", (1, 5, 5))]),
        ..Walked::default()
    };
    assert!(
        rendered(&expected, &empty, &families)
            .contains("\nflags = {}\nentries = {}\n\n[stream.counts]\n\"s2c 0x18\" = [1, 5, 5]\n")
    );
}

#[test]
fn the_committed_inventory_is_whole() {
    // The file the full test compares with: its 14 streams in the document's order, every count
    // of a listed family, no number that cannot be one, and as many numbers as were written.
    let inventory = inventory();
    assert_eq!(inventory.build, "2026-12-04");
    assert!(!inventory.description.is_empty() && !inventory.sanitization.is_empty());
    let tags: Vec<&str> = inventory.stream.iter().map(|s| s.tag.as_str()).collect();
    assert_eq!(tags, TAGS);
    assert!(!inventory.families.is_empty());
    let mut families = inventory.families.clone();
    families.sort();
    families.dedup();
    assert_eq!(families, inventory.families, "sorted, each once");
    let sane = |(count, first, last): &Counted| *count > 0 && first <= last;
    for stream in &inventory.stream {
        let tag = &stream.tag;
        assert!(stream.frames.0 < stream.frames.1, "{tag}");
        assert!(stream.client_records < stream.records, "{tag}");
        assert!(!stream.counts.is_empty(), "{tag}");
        for (what, count) in &stream.counts {
            assert!(
                inventory.families.iter().any(|f| f == opcode_of(what)),
                "{tag}: {what} is of no listed family"
            );
            assert!(sane(count), "{tag}: {what}");
            assert!(
                stream.frames.0 <= count.1 && count.2 <= stream.frames.1,
                "{tag}: {what}"
            );
        }
        assert!(
            stream
                .flags
                .values()
                .chain(stream.entries.values())
                .all(sane),
            "{tag}"
        );
        // The flags are the s2c 0x18 records, each once.
        let flagged: usize = stream.flags.values().map(|c| c.0).sum();
        let records = stream.counts.get("s2c 0x18").map_or(0, |c| c.0);
        assert_eq!(flagged, records, "{tag}: s2c 0x18");
        assert!(
            stream.entries.keys().all(|unit| unit.starts_with("Unit")),
            "{tag}"
        );
    }
    // The file holds nothing but counts: no address.
    let text = committed();
    assert!(
        !text
            .split(|c: char| !(c.is_ascii_digit() || c == '.'))
            .any(|word| word.split('.').filter(|part| !part.is_empty()).count() == 4),
        "a dotted quad"
    );
    let pinned: usize = inventory.stream.iter().map(Expected::pinned).sum();
    assert_eq!(pinned, PINNED);
}

#[test]
#[ignore = "full data: reads the captures of RO_LEGACY_ROOT (default C:/riseonlinepoc)"]
fn tcp_walk_counts_match_the_offline_inventory() {
    // The walker's report of every stream of the inventory is the committed inventory, in both
    // directions: the stream's record counts, every count line of a listed family with its first
    // and last frame (no line more, no line less), the s2c 0x18 records by their flag, and the
    // spawn list entries of every unit type, each exactly.
    let inventory = inventory();
    let committed = committed();
    let mut reports: BTreeMap<&str, Vec<Walked>> = BTreeMap::new();
    // The walker's stream of each stream of the inventory: the zone stream of its port whose
    // frames overlap the ones the inventory names.
    let mut walked_streams: Vec<(&Expected, Walked)> = Vec::new();
    for expected in &inventory.stream {
        let walked = reports.entry(expected.capture.as_str()).or_insert_with(|| {
            streams_of(&walk_tcp(&legacy(&expected.capture), Some(0..=u64::MAX)).unwrap())
        });
        let at = walked.iter().position(|w| {
            w.port == expected.port
                && w.frames.0 <= expected.frames.1
                && expected.frames.0 <= w.frames.1
        });
        let at = at.unwrap_or_else(|| panic!("{}: no zone stream of the port", expected.tag));
        walked_streams.push((expected, walked.remove(at)));
    }
    // What this walk writes as the inventory file: the committed head, then the streams.
    let (head, _) = committed
        .split_once(STREAM_TABLE)
        .expect("the inventory file has streams");
    let mut written = head.to_owned();
    for (expected, stream) in &walked_streams {
        written.push_str(&rendered(expected, stream, &inventory.families));
    }
    if let Ok(path) = std::env::var(WRITE_TO) {
        std::fs::write(&path, &written).unwrap();
    }
    let mut compared = 0;
    for (expected, stream) in &walked_streams {
        let tag = &expected.tag;
        assert_eq!(stream.frames, expected.frames, "{tag}: frames");
        assert_eq!(
            (stream.records, stream.client_records),
            (expected.records, expected.client_records),
            "{tag}: records"
        );
        let listed: BTreeMap<String, Counted> = stream
            .counts
            .iter()
            .filter(|(what, _)| inventory.families.iter().any(|f| f == opcode_of(what)))
            .map(|(what, count)| (what.clone(), *count))
            .collect();
        // The messages hold counts and frame numbers only.
        assert_eq!(listed, expected.counts, "{tag}: counts");
        assert_eq!(stream.flags, expected.flags, "{tag}: s2c 0x18 by flag");
        assert_eq!(stream.entries, expected.entries, "{tag}: entries");
        compared += expected.pinned();
    }
    // Vacuum guard (R-TEST-3).
    assert_eq!(compared, PINNED);
    // And the file itself is what the walk writes, byte for byte (its form is the generator's).
    assert!(
        written == committed,
        "the committed inventory is not the text this walk renders: write it with {WRITE_TO}"
    );
}

//! The frame manifest of `ro-pcap convert-combat`: which records of which capture make a kill.
//!
//! ```toml
//! build = "2026-12-04"
//! capture = "<capture file name>"
//! tag = "<fixture tag>"
//!
//! [[kill]]
//! id = "K1"
//! spawn = 5586                      # frame of the s2c spawn list that announced the monster
//! records = ["s2c 8774 0x34/0x00", "c2s 8777 0x18/0x01", "s2c 8779 0x06"]
//! ```
//!
//! A manifest of a player's sit (Phase 3 Task 29) holds `[[sit]]` sections instead: an id and the
//! records (the c2s 0x18/0x02, its s2c 0x18 echo, the s2c 0x08 ticks). A manifest of item records
//! (Phase 4 Task 22) holds `[[item]]` sections: an id and the records of one item request and its
//! answer (c2s 0x30 and s2c 0x30/0x01, c2s 0x29/0x00 and s2c 0x29/0x03, c2s 0x29/0x01 and s2c
//! 0x29/0x01). A manifest of byte windows (P11-102, G-P3-33) holds `[[window]]` sections: an id, the
//! records of one record type and `first`, the most records each specification takes (all when
//! absent). A manifest holds one kind of section.
//!
//! A record is named by its direction, the capture frame that completes it and its opcode, with
//! the sub-opcode (the second payload byte) when one is given. A window may name a frame range
//! instead of a frame (`"s2c 10607..18807 0x21"`, both ends included): every record of the opcode
//! the range holds, in capture order, up to `first`. Frame numbers are those of the capture the
//! manifest names; the manifest holds no value of a record.

use ro_protocol::Dir;
use serde::Deserialize;

use crate::convert::ConvertError;
use crate::tcp_walk::Record;

/// The frame manifest.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Manifest {
    /// Build label of the fixtures.
    pub(super) build: String,
    /// File name of the capture the frames belong to.
    pub(super) capture: String,
    /// The fixture's tag: the records go to `combat-<tag>.jsonl`.
    pub(super) tag: String,
    /// The kills, in the order they are written.
    #[serde(default)]
    pub(super) kill: Vec<KillSpec>,
    /// The sits (Phase 3 Task 29), in the order they are written.
    #[serde(default)]
    pub(super) sit: Vec<SitSpec>,
    /// The item requests and their answers (Phase 4 Task 22), in the order they are written.
    #[serde(default)]
    pub(super) item: Vec<ItemSpec>,
    /// The byte windows (P11-102), in the order they are written.
    #[serde(default)]
    pub(super) window: Vec<WindowSpec>,
}

/// One byte window of the manifest (P11-102): records of one type, by frame or frame range.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct WindowSpec {
    /// The window's id (`W1`).
    pub(super) id: String,
    /// `"<dir> <frame>[..<frame>] <opcode>[/<sub>]"`.
    pub(super) records: Vec<String>,
    /// The most records each specification takes, in capture order; `None` = all it names.
    #[serde(default)]
    pub(super) first: Option<usize>,
}

/// One item request of the manifest and its answer (Phase 4 Task 22).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ItemSpec {
    /// The request's id (`I1`).
    pub(super) id: String,
    /// `"<dir> <frame> <opcode>[/<sub>]"`.
    pub(super) records: Vec<String>,
}

/// One sit of the manifest: a player's sit and its regeneration ticks.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SitSpec {
    /// The sit's id (`S1`).
    pub(super) id: String,
    /// `"<dir> <frame> <opcode>[/<sub>]"`.
    pub(super) records: Vec<String>,
}

/// One kill of the manifest.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct KillSpec {
    /// The kill's id (`K1`).
    pub(super) id: String,
    /// Frame of the s2c spawn list that announced the monster.
    pub(super) spawn: u64,
    /// `"<dir> <frame> <opcode>[/<sub>]"`.
    pub(super) records: Vec<String>,
}

/// A parsed record specification.
#[derive(Debug, Clone, Copy)]
pub(super) struct Spec {
    dir: Dir,
    /// The first frame named.
    frame: u64,
    /// The last frame named: `frame` for a single frame.
    last: u64,
    opcode: u8,
    sub: Option<u8>,
}

/// A manifest error: a fixed reason, never a value.
pub(super) fn bad(reason: &'static str) -> ConvertError {
    ConvertError::BadRecord {
        file: "manifest",
        line: 0,
        reason,
    }
}

/// Whether `text` can be a bare TOML key and a file name part: the tag and the kill ids become
/// table names and keys of `fixtures.toml`.
pub(super) fn bare_key(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn hex_byte(text: &str) -> Option<u8> {
    u8::from_str_radix(text.strip_prefix("0x")?, 16).ok()
}

impl Spec {
    /// Parses `"<dir> <frame> <opcode>[/<sub>]"`, or with a frame range `<first>..<last>`.
    pub(super) fn parse(text: &str) -> Result<Self, ConvertError> {
        let mut parts = text.split_whitespace();
        let dir = match parts.next() {
            Some("c2s") => Dir::C2S,
            Some("s2c") => Dir::S2C,
            _ => return Err(bad("a record names no direction")),
        };
        let frames = parts.next().ok_or_else(|| bad("a record names no frame"))?;
        let (frame, last) = match frames.split_once("..") {
            Some((first, last)) => (first.parse::<u64>().ok(), last.parse::<u64>().ok()),
            None => {
                let frame = frames.parse::<u64>().ok();
                (frame, frame)
            }
        };
        let (Some(frame), Some(last)) = (frame, last) else {
            return Err(bad("a record names no frame"));
        };
        if last < frame {
            return Err(bad("a record's frame range ends before it begins"));
        }
        let code = parts
            .next()
            .ok_or_else(|| bad("a record names no opcode"))?;
        if parts.next().is_some() {
            return Err(bad("a record has more than three parts"));
        }
        let (opcode, sub) = match code.split_once('/') {
            Some((opcode, sub)) => (
                hex_byte(opcode),
                Some(hex_byte(sub).ok_or_else(|| bad("a record's sub-opcode is not 0xNN"))?),
            ),
            None => (hex_byte(code), None),
        };
        Ok(Self {
            dir,
            frame,
            last,
            opcode: opcode.ok_or_else(|| bad("a record's opcode is not 0xNN"))?,
            sub,
        })
    }

    /// Whether the specification names a frame range rather than one frame.
    pub(super) const fn is_range(&self) -> bool {
        self.last != self.frame
    }

    /// Whether `record` is one the specification names.
    pub(super) fn matches(&self, record: &Record) -> bool {
        record.dir == self.dir
            && (self.frame..=self.last).contains(&record.frame)
            && record.payload.first() == Some(&self.opcode)
            && self
                .sub
                .is_none_or(|sub| record.payload.get(1) == Some(&sub))
    }
}

impl Manifest {
    /// Reads and checks a manifest text.
    pub(super) fn parse(text: &str) -> Result<Self, ConvertError> {
        let manifest: Self = toml::from_str(text).map_err(|_| bad("not a frame manifest"))?;
        if !bare_key(&manifest.tag) {
            return Err(bad("the tag is not a plain name"));
        }
        let kinds = [
            manifest.kill.is_empty(),
            manifest.sit.is_empty(),
            manifest.item.is_empty(),
            manifest.window.is_empty(),
        ]
        .iter()
        .filter(|empty| !**empty)
        .count();
        if kinds != 1 {
            return Err(bad(
                "a manifest holds kills, sits, item records or windows, one kind and at least one",
            ));
        }
        // A frame range names records of a window only: a kill, a sit and an item pair name their records one by one.
        let one_by_one = manifest
            .kill
            .iter()
            .map(|k| &k.records)
            .chain(manifest.sit.iter().map(|s| &s.records))
            .chain(manifest.item.iter().map(|i| &i.records));
        for records in one_by_one {
            for text in records {
                if Spec::parse(text)?.is_range() {
                    return Err(bad("only a window names a frame range"));
                }
            }
        }
        if manifest.window.iter().any(|w| w.first == Some(0)) {
            return Err(bad("a window takes at least one record"));
        }
        let mut ids: Vec<&str> = manifest
            .kill
            .iter()
            .map(|k| k.id.as_str())
            .chain(manifest.sit.iter().map(|s| s.id.as_str()))
            .chain(manifest.item.iter().map(|i| i.id.as_str()))
            .chain(manifest.window.iter().map(|w| w.id.as_str()))
            .collect();
        if ids.iter().any(|id| !bare_key(id)) {
            return Err(bad("a kill id is not a plain name"));
        }
        ids.sort_unstable();
        if ids.windows(2).any(|pair| pair.first() == pair.get(1)) {
            return Err(bad("two kills share an id"));
        }
        Ok(manifest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(dir: Dir, frame: u64, payload: &[u8]) -> Record {
        Record {
            dir,
            frame,
            payload: payload.to_vec(),
            enveloped: false,
            ciphered: false,
        }
    }

    #[test]
    fn a_specification_names_direction_frame_opcode_and_sub_opcode() {
        let spec = Spec::parse("s2c 8779 0x15/0x02").unwrap();
        assert!(spec.matches(&record(Dir::S2C, 8779, &[0x15, 0x02, 0x01])));
        assert!(!spec.matches(&record(Dir::C2S, 8779, &[0x15, 0x02])));
        assert!(!spec.matches(&record(Dir::S2C, 8780, &[0x15, 0x02])));
        assert!(!spec.matches(&record(Dir::S2C, 8779, &[0x15, 0x03])));
        assert!(!spec.matches(&record(Dir::S2C, 8779, &[0x15])));
        // Without a sub-opcode the second byte is not looked at.
        let spec = Spec::parse("c2s 36244 0x06").unwrap();
        assert!(spec.matches(&record(Dir::C2S, 36244, &[0x06, 0x01, 0x01])));
        assert!(spec.matches(&record(Dir::C2S, 36244, &[0x06])));
        for text in [
            "",
            "s2c",
            "s2c 12",
            "both 12 0x06",
            "s2c x 0x06",
            "s2c 12 6",
            "s2c 12 0x06/2",
            "s2c 12 0x06 0x01",
            "s2c 12 0x100",
            "s2c 12..11 0x06",
            "s2c 12.. 0x06",
            "s2c ..12 0x06",
        ] {
            assert!(Spec::parse(text).is_err(), "{text}");
        }
    }

    /// P11-102: a window names a frame range, both ends included; a single frame is no range.
    #[test]
    fn a_window_names_a_frame_range() {
        let spec = Spec::parse("s2c 100..200 0x21").unwrap();
        assert!(spec.is_range());
        for (frame, inside) in [
            (99, false),
            (100, true),
            (150, true),
            (200, true),
            (201, false),
        ] {
            assert_eq!(
                spec.matches(&record(Dir::S2C, frame, &[0x21, 0x01])),
                inside,
                "{frame}"
            );
        }
        assert!(!spec.matches(&record(Dir::C2S, 150, &[0x21])));
        assert!(!Spec::parse("s2c 100..100 0x21").unwrap().is_range());
        assert!(!Spec::parse("s2c 100 0x21").unwrap().is_range());
        let window = "build = \"b\"\ncapture = \"c.pcapng\"\ntag = \"windows\"\n[[window]]\nid = \"W1\"\nrecords = [\"s2c 1..9 0x21\"]\nfirst = 2\n";
        let parsed = Manifest::parse(window).unwrap();
        assert_eq!(parsed.window.first().and_then(|w| w.first), Some(2));
        assert!(Manifest::parse(&window.replace("first = 2", "first = 0")).is_err());
        assert!(Manifest::parse(&format!("{window}[[sit]]\nid = \"S1\"\nrecords = []\n")).is_err());
        // A kill names its records one by one.
        let kill = "build = \"b\"\ncapture = \"c.pcapng\"\ntag = \"k\"\n[[kill]]\nid = \"K1\"\nspawn = 1\nrecords = [\"s2c 1..9 0x06\"]\n";
        assert!(Manifest::parse(kill).is_err());
        assert!(Manifest::parse(&kill.replace("1..9", "9")).is_ok());
    }

    #[test]
    fn a_manifest_needs_plain_names_and_distinct_kill_ids() {
        let text = |tag: &str, first: &str, second: &str| {
            format!(
                "build = \"b\"\ncapture = \"c.pcapng\"\ntag = \"{tag}\"\n[[kill]]\nid = \"{first}\"\nspawn = 1\nrecords = []\n[[kill]]\nid = \"{second}\"\nspawn = 1\nrecords = []\n"
            )
        };
        assert!(Manifest::parse(&text("d6b", "K1", "K2")).is_ok());
        assert!(Manifest::parse(&text("d6b", "K1", "K1")).is_err());
        assert!(Manifest::parse(&text("d.6b", "K1", "K2")).is_err());
        assert!(Manifest::parse(&text("d6b", "K 1", "K2")).is_err());
        assert!(Manifest::parse(&text("", "K1", "K2")).is_err());
        assert!(Manifest::parse("build = \"b\"\ncapture = \"c\"\ntag = \"t\"\n").is_err());
        assert!(Manifest::parse(&format!("{}extra = 1\n", text("t", "K1", "K2"))).is_err());
        // A manifest of sits (Task 29); kills and sits are not mixed, ids stay distinct.
        let sits = "build = \"b\"\ncapture = \"c.pcapng\"\ntag = \"sit\"\n[[sit]]\nid = \"S1\"\nrecords = []\n";
        assert_eq!(Manifest::parse(sits).unwrap().sit.len(), 1);
        let mixed = format!("{sits}[[kill]]\nid = \"K1\"\nspawn = 1\nrecords = []\n");
        assert!(Manifest::parse(&mixed).is_err());
        let twice = format!("{sits}[[sit]]\nid = \"S1\"\nrecords = []\n");
        assert!(Manifest::parse(&twice).is_err());
        // A manifest of item records (Phase 4 Task 22): not mixed with sits or kills.
        let items = "build = \"b\"\ncapture = \"c.pcapng\"\ntag = \"items\"\n[[item]]\nid = \"I1\"\nrecords = []\n";
        assert_eq!(Manifest::parse(items).unwrap().item.len(), 1);
        assert!(Manifest::parse(&format!("{items}[[sit]]\nid = \"S1\"\nrecords = []\n")).is_err());
        assert!(
            Manifest::parse(&format!(
                "{items}[[kill]]\nid = \"K1\"\nspawn = 1\nrecords = []\n"
            ))
            .is_err()
        );
        assert!(Manifest::parse(&format!("{items}[[item]]\nid = \"I1\"\nrecords = []\n")).is_err());
    }
}

//! No numeric id of a real character, account or clan stands in a committed fixture or in the code
//! (gap G-P8-06, Phase 8 Task 28a; R-SEC-1).
//!
//! The converters replace every id they know before they write a fixture, and scan their output for
//! the originals of their own run. That leaves two holes, which this binary closes:
//!
//! - an id that one converter did not know (a merchant's owner in an RPC parameter, a title owner),
//!   or one that a person copied into a test text or a comment by hand;
//! - a fixture or a test written later, by a converter or by hand, that nobody scanned.
//!
//! The `full` test reads the identities the Node prototype decoded from the recordings (its `data`
//! folder below `RO_LEGACY_ROOT`, by default `C:/riseonlinepoc`, G-P8-04): the identity properties of
//! every walked actor open (`PlayerID`, the title owners, the owner clans), the actors of its TCP
//! world (`playerCharacterId`, `playerClanId`), the replicated states (`PlayerID`, the owner clans)
//! and its character and account seeds. Each id of [`SMALLEST_ID`] and above that is not a round
//! hundred, a power of two or one below it is looked for
//!
//! - as a decimal word in every text of every fixture under `tests/golden/` (JSON strings and
//!   numbers, JSON inside strings, the ASCII of every hexadecimal payload), and in every line of
//!   every `.rs` file of `crates/` and `tools/`;
//! - as a little-endian 4-byte value at every byte offset of the byte-oriented TCP payloads (the
//!   compressed spawn lists are not inflated: their converter scans the inflated frame itself).
//!
//! It is not looked for at every bit offset of the UDP bit streams: there a 5- or 6-digit id matches
//! unrelated bits about as often as a random number of the same length does (a control with random
//! numbers gave the same counts). The UDP identities are checked at their positions by the `full` test
//! of `ro-pcap::udp_convert`.
//!
//! The TOML tables of the fixtures are not read: they hold frame numbers and counts, which coincide
//! with ids by chance. A failure names the file, the line, the field and the offset, never the value.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests"
)]

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use serde_json::Value;

/// Ids below this are not looked for: four-digit numbers are levels, prices, item counts and
/// coordinates everywhere, so such a check would fail on chance alone.
const SMALLEST_ID: u64 = 10_000;

/// The longest decimal word an id can be (`u32::MAX` has ten digits).
const LONGEST_WORD: usize = 10;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn golden() -> PathBuf {
    root().join("tests/golden")
}

/// The `data` folder of the prototype checkout (full data, R-TEST-2: missing fails):
/// `RO_LEGACY_ROOT`, by default `C:/riseonlinepoc` (G-P8-04).
fn prototype_data() -> PathBuf {
    std::env::var_os("RO_LEGACY_ROOT")
        .filter(|v| !v.is_empty())
        .map_or_else(|| PathBuf::from("C:/riseonlinepoc"), PathBuf::from)
        .join("data")
}

/// An id worth looking for: a whole number from [`SMALLEST_ID`] up that fits a `u32`, is not a round
/// hundred and not a power of two or one below it. Such numbers are constants and sentinels somewhere
/// in the code (`i32::MAX` stands in a walked title field of nobody), whoever's id one of them also is.
fn worth(n: i64) -> Option<u64> {
    let n = u64::try_from(n).ok()?;
    let constant = n % 100 == 0 || n.is_power_of_two() || (n + 1).is_power_of_two();
    (n >= SMALLEST_ID && n <= u64::from(u32::MAX) && !constant).then_some(n)
}

/// Every value under one of `keys` (a key that ends with one of them), anywhere in `v`.
fn collect(v: &Value, keys: &[&str], out: &mut BTreeSet<u64>) {
    match v {
        Value::Object(map) => {
            for (k, x) in map {
                if keys.iter().any(|key| k.ends_with(key))
                    && let Some(n) = x.as_i64().and_then(worth)
                {
                    out.insert(n);
                }
                collect(x, keys, out);
            }
        }
        Value::Array(items) => {
            for x in items {
                collect(x, keys, out);
            }
        }
        _ => {}
    }
}

/// An identity property of a walked actor open: the player id (a merchant's owner as well), a title
/// owner, an owner clan.
fn is_identity_property(cmd: &str) -> bool {
    let name = cmd.rsplit('.').next().unwrap_or(cmd);
    name == "PlayerID" || name.starts_with("Title") || name.contains("OwnerClan")
}

fn json_lines(path: &Path) -> Vec<Value> {
    std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

fn json_file(path: &Path) -> Value {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap()
}

/// The ids the prototype decoded from the recordings. Kept in memory only, never printed.
fn originals() -> BTreeSet<u64> {
    let data = prototype_data();
    let mut out = BTreeSet::new();
    for open in json_lines(&data.join("pcap-actor-opens-walk.jsonl")) {
        for field in open["fields"].as_array().into_iter().flatten() {
            if is_identity_property(field["cmd"].as_str().unwrap_or_default())
                && let Some(n) = field["value"].as_i64().and_then(worth)
            {
                out.insert(n);
            }
        }
    }
    collect(
        &json_file(&data.join("tcp-world-actors.json")),
        &["playerCharacterId", "playerClanId"],
        &mut out,
    );
    for state in json_lines(&data.join("world-actor-repstate.jsonl")) {
        collect(&state, &["PlayerID", "OwnerClanId"], &mut out);
    }
    for seed in ["character-records.json", "account-store.seed.json"] {
        collect(
            &json_file(&data.join(seed)),
            &["charId", "userId"],
            &mut out,
        );
    }
    out
}

/// The decimal words of `text` with their offsets: runs of 5 to [`LONGEST_WORD`] digits that touch no
/// letter, digit, `_` or `.` on either side and no `-` before (a negative number is a coordinate).
fn decimal_words(text: &str) -> Vec<(usize, u64)> {
    let bytes = text.as_bytes();
    let joins = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'.';
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if !bytes[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        let before = start.checked_sub(1).map(|p| bytes[p]);
        let after = bytes.get(i).copied();
        let len = i - start;
        if (5..=LONGEST_WORD).contains(&len)
            && !before.is_some_and(|b| joins(b) || b == b'-')
            && !after.is_some_and(joins)
            && let Ok(n) = text[start..i].parse::<u64>()
        {
            out.push((start, n));
        }
    }
    out
}

fn is_hex(s: &str) -> bool {
    s.len() >= 8 && s.len().is_multiple_of(2) && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The bytes as text: ASCII stays, every other byte becomes a space.
fn ascii(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&b| {
            if b.is_ascii_graphic() {
                char::from(b)
            } else {
                ' '
            }
        })
        .collect()
}

/// One scan over texts, JSON values and byte payloads. `hits` holds places, never values.
struct Scan<'a> {
    ids: &'a BTreeSet<u64>,
    little_endian: HashSet<[u8; 4]>,
    hits: Vec<String>,
    /// Texts, numbers and payloads looked at (vacuum guard).
    read: usize,
}

impl<'a> Scan<'a> {
    fn new(ids: &'a BTreeSet<u64>) -> Self {
        let little_endian = ids
            .iter()
            .filter_map(|&n| u32::try_from(n).ok())
            .map(u32::to_le_bytes)
            .collect();
        Self {
            ids,
            little_endian,
            hits: Vec::new(),
            read: 0,
        }
    }

    fn text(&mut self, at: &str, text: &str) {
        self.read += 1;
        for (offset, n) in decimal_words(text) {
            if self.ids.contains(&n) {
                self.hits.push(format!("{at}: a decimal word at {offset}"));
            }
        }
    }

    /// A payload: its ASCII for decimal words; with `as_values` also every 4 bytes as a
    /// little-endian value.
    fn bytes(&mut self, at: &str, bytes: &[u8], as_values: bool) {
        self.text(at, &ascii(bytes));
        if as_values {
            for (offset, window) in bytes.windows(4).enumerate() {
                if let Ok(w) = <[u8; 4]>::try_from(window)
                    && self.little_endian.contains(&w)
                {
                    self.hits
                        .push(format!("{at}: a 4-byte value at byte {offset}"));
                }
            }
        }
    }

    /// A JSON value of a fixture record. `source_ref` names a recording and its frame, not a person.
    fn value(&mut self, at: &str, path: &str, v: &Value, as_values: bool) {
        match v {
            Value::Object(map) => {
                for (k, x) in map {
                    if k != "source_ref" {
                        self.value(at, &format!("{path}.{k}"), x, as_values);
                    }
                }
            }
            Value::Array(items) => {
                for (i, x) in items.iter().enumerate() {
                    self.value(at, &format!("{path}[{i}]"), x, as_values);
                }
            }
            Value::String(s) => {
                let place = format!("{at} {path}");
                if is_hex(s) {
                    self.bytes(&place, &hex::decode(s).unwrap(), as_values);
                }
                if !is_hex(s) || s.bytes().all(|b| b.is_ascii_digit()) {
                    self.text(&place, s);
                }
                if (s.starts_with('{') || s.starts_with('['))
                    && let Ok(inner) = serde_json::from_str::<Value>(s)
                {
                    self.value(at, &format!("{path}<json>"), &inner, false);
                }
            }
            Value::Number(n) => {
                self.read += 1;
                if n.as_u64().is_some_and(|n| self.ids.contains(&n)) {
                    self.hits.push(format!("{at} {path}: a number"));
                }
            }
            Value::Bool(_) | Value::Null => {}
        }
    }
}

/// The fixtures whose payloads are byte-oriented TCP records: every 4 bytes are looked at as a value.
fn is_tcp_fixture(rel: &str) -> bool {
    rel.ends_with("tcp-frames.jsonl")
        || rel.ends_with("tcp-gate-text.jsonl")
        || rel.ends_with("phase8/tcp-rows.jsonl")
        || rel.contains("/combat-")
}

fn files_below(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
        let path = entry.unwrap().path();
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        if path.is_dir() {
            if name != "target" && !name.starts_with('.') {
                files_below(&path, ext, out);
            }
        } else if path.extension().is_some_and(|e| e == ext) {
            out.push(path);
        }
    }
}

fn relative(path: &Path) -> String {
    path.strip_prefix(root())
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// Scans every JSON and JSON-lines fixture under `tests/golden/`; returns how many files it read.
fn scan_fixtures(scan: &mut Scan<'_>) -> usize {
    let mut files = Vec::new();
    files_below(&golden(), "jsonl", &mut files);
    files_below(&golden(), "json", &mut files);
    for path in &files {
        let rel = relative(path);
        let tcp = is_tcp_fixture(&rel);
        let before = scan.read;
        if rel.ends_with(".jsonl") {
            for (i, record) in json_lines(path).iter().enumerate() {
                scan.value(&format!("{rel}:{}", i + 1), "", record, tcp);
            }
        } else {
            scan.value(&rel, "", &json_file(path), tcp);
        }
        // Vacuum guard per file: a fixture whose records the scan does not reach is a new shape.
        assert!(scan.read > before, "{rel}: nothing read");
    }
    files.len()
}

/// Scans every line of every `.rs` file of `crates/` and `tools/`; returns how many files it read.
fn scan_code(scan: &mut Scan<'_>) -> usize {
    let mut files = Vec::new();
    files_below(&root().join("crates"), "rs", &mut files);
    files_below(&root().join("tools"), "rs", &mut files);
    for path in &files {
        let rel = relative(path);
        let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{rel}: {e}"));
        for (i, line) in text.lines().enumerate() {
            scan.text(&format!("{rel}:{}", i + 1), line);
        }
    }
    files.len()
}

#[test]
fn a_planted_id_is_found_in_texts_numbers_and_payloads() {
    let id: u64 = 734_219;
    let ids = BTreeSet::from([id]);
    let le = hex::encode(u32::try_from(id).unwrap().to_le_bytes());
    let mut scan = Scan::new(&ids);
    scan.text("a", "self 734219 = plan");
    scan.text("b", "the cell (-734219, 5)");
    scan.text("c", "item_734219 or 734219a or 1.734219");
    scan.value(
        "d",
        "",
        &serde_json::json!({
            "id": 734_219,
            "body": "{\"userid\":734219}",
            "payload_hex": format!("0102{le}03"),
            "source_ref": "x.pcap#734219",
        }),
        true,
    );
    scan.value(
        "e",
        "",
        &serde_json::json!({ "hex": format!("0102{le}03") }),
        false,
    );
    let places: BTreeSet<&str> = scan
        .hits
        .iter()
        .map(|h| h.split(':').next().unwrap())
        .collect();
    // `a`; `d` four times (the number, the text holding JSON, the number inside it, the 4-byte
    // value); `b`, `c`, the frame number and the payload read without values do not count.
    assert_eq!(scan.hits.len(), 5, "{:?}", scan.hits);
    assert_eq!(
        places,
        BTreeSet::from([
            "a",
            "d .body",
            "d .body<json>.userid",
            "d .id",
            "d .payload_hex"
        ])
    );
    assert!(
        scan.hits.iter().all(|h| !h.contains("734219")),
        "a place shows the value"
    );
}

#[test]
fn decimal_words_skip_joined_and_negative_numbers() {
    let words: Vec<u64> = decimal_words("12345 a12345 12345b -12345 1.12345 (98765) 1234")
        .into_iter()
        .map(|(_, n)| n)
        .collect();
    assert_eq!(words, [12_345, 98_765]);
}

#[test]
fn every_fixture_and_source_file_is_read() {
    let none = BTreeSet::new();
    let mut scan = Scan::new(&none);
    let fixtures = scan_fixtures(&mut scan);
    let code = scan_code(&mut scan);
    // Vacuum guard: the golden tree holds 31 JSON fixtures today, the workspace far more sources.
    assert!(fixtures >= 31, "{fixtures} fixture files");
    assert!(code >= 1_000, "{code} source files");
    assert!(scan.hits.is_empty());
}

#[test]
#[ignore = "full data: reads the data folder of RO_LEGACY_ROOT (default C:/riseonlinepoc)"]
fn no_known_identity_number_stands_in_the_fixtures_or_the_code() {
    let ids = originals();
    // Vacuum guard: the walk alone decodes several hundred merchant owners and title owners.
    assert!(ids.len() >= 300, "only {} ids read", ids.len());
    let mut scan = Scan::new(&ids);
    scan_fixtures(&mut scan);
    scan_code(&mut scan);
    // Places only: the values are identities and are never printed.
    assert!(
        scan.hits.is_empty(),
        "{} known ids stand in the repository:\n{}",
        scan.hits.len(),
        scan.hits.join("\n")
    );
}

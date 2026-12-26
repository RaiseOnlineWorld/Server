//! Helpers for the legacy converter tests.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    dead_code,
    reason = "test helpers; not every test binary uses all of them"
)]

use ro_codegen::legacy::enums::{EnumImport, convert_enums};
use ro_codegen::legacy::tcp::{TcpImport, convert_tcp};
use ro_codegen::model::{EnumDef, TcpField, TcpMessage, TcpOpcode};

use super::fx;

pub fn legacy(name: &str) -> String {
    std::fs::read_to_string(fx("legacy").join(name)).unwrap()
}

pub fn sample_enums() -> EnumImport {
    convert_enums(
        &legacy("dump-enums-sample.jsonl"),
        "dump-enums-sample.jsonl",
    )
    .unwrap()
}

pub fn all_enums(import: &EnumImport) -> Vec<EnumDef> {
    import.files.values().flatten().cloned().collect()
}

pub fn find<'a>(import: &'a EnumImport, name: &str) -> (&'a str, &'a EnumDef) {
    import
        .files
        .iter()
        .find_map(|(file, enums)| {
            enums
                .iter()
                .find(|e| e.name == name)
                .map(|e| (file.as_str(), e))
        })
        .unwrap_or_else(|| panic!("enum {name} missing"))
}

pub fn sample_tcp() -> TcpImport {
    convert_tcp(
        &legacy("tcp-field-matrix-sample.json"),
        &all_enums(&sample_enums()),
    )
    .unwrap()
}

pub fn opcode(import: &TcpImport, id: u8) -> &TcpOpcode {
    import
        .opcodes
        .iter()
        .find(|o| o.id == id)
        .unwrap_or_else(|| panic!("opcode {id:#04x} missing"))
}

pub fn message<'a>(import: &'a TcpImport, id: u8, name: &str) -> &'a TcpMessage {
    opcode(import, id)
        .sub_opcodes
        .iter()
        .find(|m| m.name == name)
        .unwrap_or_else(|| panic!("message {name} missing"))
}

pub fn field<'a>(fields: &'a [TcpField], name: &str) -> &'a TcpField {
    fields
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("field {name} missing"))
}

pub fn names(fields: &[TcpField]) -> Vec<&str> {
    fields.iter().map(|f| f.name.as_str()).collect()
}

// ---------------------------------------------------------------- rerun comparison

/// Keys every record keeps by hand and the rerun comparison never looks at: the user decisions on
/// records (`decision`, `decision_reason`, K85) and the implementation matrix keys (`phase`,
/// `impl`, K112, Task 39b; the import writes the capture-derived Phase 1 marks as `phase`;
/// `refusal` and `never_sent`, K219 (7)).
pub const MATRIX_KEYS: [&str; 6] = [
    "decision",
    "decision_reason",
    "phase",
    "impl",
    "refusal",
    "never_sent",
];

/// The keys that identify a record within its table, in the order they make up its id.
const ID_KEYS: [&str; 6] = ["class", "name", "id", "sub_id", "direction", "when"];

/// The records of a catalog file in file order: `(path, keys)`. A record is a `[[a.b]]` table; its
/// path is its parent's path, `/`, the last header segment and its id keys in brackets
/// (`/opcode[0x03]/sub_opcodes[0x01 "c2s"]/fields["selector"]`); a second record with the same path
/// gets `#2`, `#3`. Keys are `key = value` lines at the start of a line; indented lines and a
/// closing `]` continue the value of the key before them. Comments and blank lines are skipped.
/// [`MATRIX_KEYS`] are left out; a `source` is compared without the owning-phase note Task 39b
/// appended (" Owning phase …") and without a final period.
pub fn records(text: &str) -> Vec<(String, std::collections::BTreeMap<String, String>)> {
    use std::collections::BTreeMap;
    // (depth, last header segment, keys) of every table, in file order.
    let mut tables: Vec<(usize, String, BTreeMap<String, String>)> = Vec::new();
    let mut key = String::new();
    for line in text.lines() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(header) = line
            .strip_prefix("[[")
            .and_then(|rest| rest.trim_end().strip_suffix("]]"))
        {
            let depth = header.split('.').count();
            let segment = header.rsplit('.').next().unwrap_or(header).to_owned();
            tables.push((depth, segment, BTreeMap::new()));
            continue;
        }
        let Some((_, _, keys)) = tables.last_mut() else {
            continue;
        };
        if !line.starts_with([' ', ']'])
            && let Some((k, v)) = line.split_once(" = ")
        {
            key = k.trim().to_owned();
            keys.insert(key.clone(), v.to_owned());
            continue;
        }
        if let Some(value) = keys.get_mut(&key) {
            value.push('\n');
            value.push_str(line);
        }
    }
    let mut stack: Vec<String> = Vec::new();
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    let mut out = Vec::new();
    for (depth, segment, mut keys) in tables {
        let id: Vec<&str> = ID_KEYS
            .iter()
            .filter_map(|k| keys.get(*k).map(String::as_str))
            .collect();
        stack.truncate(depth.saturating_sub(1));
        let parent = stack.last().cloned().unwrap_or_default();
        let mut path = format!("{parent}/{segment}[{}]", id.join(" "));
        let n = seen.entry(path.clone()).or_insert(0);
        *n += 1;
        if *n > 1 {
            path = format!("{path}#{n}");
        }
        stack.push(path.clone());
        for k in MATRIX_KEYS {
            keys.remove(k);
        }
        if let Some(source) = keys.get_mut("source") {
            let cut = match source.find(" Owning phase ") {
                Some(at) => source.get(..at).unwrap_or(source).to_owned(),
                None => source.strip_suffix('"').unwrap_or(source).to_owned(),
            };
            *source = cut.strip_suffix('.').unwrap_or(&cut).to_owned();
        }
        out.push((path, keys));
    }
    out
}

/// Every difference between an imported and a committed catalog file, one entry per
/// `<file> | <record path> | <key>` (`<record>` when the record exists on one side only).
pub fn differences(
    file: &str,
    imported: &str,
    committed: &str,
) -> std::collections::BTreeSet<String> {
    use std::collections::{BTreeMap, BTreeSet};
    let ours: BTreeMap<String, BTreeMap<String, String>> = records(imported).into_iter().collect();
    let theirs: BTreeMap<String, BTreeMap<String, String>> =
        records(committed).into_iter().collect();
    let mut out = BTreeSet::new();
    for path in ours.keys().chain(theirs.keys()) {
        match (ours.get(path), theirs.get(path)) {
            (Some(a), Some(b)) => {
                for k in a.keys().chain(b.keys()) {
                    if a.get(k) != b.get(k) {
                        out.insert(format!("{file} | {path} | {k}"));
                    }
                }
            }
            _ => {
                out.insert(format!("{file} | {path} | <record>"));
            }
        }
    }
    out
}

/// The committed allow-list of hand edits (`tests/fixtures/legacy/hand-edits.txt`): the commits
/// it may cite (`# commit <id>: <what>` lines) and its entries (`<file> | <path> | <key> | <commit>`),
/// each entry citing a listed commit. Panics on a malformed line, an uncited commit or a duplicate.
pub fn hand_edits(text: &str) -> std::collections::BTreeSet<String> {
    use std::collections::{BTreeMap, BTreeSet};
    let mut commits: BTreeMap<&str, &str> = BTreeMap::new();
    let mut entries = BTreeSet::new();
    for (n, line) in text.lines().enumerate() {
        if let Some(rest) = line.strip_prefix("# commit ") {
            let (id, what) = rest
                .split_once(": ")
                .unwrap_or_else(|| panic!("line {}: {line}", n + 1));
            assert!(
                commits.insert(id, what).is_none(),
                "commit {id} listed twice"
            );
            continue;
        }
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.rsplitn(2, " | ").collect();
        let [commit, entry] = parts.as_slice() else {
            panic!("line {}: {line}", n + 1);
        };
        assert!(
            commits.contains_key(commit),
            "line {}: commit {commit} is not listed in the header",
            n + 1
        );
        assert_eq!(entry.split(" | ").count(), 3, "line {}: {line}", n + 1);
        assert!(
            entries.insert((*entry).to_owned()),
            "line {}: duplicate {entry}",
            n + 1
        );
    }
    entries
}

/// The differences must be exactly the listed hand edits: an unlisted difference (importer drift
/// or an untraced hand edit) and a listed edit that no longer differs both fail.
pub fn assert_only_hand_edits(
    actual: &std::collections::BTreeSet<String>,
    listed: &std::collections::BTreeSet<String>,
) {
    let unlisted: Vec<&String> = actual.difference(listed).collect();
    let stale: Vec<&String> = listed.difference(actual).collect();
    assert!(
        unlisted.is_empty() && stale.is_empty(),
        "differences not in the hand-edit list ({}):\n{}\nlisted edits that no longer differ ({}):\n{}",
        unlisted.len(),
        unlisted
            .iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        stale.len(),
        stale
            .iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join("\n"),
    );
}

/// Writes the differences of a rerun, one per line, to `<CARGO_TARGET_TMPDIR>/hand-edits.<name>.actual.txt`:
/// the unwrapped source for updating the hand-edit list after a traced catalog edit.
pub fn write_actual(name: &str, actual: &std::collections::BTreeSet<String>) {
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("hand-edits.{name}.actual.txt"));
    let text: String = actual.iter().map(|e| format!("{e}\n")).collect();
    std::fs::write(&path, text).unwrap();
    eprintln!(
        "rerun differences: {} ({} entries)",
        path.display(),
        actual.len()
    );
}

/// The committed hand-edit list of the rerun tests.
pub fn committed_hand_edits() -> std::collections::BTreeSet<String> {
    hand_edits(&legacy("hand-edits.txt"))
}

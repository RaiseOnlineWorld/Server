//! Splitting two versions of a snapshot file into tables and rows, and matching the rows.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

use serde::Deserialize;
use serde::de::IgnoredAny;
use serde_json::Value;

use super::files::{Line, read_line, read_text, row_error, unmatched_lines};
use super::rows::{RowDiff, RowNote, compare, name_of};
use super::{Presence, TABLE_PREFIXES, TableDiff, readers, schema};
use crate::error::ImportError;
use crate::mapping::{Mapping, ValueSource};
use crate::paths::matches_pattern;
use crate::snapshot::{FileEntry, Snapshot};

/// The keys of files whose mapping names no client column as its key.
static FILE_KEYS: [(&str, &[&str]); 4] = [
    ("data/database/monster-info.jsonl", &["rowKey"]),
    (
        "data/worldmap/worldmap-pois.jsonl",
        &["map", "layer", "sourceId", "identifier"],
    ),
    (
        "dump_ram_MMOCraftInfoLevel_ExpLevel.jsonl",
        &["_object", "_index"],
    ),
    ("dump_ram_CLASS_REDUCE.jsonl", &["_load_index"]),
];

/// Usual names of an id column, for a table nothing else is known about.
static ID_COLUMNS: [&str; 6] = ["ID", "Id", "id", "iNum", "Num", "_key"];

/// The characters of a row that stands for itself in a key.
const KEY_CHARS: usize = 160;

type Side<'a> = (&'a Snapshot, &'a FileEntry);

/// What tells which columns identify a row.
pub(super) struct KeySource<'a> {
    pub mappings: &'a [Mapping],
    pub schema: &'a schema::Tables,
}

/// One row of a table, or one export of a package.
struct Row {
    key: String,
    /// The class of the export; empty for a row.
    class: String,
    value: Value,
}

/// The tables of a file that differ. `None`: a kind of file this module cannot read. An empty list:
/// the files hold the same values in another form or order.
pub(super) fn diff_file(
    old: Side<'_>,
    new: Side<'_>,
    keys: &KeySource<'_>,
) -> Result<Option<Vec<TableDiff>>, ImportError> {
    let file = old.1.path.as_str();
    let extension = file.rsplit_once('.').map_or("", |(_, extension)| extension);
    let found = match extension {
        "jsonl" => diff_lines(old, new, keys)?,
        "json" => {
            let rows = |side: Side<'_>| -> Result<Vec<Row>, ImportError> {
                let text = read_text(side.0, side.1)?;
                let value =
                    serde_json::from_str(&text).map_err(|e| row_error(file, e.line(), e))?;
                Ok(document_rows(value))
            };
            let table = table_name(file).to_owned();
            table_diff(file, table, rows(old)?, rows(new)?, keys.mappings)
                .into_iter()
                .collect()
        }
        "ini" => {
            let rows = |side: Side<'_>| -> Result<Vec<Row>, ImportError> {
                Ok(ini_rows(&read_text(side.0, side.1)?))
            };
            let table = table_name(file).to_owned();
            table_diff(file, table, rows(old)?, rows(new)?, keys.mappings)
                .into_iter()
                .collect()
        }
        _ => return Ok(None),
    };
    Ok(Some(found))
}

/// The table a file holds: its name without directory, extension and the prefix of its origin.
fn table_name(file: &str) -> &str {
    let name = file.rsplit_once('/').map_or(file, |(_, name)| name);
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    TABLE_PREFIXES
        .iter()
        .find_map(|prefix| stem.strip_prefix(prefix))
        .unwrap_or(stem)
}

/// The beginning of a package line; the rest is not kept.
#[derive(Deserialize)]
struct PackageHead {
    path: String,
    #[serde(default)]
    exports: Option<IgnoredAny>,
    #[serde(default, rename = "classDefaults")]
    class_defaults: Option<IgnoredAny>,
}

fn diff_lines(
    old: Side<'_>,
    new: Side<'_>,
    keys: &KeySource<'_>,
) -> Result<Vec<TableDiff>, ImportError> {
    let file = old.1.path.as_str();
    let (old_lines, new_lines) = unmatched_lines(old, new)?;
    let first = match (old_lines.first(), new_lines.first()) {
        (Some(line), _) => read_line(old, *line)?,
        (None, Some(line)) => read_line(new, *line)?,
        (None, None) => return Ok(Vec::new()),
    };
    if package_path(&first).is_some() {
        return diff_packages((old, old_lines), (new, new_lines), keys.mappings);
    }
    let read = |side: Side<'_>, lines: &[Line]| -> Result<Vec<Value>, ImportError> {
        lines.iter().map(|line| parse(side, *line)).collect()
    };
    let (old_rows, new_rows) = (read(old, &old_lines)?, read(new, &new_lines)?);
    let columns = key_columns(file, keys, old_rows.iter().chain(&new_rows));
    let keyed = |rows: Vec<Value>| -> Vec<Row> {
        rows.into_iter()
            .map(|value| Row {
                key: row_key(&value, columns.as_deref()),
                class: String::new(),
                value,
            })
            .collect()
    };
    let table = table_name(file).to_owned();
    let found = table_diff(file, table, keyed(old_rows), keyed(new_rows), keys.mappings);
    Ok(found.into_iter().collect())
}

fn parse(side: Side<'_>, line: Line) -> Result<Value, ImportError> {
    let text = read_line(side, line)?;
    serde_json::from_slice(&text).map_err(|e| row_error(&side.1.path, line.number, e))
}

/// The path of a package line; `None` for a row.
fn package_path(line: &[u8]) -> Option<String> {
    let head: PackageHead = serde_json::from_slice(line).ok()?;
    (head.exports.is_some() || head.class_defaults.is_some()).then_some(head.path)
}

/// The packages of the unmatched lines, in pairs. One pair at a time is read, because a level is tens
/// of megabytes.
fn diff_packages(
    old: (Side<'_>, Vec<Line>),
    new: (Side<'_>, Vec<Line>),
    mappings: &[Mapping],
) -> Result<Vec<TableDiff>, ImportError> {
    let paths = |(side, lines): &(Side<'_>, Vec<Line>)| {
        let mut found: BTreeMap<String, VecDeque<Line>> = BTreeMap::new();
        for line in lines {
            let text = read_line(*side, *line)?;
            let path = package_path(&text)
                .ok_or_else(|| row_error(&side.1.path, line.number, "not a package line"))?;
            found.entry(path).or_default().push_back(*line);
        }
        Ok::<_, ImportError>(found)
    };
    let (mut old_paths, mut new_paths) = (paths(&old)?, paths(&new)?);
    let file = old.0.1.path.as_str();
    let all: BTreeSet<String> = old_paths.keys().chain(new_paths.keys()).cloned().collect();
    let mut out = Vec::new();
    for path in all {
        let mut a = old_paths.remove(&path).unwrap_or_default();
        let mut b = new_paths.remove(&path).unwrap_or_default();
        loop {
            let (a, b) = (a.pop_front(), b.pop_front());
            if a.is_none() && b.is_none() {
                break;
            }
            let rows = |side: Side<'_>, line: Option<Line>| -> Result<Vec<Row>, ImportError> {
                line.map_or(Ok(Vec::new()), |line| Ok(package_rows(parse(side, line)?)))
            };
            let presence = match (a, b) {
                (None, _) => Presence::Added,
                (_, None) => Presence::Removed,
                _ => Presence::Both,
            };
            let (old_rows, new_rows) = (rows(old.0, a)?, rows(new.0, b)?);
            let table = game_path(&path);
            let found = table_diff(file, table.clone(), old_rows, new_rows, mappings);
            // An added package without rows is still an added package.
            let found = match (found, presence) {
                (None, Presence::Both) => continue,
                (Some(found), _) => found,
                (None, _) => TableDiff {
                    readers: readers::of_package(mappings, file, &table, &BTreeSet::new()),
                    ..empty_diff(file, table)
                },
            };
            out.push(TableDiff { presence, ..found });
        }
    }
    Ok(out)
}

/// `/Game/MMO/X` for `RiseOnline/Content/MMO/X.uasset`: the form the mappings name a package in.
fn game_path(path: &str) -> String {
    let stem = [".uasset", ".umap"]
        .iter()
        .find_map(|extension| path.strip_suffix(extension))
        .unwrap_or(path);
    if let Some(rest) = stem.strip_prefix("RiseOnline/Content/") {
        return format!("/Game/{rest}");
    }
    if let Some((plugin, rest)) = stem
        .strip_prefix("RiseOnline/Plugins/")
        .and_then(|rest| rest.split_once("/Content/"))
    {
        let plugin = plugin.rsplit('/').next().unwrap_or(plugin);
        return format!("/{plugin}/{rest}");
    }
    stem.to_owned()
}

/// The rows of a package: the rows of its data tables, every other export, every class default, and
/// what else its line holds.
fn package_rows(package: Value) -> Vec<Row> {
    let Value::Object(package) = package else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    for (name, value) in package {
        match (name.as_str(), value) {
            ("path", _) => {}
            ("exports" | "classDefaults", Value::Array(items)) => {
                rows.extend(items.into_iter().flat_map(export_rows));
            }
            (_, value) => rows.push(Row {
                key: format!("({name})"),
                class: String::new(),
                value,
            }),
        }
    }
    rows
}

fn export_rows(mut export: Value) -> Vec<Row> {
    let text = |key: &str| export.get(key).and_then(Value::as_str).map(str::to_owned);
    let class = text("Type").or_else(|| text("class")).unwrap_or_default();
    let name = text("Name")
        .or_else(|| text("name"))
        .or_else(|| text("objectPath"))
        .unwrap_or_default();
    let outer = text("outer").or_else(|| {
        let outer = export.get("Outer")?.get("ObjectName")?.as_str()?;
        Some(outer.to_owned())
    });
    let data = export.as_object_mut().and_then(|e| e.remove("Rows"));
    let mut rows = Vec::new();
    let mut own_key = match outer {
        Some(outer) if !outer.is_empty() => format!("{outer}/{name}"),
        _ => name,
    };
    if let Some(Value::Object(data)) = data {
        own_key = format!("(settings of {own_key})");
        rows.extend(data.into_iter().map(|(key, value)| Row {
            key,
            class: class.clone(),
            value,
        }));
    }
    rows.push(Row {
        key: own_key,
        class,
        value: export,
    });
    rows
}

/// The top-level keys of a JSON document.
fn document_rows(document: Value) -> Vec<Row> {
    let row = |key: String, value| Row {
        key,
        class: String::new(),
        value,
    };
    match document {
        Value::Object(object) => object.into_iter().map(|(k, v)| row(k, v)).collect(),
        other => vec![row("(document)".to_owned(), other)],
    }
}

/// The keys of an ini file by section; a key given several times is a list.
fn ini_rows(text: &str) -> Vec<Row> {
    let mut section = String::new();
    let mut found: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(';') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            name.clone_into(&mut section);
            continue;
        }
        let (key, value) = line.split_once('=').unwrap_or((line, ""));
        found
            .entry(format!("[{section}] {}", key.trim()))
            .or_default()
            .push(Value::String(value.trim().to_owned()));
    }
    found
        .into_iter()
        .map(|(key, mut values)| Row {
            key,
            class: String::new(),
            value: match values.len() {
                1 => values.remove(0),
                _ => Value::Array(values),
            },
        })
        .collect()
}

/// The columns that identify a row, if anything says so and every row has them.
fn key_columns<'v>(
    file: &str,
    keys: &KeySource<'_>,
    rows: impl Iterator<Item = &'v Value> + Clone,
) -> Option<Vec<String>> {
    let usable = |columns: &Vec<String>| {
        !columns.is_empty()
            && rows
                .clone()
                .all(|row| columns.iter().all(|c| row.get(c).is_some()))
    };
    let owned =
        |columns: &[&str]| -> Vec<String> { columns.iter().map(|c| (*c).to_owned()).collect() };
    let table = table_name(file);
    let by_file = FILE_KEYS
        .iter()
        .filter(|(name, _)| *name == file)
        .map(|(_, columns)| owned(columns));
    let by_schema = keys
        .schema
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case(table))
        .map(|(_, table)| table.primary_key.clone());
    let by_name = ID_COLUMNS.iter().map(|column| owned(&[*column]));
    by_file
        .chain(mapping_keys(file, keys.mappings))
        .chain(by_schema)
        .chain(by_name)
        .find(usable)
}

/// The client columns behind the key of every mapping that reads the rows of `file` as they are.
fn mapping_keys(file: &str, mappings: &[Mapping]) -> Vec<Vec<String>> {
    let reads = |m: &&Mapping| {
        m.sources
            .iter()
            .any(|s| s.extractor.is_none() && s.files.iter().any(|p| matches_pattern(p, file)))
    };
    mappings
        .iter()
        .filter(reads)
        .filter_map(|m| {
            m.key_columns()
                .map(|c| match &c.value {
                    ValueSource::Key { name, .. } => Some(name.clone()),
                    _ => None,
                })
                .collect()
        })
        .collect()
}

fn row_key(row: &Value, columns: Option<&[String]>) -> String {
    match columns {
        Some(columns) => columns
            .iter()
            .map(|column| match row.get(column) {
                Some(Value::String(text)) => text.clone(),
                Some(other) => other.to_string(),
                None => String::new(),
            })
            .collect::<Vec<_>>()
            .join("/"),
        None => row.to_string(),
    }
}

fn empty_diff(file: &str, table: String) -> TableDiff {
    TableDiff {
        file: file.to_owned(),
        table,
        presence: Presence::Both,
        classes: BTreeSet::new(),
        added: Vec::new(),
        removed: Vec::new(),
        changed: Vec::new(),
        readers: Vec::new(),
    }
}

/// Matches the rows of a table by key; rows with the same key in their order. `None` when every row
/// has the same values.
fn table_diff(
    file: &str,
    table: String,
    old: Vec<Row>,
    new: Vec<Row>,
    mappings: &[Mapping],
) -> Option<TableDiff> {
    let mut out = empty_diff(file, table);
    let mut waiting: HashMap<String, VecDeque<usize>> = HashMap::new();
    for (index, row) in new.iter().enumerate() {
        waiting.entry(row.key.clone()).or_default().push_back(index);
    }
    let mut matched = vec![false; new.len()];
    for row in &old {
        let partner = waiting.get_mut(&row.key).and_then(VecDeque::pop_front);
        let Some((index, now)) = partner.and_then(|i| new.get(i).map(|now| (i, now))) else {
            out.classes.insert(row.class.clone());
            out.removed.push(note(row));
            continue;
        };
        if let Some(flag) = matched.get_mut(index) {
            *flag = true;
        }
        let fields = compare(&row.value, &now.value);
        if !fields.is_empty() {
            out.classes.insert(now.class.clone());
            out.changed.push(RowDiff {
                row: note(now),
                fields,
            });
        }
    }
    for (row, _) in new.iter().zip(&matched).filter(|(_, matched)| !**matched) {
        out.classes.insert(row.class.clone());
        out.added.push(note(row));
    }
    if out.added.is_empty() && out.removed.is_empty() && out.changed.is_empty() {
        return None;
    }
    out.classes.remove("");
    out.readers = if out.classes.is_empty() {
        readers::of_file(mappings, file)
    } else {
        readers::of_package(mappings, file, &out.table, &out.classes)
    };
    Some(out)
}

fn note(row: &Row) -> RowNote {
    let key = match row.key.char_indices().nth(KEY_CHARS) {
        Some((end, _)) => format!("{}…", row.key.get(..end).unwrap_or(&row.key)),
        None => row.key.clone(),
    };
    RowNote {
        key,
        name: name_of(&row.value),
    }
}

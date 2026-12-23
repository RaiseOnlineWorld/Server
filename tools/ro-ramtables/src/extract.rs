//! Extraction of all configured tables from one dump: container walk, decoding, column mapping to the
//! schema, merging, sorting and the completeness checks recorded in the inventory.

use std::collections::BTreeSet;

use crate::build::{BuildSpec, ContainerKind, MapKey, TableSpec};
use crate::columns::{column_entries, int_of, is_default};
use crate::error::{Error, Result};
use crate::inventory::{Checks, Entry, Inventory, NULL_NOTE, Status};
use crate::minidump::Minidump;
use crate::reflect::Layout;
use crate::schema::{Schema, Table};
use crate::sources::{RawRow, read_raw};
use crate::ue::Ue;
use crate::value::Value;

/// Name of the column that carries the TMap key of `load_index` maps whose key column is lost.
pub const LOAD_INDEX_COLUMN: &str = "_load_index";
/// Row name column of data tables.
pub const ROW_NAME_COLUMN: &str = "_row_name";
/// Owner object column of object arrays.
pub const OBJECT_COLUMN: &str = "_object";
/// Array position column of object arrays.
pub const INDEX_COLUMN: &str = "_index";

/// One extracted table.
#[derive(Debug, Clone)]
pub struct Extracted {
    /// Inventory entry.
    pub entry: Entry,
    /// Rows, sorted by key.
    pub rows: Vec<Value>,
}

/// Checks that the dump holds the module the build file describes.
pub fn check_module(dump: &Minidump, spec: &BuildSpec) -> Result<()> {
    let m = dump
        .module(&spec.module.name)
        .ok_or_else(|| Error::Build(format!("the dump has no module {}", spec.module.name)))?;
    if m.time_date_stamp != spec.module.time_date_stamp || m.size != spec.module.size_of_image {
        return Err(Error::Build(format!(
            "module {} has TimeDateStamp {:#x} and SizeOfImage {:#x}; the build file expects {:#x} and {:#x}",
            m.name,
            m.time_date_stamp,
            m.size,
            spec.module.time_date_stamp,
            spec.module.size_of_image
        )));
    }
    Ok(())
}

/// Extracts every table of `spec`. Table-level failures are recorded in the entry, not returned.
pub fn extract_all(
    dump: &Minidump,
    dump_name: &str,
    spec: &BuildSpec,
    schema: &Schema,
) -> Result<(Inventory, Vec<Extracted>)> {
    check_module(dump, spec)?;
    let ue = Ue::new(dump, &spec.ue);
    let mut out = Vec::new();
    for t in &spec.tables {
        out.push(extract_table(&ue, t, schema));
    }
    if spec.tables.iter().any(|t| t.anchor.is_some()) {
        for (name, result) in crate::anchor::verify_anchors(dump, spec)? {
            let Some(x) = out.iter_mut().find(|x| x.entry.name == name) else {
                continue;
            };
            match result {
                Ok(evidence) => x.entry.checks.anchor = Some(format!("ok: {evidence}")),
                Err(reason) => {
                    x.entry.checks.anchor = Some(format!("FAILED: {reason}"));
                    if matches!(x.entry.status, Status::Extracted | Status::Empty) {
                        x.entry.status = Status::CheckFailed;
                    }
                }
            }
        }
    }
    let mut entries: Vec<Entry> = out.iter().map(|e| e.entry.clone()).collect();
    let configured: BTreeSet<&str> = spec.tables.iter().map(|t| t.name.as_str()).collect();
    for t in &schema.tables {
        if configured.contains(t.name.as_str()) {
            continue;
        }
        let evidence = spec
            .unloaded
            .iter()
            .find(|u| u.name == t.name)
            .map(|u| u.evidence.clone());
        entries.push(Entry {
            name: t.name.clone(),
            sqlite: true,
            status: if evidence.is_some() {
                Status::NotLoaded
            } else {
                Status::Error
            },
            rows: 0,
            container: None,
            containers: Vec::new(),
            element: None,
            key: Vec::new(),
            query: None,
            columns: Vec::new(),
            columns_not_loaded: t.columns.iter().map(|c| c.name.clone()).collect(),
            members_without_column: Vec::new(),
            checks: Checks::default(),
            error: evidence
                .is_none()
                .then(|| "schema table is neither configured nor listed as unloaded".to_owned()),
            note: evidence,
        });
    }
    let inventory = Inventory {
        build: spec.build.clone(),
        dump: dump_name.to_owned(),
        tables: entries,
        null_note: NULL_NOTE.to_owned(),
    };
    Ok((inventory, out))
}

fn blank_entry(t: &TableSpec) -> Entry {
    Entry {
        name: t.name.clone(),
        sqlite: t.sqlite,
        status: Status::Error,
        rows: 0,
        container: Some(format!("{:?}", t.container)),
        containers: Vec::new(),
        element: None,
        key: t.key.clone(),
        query: t.query.clone(),
        columns: Vec::new(),
        columns_not_loaded: Vec::new(),
        members_without_column: Vec::new(),
        checks: Checks::default(),
        error: None,
        note: t.note.clone(),
    }
}

/// Extracts one table; an error is recorded in the returned entry.
pub fn extract_table(ue: &Ue<'_>, t: &TableSpec, schema: &Schema) -> Extracted {
    let mut entry = blank_entry(t);
    match extract_inner(ue, t, schema, &mut entry) {
        Ok(rows) => Extracted { entry, rows },
        Err(e) => {
            entry.status = Status::Error;
            entry.error = Some(e.to_string());
            Extracted {
                entry,
                rows: Vec::new(),
            }
        }
    }
}

fn extract_inner(
    ue: &Ue<'_>,
    t: &TableSpec,
    schema: &Schema,
    entry: &mut Entry,
) -> Result<Vec<Value>> {
    let table = if t.sqlite {
        Some(
            schema
                .table(&t.name)
                .ok_or_else(|| Error::Build(format!("{} is not a table of the schema", t.name)))?,
        )
    } else {
        None
    };
    let (layout, raw) = read_raw(ue, t, entry)?;
    // Map key meaning.
    if matches!(t.container, ContainerKind::Map | ContainerKind::ShardedMap) {
        entry.checks.map_key_mismatches = map_key_mismatches(t, &layout, &raw, entry);
    }
    let rows_read = raw.len() as u64;
    let declared: u64 = entry.containers.iter().map(|c| c.declared).sum();
    entry.checks.count_matches = rows_read == declared;
    let expected_excess = t.loader_counter_excess.as_ref().map_or(0, |e| e.rows);
    entry.checks.loader_counter_mismatches = entry
        .containers
        .iter()
        .filter(|c| {
            c.loader_counter.is_some_and(|n| {
                i128::from(n) != i128::from(c.declared) + i128::from(expected_excess)
            })
        })
        .count() as u64;
    let mut tagged = Vec::with_capacity(raw.len());
    for r in raw {
        let container = r.container;
        tagged.push((container, shape_row(t, table, &layout, r, entry)?));
    }
    let (mut rows, merged, repeats) = merge_across_containers(tagged);
    entry.checks.rows_merged_across_containers = merged;
    entry.checks.repeats_within_container = repeats;
    if let Some(table) = table {
        entry.columns_not_loaded = table
            .columns
            .iter()
            .filter(|c| {
                !layout
                    .fields
                    .iter()
                    .any(|f| f.name.eq_ignore_ascii_case(&c.name))
            })
            .map(|c| c.name.clone())
            .collect();
    }
    let key = effective_key(t);
    rows.sort_by(|a, b| {
        for k in &key {
            let o = a
                .get(k)
                .unwrap_or(&Value::Null)
                .sort_cmp(b.get(k).unwrap_or(&Value::Null));
            if o.is_ne() {
                return o;
            }
        }
        a.to_json().cmp(&b.to_json())
    });
    // Rows that share the key with a different row (exact repeats are not key conflicts).
    entry.checks.duplicate_keys = rows
        .windows(2)
        .filter(|w| matches!(w, [a, b] if a != b && key.iter().all(|k| a.get(k) == b.get(k))))
        .count() as u64;
    entry.columns = column_entries(t, table, &layout, &rows);
    entry.rows = rows.len() as u64;
    entry.key = key;
    entry.checks.empty_mismatch = rows.is_empty() != t.expect_empty;
    let ok = entry.checks.count_matches
        && entry.checks.map_key_mismatches == 0
        && entry.checks.loader_counter_mismatches == 0
        && !entry.checks.empty_mismatch
        && entry.checks.duplicate_keys == 0
        && entry.checks.nonzero_members_without_column == 0;
    entry.status = match (ok, rows.is_empty()) {
        (false, _) => Status::CheckFailed,
        (true, true) => Status::Empty,
        (true, false) => Status::Extracted,
    };
    Ok(rows)
}

/// Merges rows that several containers of the table hold (the client's storage overlap) and keeps
/// exact repeats inside one container. A row's output count is its largest count in any one container.
/// Returns the rows, the rows merged away and the repeats kept.
fn merge_across_containers(tagged: Vec<(usize, Value)>) -> (Vec<Value>, u64, u64) {
    let mut by_row: std::collections::BTreeMap<
        String,
        (Value, std::collections::BTreeMap<usize, u64>),
    > = std::collections::BTreeMap::new();
    for (container, row) in tagged {
        let slot = by_row
            .entry(row.to_json())
            .or_insert_with(|| (row, std::collections::BTreeMap::new()));
        *slot.1.entry(container).or_default() += 1;
    }
    let (mut merged, mut repeats) = (0u64, 0u64);
    let mut rows = Vec::new();
    for (row, counts) in by_row.into_values() {
        let total: u64 = counts.values().sum();
        let keep = counts.values().copied().max().unwrap_or(0);
        merged += total - keep;
        repeats += keep.saturating_sub(1);
        for _ in 0..keep {
            rows.push(row.clone());
        }
    }
    (rows, merged, repeats)
}

fn effective_key(t: &TableSpec) -> Vec<String> {
    if !t.key.is_empty() {
        return t.key.clone();
    }
    match t.container {
        ContainerKind::Datatable => vec![ROW_NAME_COLUMN.to_owned()],
        ContainerKind::ObjectArray => vec![OBJECT_COLUMN.to_owned(), INDEX_COLUMN.to_owned()],
        _ => Vec::new(),
    }
}

fn map_key_mismatches(t: &TableSpec, layout: &Layout, raw: &[RawRow], entry: &Entry) -> u64 {
    match t.map_key {
        MapKey::Column => {
            let Some(first) = layout.fields.first() else {
                return raw.len() as u64;
            };
            raw.iter()
                .filter_map(|r| r.map_key.map(|k| (r, k)))
                .filter(|(r, k)| !matches!(r.value.get(&first.name), Some(v) if int_of(v) == Some(i64::from(*k))))
                .count() as u64
        }
        MapKey::LoadIndex => {
            // Keys of each container must be exactly 0..n-1.
            let mut bad = 0u64;
            let mut start = 0usize;
            for c in &entry.containers {
                let n = usize::try_from(c.read).unwrap_or(0);
                let mut keys: Vec<i64> = raw
                    .iter()
                    .skip(start)
                    .take(n)
                    .filter_map(|r| r.map_key.map(i64::from))
                    .collect();
                keys.sort_unstable();
                bad += keys.iter().zip(0i64..).filter(|(k, i)| *k != i).count() as u64;
                start += n;
            }
            bad
        }
    }
}

fn shape_row(
    t: &TableSpec,
    table: Option<&Table>,
    layout: &Layout,
    r: RawRow,
    entry: &mut Entry,
) -> Result<Value> {
    let Value::Object(members) = r.value else {
        return Err(Error::Build(format!(
            "{}: decoded row is not an object",
            t.name
        )));
    };
    let mut out = r.prefix;
    match table {
        Some(table) => {
            for c in &table.columns {
                if let Some((_, v)) = members
                    .iter()
                    .find(|(m, _)| m.eq_ignore_ascii_case(&c.name))
                {
                    out.push((c.name.clone(), v.clone()));
                }
            }
            for f in &layout.fields {
                if table.column_ci(&f.name).is_none() {
                    if !entry.members_without_column.contains(&f.name) {
                        entry.members_without_column.push(f.name.clone());
                    }
                    if members.iter().any(|(m, v)| *m == f.name && !is_default(v)) {
                        entry.checks.nonzero_members_without_column += 1;
                    }
                }
            }
            if t.emit_load_index {
                out.push((
                    LOAD_INDEX_COLUMN.to_owned(),
                    r.map_key.map_or(Value::Null, |k| Value::Int(i64::from(k))),
                ));
            }
        }
        None => out.extend(members),
    }
    Ok(Value::Object(out))
}

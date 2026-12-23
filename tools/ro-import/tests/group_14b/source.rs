//! Source rows of the snapshot, stored rows and the catalog enums, for the group tests.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use ro_db::PgPool;
use ro_import::mapping::{Mapping, ValueSource};
use ro_import::value::ColumnType;
use serde_json::{Map, Value};

use super::common::texts;

/// `true` if the file name `name` matches `pattern`, where `*` matches any text (mapping format 3).
fn matches(pattern: &str, name: &str) -> bool {
    match pattern.split_once('*') {
        None => pattern == name,
        Some((head, tail)) => {
            name.len() >= head.len() + tail.len() && name.starts_with(head) && name.ends_with(tail)
        }
    }
}

/// The one source row of the table whose JSON key `key_source` equals `key`, read from the snapshot
/// files of the mapping's single source block.
pub fn row(snapshot: &Path, mapping: &Mapping, key_source: &str, key: i64) -> Map<String, Value> {
    assert_eq!(mapping.sources.len(), 1, "{}", mapping.target);
    let mut found = Vec::new();
    let mut files = 0;
    for pattern in &mapping.sources[0].files {
        assert!(!pattern.contains('/'), "{pattern}");
        for entry in fs::read_dir(snapshot).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name().into_string().unwrap();
            if !matches(pattern, &name) {
                continue;
            }
            files += 1;
            for line in fs::read_to_string(entry.path()).unwrap().lines() {
                let Value::Object(object) = serde_json::from_str(line).unwrap() else {
                    panic!("{name}: not an object");
                };
                if object.get(key_source).and_then(Value::as_i64) == Some(key) {
                    found.push(object);
                }
            }
        }
    }
    assert!(files > 0, "{}: no source file", mapping.target);
    assert_eq!(found.len(), 1, "{} {key_source} = {key}", mapping.target);
    found.remove(0)
}

/// The stored row of `mapping.target` whose `key_column` is `key`, as a JSON object.
pub async fn stored_row(
    pool: &PgPool,
    mapping: &Mapping,
    key_column: &str,
    key: i64,
) -> Map<String, Value> {
    let rows = texts(
        pool,
        &format!(
            "SELECT to_jsonb(t)::text FROM {} t WHERE {key_column} = {key}",
            mapping.target
        ),
    )
    .await;
    assert_eq!(rows.len(), 1, "{} {key_column} = {key}", mapping.target);
    match serde_json::from_str(&rows[0]).unwrap() {
        Value::Object(object) => object,
        other => panic!("{other}"),
    }
}

/// Asserts that every column of the stored row equals its source value; returns the number compared.
pub fn assert_same_row(
    mapping: &Mapping,
    source: &Map<String, Value>,
    stored: &Map<String, Value>,
) -> usize {
    assert_eq!(
        stored.len(),
        mapping.columns.len(),
        "{}: columns of the table",
        mapping.target
    );
    let mut compared = 0;
    for column in &mapping.columns {
        let ValueSource::Key { name, .. } = &column.value else {
            panic!("{}.{}: {:?}", mapping.target, column.target, column.value);
        };
        let expected = source
            .get(name)
            .unwrap_or_else(|| panic!("source has no {name}"));
        let actual = stored
            .get(&column.target)
            .unwrap_or_else(|| panic!("table has no {}", column.target));
        assert!(
            same(column.ty, expected, actual),
            "{}.{} (Rise: {name}): source {expected}, table {actual}",
            mapping.target,
            column.target
        );
        compared += 1;
    }
    compared
}

/// Equal as values of `ty`: integers exactly, `real` as the same 32-bit float, text and booleans exactly.
fn same(ty: ColumnType, expected: &Value, actual: &Value) -> bool {
    match ty {
        ColumnType::SmallInt | ColumnType::Integer | ColumnType::BigInt => {
            expected.as_i64().is_some() && expected.as_i64() == actual.as_i64()
        }
        ColumnType::Real => match (expected.as_f64(), actual.as_f64()) {
            #[allow(
                clippy::cast_possible_truncation,
                reason = "the column is a 32-bit float: both sides are compared as one"
            )]
            (Some(e), Some(a)) => (e as f32).to_bits() == (a as f32).to_bits(),
            _ => false,
        },
        ColumnType::Text => expected.as_str().is_some() && expected.as_str() == actual.as_str(),
        ColumnType::Boolean => {
            expected.as_bool().is_some() && expected.as_bool() == actual.as_bool()
        }
        other => panic!("no imported column of this group has type {other:?}"),
    }
}

/// Every enum of the catalog (`catalog/enums/**/*.toml`) with the values of its members.
pub fn catalog_enums(dir: &Path) -> BTreeMap<String, BTreeSet<i64>> {
    let mut enums = BTreeMap::new();
    let mut pending = vec![dir.to_owned()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            if path.extension().and_then(|e| e.to_str()) != Some("toml") {
                continue;
            }
            let table: toml::Table = fs::read_to_string(&path).unwrap().parse().unwrap();
            let Some(list) = table.get("enum").and_then(toml::Value::as_array) else {
                continue;
            };
            for entry in list {
                let name = entry["name"].as_str().unwrap().to_owned();
                let values = entry["values"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| v["value"].as_integer().unwrap())
                    .collect();
                enums.insert(name, values);
            }
        }
    }
    assert!(enums.len() > 100, "{} enums in the catalog", enums.len());
    enums
}

//! The source side of the group 14e checks, read without the import: rows of the plain JSONL files of the
//! snapshot, the stored rows, the catalog enums, and a column-by-column comparison.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use ro_db::PgPool;
use ro_import::mapping::{Mapping, ValueSource};
use ro_import::value::ColumnType;
use serde_json::{Map, Value};

use super::common::texts;

pub type Object = Map<String, Value>;

/// Every row of the snapshot file `file` (one JSON object per line).
pub fn rows(snapshot: &Path, file: &str) -> Vec<Object> {
    fs::read_to_string(snapshot.join(file))
        .unwrap_or_else(|e| panic!("{file}: {e}"))
        .lines()
        .map(|line| match serde_json::from_str(line).unwrap() {
            Value::Object(row) => row,
            other => panic!("{file}: {other}"),
        })
        .collect()
}

/// The one source row of the mapping's single file whose source keys equal `key` (source key, value).
pub fn row(snapshot: &Path, mapping: &Mapping, key: &[(&str, i64)]) -> Object {
    assert_eq!(mapping.sources.len(), 1, "{}", mapping.target);
    let files = &mapping.sources[0].files;
    assert_eq!(files.len(), 1, "{}", mapping.target);
    let found: Vec<Object> = rows(snapshot, &files[0])
        .into_iter()
        .filter(|r| {
            key.iter()
                .all(|(name, value)| r.get(*name).and_then(Value::as_i64) == Some(*value))
        })
        .collect();
    // a repeated row that collapse_identical drops is equal in every key, so the first one stands for it
    assert!(!found.is_empty(), "{} {key:?}", mapping.target);
    assert!(
        found.iter().all(|r| *r == found[0]),
        "{} {key:?}: {} different rows",
        mapping.target,
        found.len()
    );
    found[0].clone()
}

/// The stored row of `mapping.target` whose key columns (in key order) hold `key`.
pub async fn stored_row(pool: &PgPool, mapping: &Mapping, key: &[i64]) -> Object {
    assert_eq!(key.len(), mapping.key.len(), "{}", mapping.target);
    let condition = mapping
        .key
        .iter()
        .zip(key)
        .map(|(column, value)| format!("{column} = {value}"))
        .collect::<Vec<_>>()
        .join(" AND ");
    let rows = texts(
        pool,
        &format!(
            "SELECT to_jsonb(t)::text FROM {} t WHERE {condition}",
            mapping.target
        ),
    )
    .await;
    assert_eq!(rows.len(), 1, "{} {key:?}", mapping.target);
    match serde_json::from_str(&rows[0]).unwrap() {
        Value::Object(row) => row,
        other => panic!("{other}"),
    }
}

/// Asserts that every column of the stored row equals its source value; returns the number compared.
pub fn assert_same_row(mapping: &Mapping, source: &Object, stored: &Object) -> usize {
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
            .unwrap_or_else(|| panic!("{}: source has no {name}", mapping.target));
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

/// Equal as values of `ty`: integers, text and booleans exactly.
fn same(ty: ColumnType, expected: &Value, actual: &Value) -> bool {
    match ty {
        ColumnType::SmallInt | ColumnType::Integer | ColumnType::BigInt => {
            expected.as_i64().is_some() && expected.as_i64() == actual.as_i64()
        }
        ColumnType::Text => expected.as_str().is_some() && expected.as_str() == actual.as_str(),
        ColumnType::Boolean => {
            expected.as_bool().is_some() && expected.as_bool() == actual.as_bool()
        }
        other => panic!("no imported column of this group has type {other:?}"),
    }
}

/// Every enum of the catalog (`catalog/enums/**/*.toml`): name to (member name, value).
pub fn catalog_enums(dir: &Path) -> BTreeMap<String, BTreeMap<String, i64>> {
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
                let members = entry["values"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| {
                        (
                            v["name"].as_str().unwrap().to_owned(),
                            v["value"].as_integer().unwrap(),
                        )
                    })
                    .collect();
                enums.insert(name, members);
            }
        }
    }
    assert!(enums.len() > 100, "{} enums in the catalog", enums.len());
    enums
}

/// The values of one catalog enum.
pub fn values(members: &BTreeMap<String, i64>) -> BTreeSet<i64> {
    members.values().copied().collect()
}

//! The expected values of a sample row, read straight from `pak_mmo_datatables.jsonl` with `serde_json`
//! (independent of the extractor): the DataTable row or array element, its value shapes decoded as the
//! extractor contract says (`docs/data/pak-datatable-extractor.md` section 4).

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use ro_import::mapping::{Mapping, Param, SourceBlock, ValueSource};
use ro_import::value::{ColumnType, Convert};
use serde_json::{Map, Value};

pub type Object = Map<String, Value>;

/// The rows of every DataTable of the file, by object path (`/Game/...`).
pub fn tables(snapshot: &Path) -> BTreeMap<String, Object> {
    let text = fs::read_to_string(snapshot.join("data/database/pak_mmo_datatables.jsonl")).unwrap();
    text.lines()
        .map(|line| {
            let record: Value = serde_json::from_str(line).unwrap();
            let pak = record["path"].as_str().unwrap();
            let path = format!(
                "/Game/{}",
                pak.strip_prefix("RiseOnline/Content/")
                    .and_then(|p| p.strip_suffix(".uasset"))
                    .unwrap()
            );
            let rows = record["exports"][0]["Rows"].as_object().unwrap().clone();
            (path, rows)
        })
        .collect()
}

/// Every member `E::M` of the catalog enums of the game module, with its value.
pub fn catalog_members(dir: &Path) -> BTreeMap<String, i64> {
    let mut members = BTreeMap::new();
    for entry in fs::read_dir(dir.join("rise")).unwrap() {
        let text = fs::read_to_string(entry.unwrap().path()).unwrap();
        let file: toml::Value = toml::from_str(&text).unwrap();
        for e in file
            .get("enum")
            .and_then(|e| e.as_array())
            .into_iter()
            .flatten()
        {
            for value in e["values"].as_array().unwrap() {
                members.insert(
                    value["name"].as_str().unwrap().to_owned(),
                    value["value"].as_integer().unwrap(),
                );
            }
        }
    }
    members
}

/// Where a sample row comes from: a DataTable row, or one element of one of its arrays.
pub struct Origin<'a> {
    pub table: &'a str,
    pub row: &'a str,
    pub element: Option<(&'a str, usize)>,
}

fn text_param(block: &SourceBlock, name: &str) -> Option<String> {
    match block.params.get(name) {
        Some(Param::Text(text)) => Some(text.clone()),
        None => None,
        other => panic!("{name}: {other:?}"),
    }
}

/// The block of `mapping` that produces rows of `origin`.
fn block<'m>(mapping: &'m Mapping, origin: &Origin<'_>) -> &'m SourceBlock {
    mapping
        .sources
        .iter()
        .find(|b| match origin.element {
            None => true,
            Some((array, _)) => {
                text_param(b, "array").is_some_and(|a| a.split('|').any(|entry| entry == array))
            }
        })
        .unwrap()
}

fn at<'v>(value: &'v Value, path: &str) -> &'v Value {
    path.split('.').fold(value, |v, key| &v[key])
}

/// The decoded value of a JSON value: texts, references and soft paths become strings, enum member
/// names their value.
fn decode(value: &Value, members: &BTreeMap<String, i64>) -> Value {
    match value {
        Value::Object(o) if o.contains_key("SourceString") => {
            assert_eq!(o["SourceString"], o["LocalizedString"]);
            o["SourceString"].clone()
        }
        Value::Object(o) if o.contains_key("CultureInvariantString") => Value::String(
            o["CultureInvariantString"]
                .as_str()
                .unwrap_or("")
                .to_owned(),
        ),
        Value::Object(o) if o.contains_key("AssetPathName") => o["AssetPathName"].clone(),
        Value::Object(o) if o.contains_key("ObjectName") => {
            let name = o["ObjectName"].as_str().unwrap();
            let name = name.split('\'').nth(1).unwrap();
            let path = o["ObjectPath"].as_str().unwrap();
            let package = path.rsplit_once('.').unwrap().0;
            Value::String(format!("{package}.{name}"))
        }
        Value::String(s) if s.contains("::") => Value::from(members[s.as_str()]),
        other => other.clone(),
    }
}

/// The expected value of every column of `mapping` for `origin`, by column name. `quest_ids` resolves
/// `id_map` columns.
pub fn expected_row(
    mapping: &Mapping,
    tables: &BTreeMap<String, Object>,
    origin: &Origin<'_>,
    members: &BTreeMap<String, i64>,
    quest_ids: &BTreeMap<String, i64>,
) -> BTreeMap<String, Value> {
    let block = block(mapping, origin);
    let row = &tables[origin.table][origin.row];
    let element = origin
        .element
        .map(|(array, index)| at(row, array)[index].clone());
    let table_name = origin.table.rsplit('/').next().unwrap();
    let mut expected = BTreeMap::new();
    for column in &mapping.columns {
        let ValueSource::Key { name, convert } = &column.value else {
            panic!("{}: {:?}", column.target, column.value);
        };
        let raw = if block.absent.contains(name) {
            Value::Null
        } else {
            match name.as_str() {
                "_row" => Value::String(origin.row.to_owned()),
                "_table" => Value::String(table_name.to_owned()),
                "_row_enum" => {
                    let e = text_param(block, "row_enum").unwrap();
                    Value::from(members[&format!("{e}::{}", origin.row)])
                }
                "_array" => Value::String(origin.element.unwrap().0.to_owned()),
                "_index" => Value::from(origin.element.unwrap().1),
                "_value" => element.clone().unwrap(),
                parent if parent.starts_with('^') => at(row, &parent[1..]).clone(),
                path => at(element.as_ref().unwrap_or(row), path).clone(),
            }
        };
        assert!(
            !matches!(raw, Value::Null) || column.nullable,
            "{}",
            column.target
        );
        let mut value = decode(&raw, members);
        if *convert == Convert::StrToInt {
            value = Value::from(value.as_str().unwrap().parse::<i64>().unwrap());
        }
        if column.id_map.is_some() {
            value = Value::from(quest_ids[value.as_str().unwrap()]);
        }
        expected.insert(column.target.clone(), value);
    }
    expected
}

/// Compares an expected and a stored value of a column of type `ty`; floats as the stored width.
pub fn same(ty: ColumnType, expected: &Value, stored: &Value) -> bool {
    match (ty, expected, stored) {
        (_, Value::Null, Value::Null) => true,
        (ColumnType::Real, e, s) => e.as_f64().map(|v| v as f32) == s.as_f64().map(|v| v as f32),
        (ColumnType::DoublePrecision, e, s) => e.as_f64() == s.as_f64(),
        (ColumnType::SmallInt | ColumnType::Integer | ColumnType::BigInt, e, s) => {
            e.as_i64().is_some() && e.as_i64() == s.as_i64()
        }
        (_, e, s) => e == s,
    }
}

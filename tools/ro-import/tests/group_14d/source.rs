//! The source side of the group 14d checks, read without the extractor: the quest assets as plain
//! JSON, the registry numbering of `quest_map.md` rule 8, the class defaults of `quest.md` section 7
//! rule 5, and a column-by-column comparison with a stored row.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use ro_import::mapping::{Column, Mapping, ValueSource};
use ro_import::value::ColumnType;
use serde_json::{Map, Value};

pub type Object = Map<String, Value>;

/// The `Properties` of the Quest and SkillQuest assets by object path.
pub struct Assets {
    pub quests: BTreeMap<String, Object>,
    pub skill_quests: BTreeMap<String, Object>,
}

pub fn assets(snapshot: &Path) -> Assets {
    let text = fs::read_to_string(snapshot.join("data/quests/pak_quest_assets.jsonl")).unwrap();
    let mut assets = Assets {
        quests: BTreeMap::new(),
        skill_quests: BTreeMap::new(),
    };
    for line in text.lines() {
        let record: Value = serde_json::from_str(line).unwrap();
        for export in record["exports"].as_array().unwrap() {
            let target = match export["Type"].as_str() {
                Some("Quest") => &mut assets.quests,
                Some("SkillQuest") => &mut assets.skill_quests,
                _ => continue,
            };
            let path = format!(
                "{}.{}",
                export["Package"].as_str().unwrap(),
                export["Name"].as_str().unwrap()
            );
            let Value::Object(properties) = &export["Properties"] else {
                panic!("{path}: no properties");
            };
            assert!(target.insert(path, properties.clone()).is_none());
        }
    }
    assets
}

/// The rows of `dump_ram_QUEST_MANAGER.jsonl`.
pub fn registrations(snapshot: &Path) -> Vec<Object> {
    fs::read_to_string(snapshot.join("dump_ram_QUEST_MANAGER.jsonl"))
        .unwrap()
        .lines()
        .map(|line| match serde_json::from_str(line).unwrap() {
            Value::Object(row) => row,
            other => panic!("{other}"),
        })
        .collect()
}

/// Rule 8 on an empty registry: every path of the build, numbered 1.. in UTF-8 byte order.
pub fn expected_ids(assets: &Assets, registrations: &[Object]) -> BTreeMap<String, i64> {
    let mut paths: Vec<String> = assets.quests.keys().cloned().collect();
    paths.extend(
        registrations
            .iter()
            .map(|r| r["AssetPath"].as_str().unwrap().to_owned()),
    );
    paths.sort();
    paths.dedup();
    paths.into_iter().zip(1..).collect()
}

/// Every enum of `catalog/enums`: member name to value.
pub fn catalog_members(dir: &Path) -> BTreeMap<String, i64> {
    let mut members = BTreeMap::new();
    let mut dirs = vec![dir.to_owned()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
                continue;
            }
            let file: toml::Table = toml::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
            for e in file
                .get("enum")
                .and_then(|e| e.as_array())
                .into_iter()
                .flatten()
            {
                for v in e["values"].as_array().unwrap() {
                    members.insert(
                        v["name"].as_str().unwrap().to_owned(),
                        v["value"].as_integer().unwrap(),
                    );
                }
            }
        }
    }
    members
}

/// The value a source value is stored as: the source string of a text, the integer of an enum member,
/// the object path of a quest reference, anything else unchanged.
pub fn plain(value: &Value, members: &BTreeMap<String, i64>, ids: &BTreeMap<String, i64>) -> Value {
    match value {
        Value::Object(o) if o.contains_key("SourceString") => o["SourceString"].clone(),
        Value::Object(o) if o.contains_key("CultureInvariantString") => Value::String(
            o["CultureInvariantString"]
                .as_str()
                .unwrap_or("")
                .to_owned(),
        ),
        Value::Object(o) if o.contains_key("ObjectPath") => {
            let package = o["ObjectPath"]
                .as_str()
                .unwrap()
                .rsplit_once('.')
                .unwrap()
                .0;
            let name = package.rsplit('/').next().unwrap();
            Value::from(ids[&format!("{package}.{name}")])
        }
        Value::String(s) if s.contains("::") => Value::from(members[s]),
        other => other.clone(),
    }
}

/// The class default of a property the asset does not store (`quest.md` section 7, rule 5).
pub fn class_default(key: &str, ty: ColumnType) -> Value {
    match key {
        "IsParty" | "AllItemGive" => Value::Bool(true),
        "QuestSystemType" => Value::from(1),
        "SlotTeleportAddCooldown" => Value::from(30),
        "LockQuest" => Value::Null,
        "QuestClassPlayer" => Value::from(102),
        "QuestPlayerLvl" => Value::from(80),
        _ => match ty {
            ColumnType::Boolean => Value::Bool(false),
            ColumnType::Text => Value::String(String::new()),
            _ => Value::from(0),
        },
    }
}

pub fn source_key(column: &Column) -> &str {
    match &column.value {
        ValueSource::Key { name, .. } => name,
        other => panic!("{}: {other:?}", column.target),
    }
}

/// Builds the expected source row of `mapping` from an asset object (or a list element of it):
/// `fixed` gives the values the extractor writes itself (asset path id, list positions).
pub fn expected_row(
    mapping: &Mapping,
    object: &Object,
    fixed: &[(&str, Value)],
    members: &BTreeMap<String, i64>,
    ids: &BTreeMap<String, i64>,
) -> Object {
    mapping
        .columns
        .iter()
        .map(|column| {
            let key = source_key(column);
            let value = fixed
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| v.clone())
                .or_else(|| object.get(key).map(|v| plain(v, members, ids)))
                .unwrap_or_else(|| class_default(key, column.ty));
            (key.to_owned(), value)
        })
        .collect()
}

/// Compares every column of `stored` (a `row_to_json` object) with the expected source row; returns
/// how many columns were compared.
pub fn assert_same_row(mapping: &Mapping, expected: &Object, stored: &Object) -> usize {
    assert_eq!(stored.len(), mapping.columns.len(), "{}", mapping.target);
    for column in &mapping.columns {
        let want = &expected[source_key(column)];
        let got = &stored[&column.target];
        let at = format!("{}.{}", mapping.target, column.target);
        match column.ty {
            ColumnType::SmallInt | ColumnType::Integer | ColumnType::BigInt => {
                assert_eq!(got.as_i64(), want.as_i64(), "{at}");
                assert!(want.is_null() == got.is_null(), "{at}");
            }
            ColumnType::Boolean => assert_eq!(got.as_bool(), Some(want.as_bool().unwrap()), "{at}"),
            ColumnType::Text => assert_eq!(got.as_str(), Some(want.as_str().unwrap()), "{at}"),
            other => panic!("{at}: unexpected type {other:?}"),
        }
    }
    mapping.columns.len()
}

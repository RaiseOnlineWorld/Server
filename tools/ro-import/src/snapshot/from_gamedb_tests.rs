//! Unit tests of the `ramtables` origin written from a `gamedb` export (K340).

use std::fs;
use std::path::{Path, PathBuf};

use ro_util::ClientBuild;
use serde_json::json;

use super::*;

const BUILD: &str = "2026-12-23";

/// A database export, an earlier dump and a pak export, each in its own directory below `root`.
struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new(root: &Path) -> Self {
        let fixture = Self {
            root: root.to_owned(),
        };
        for dir in ["gamedb", "like", "uexport/data/assets"] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        fs::write(
            root.join("like").join(SCHEMA_SOURCE),
            "CREATE TABLE X (a INTEGER);\n",
        )
        .unwrap();
        fs::write(root.join("uexport").join(PAK_DATA_ASSETS), "").unwrap();
        fixture
    }

    /// The database export: `tables` as (name, columns, rows), of build `build`.
    fn gamedb(&self, build: &str, tables: &[(&str, &[&str], &[serde_json::Value])]) {
        let dir = self.root.join("gamedb");
        let mut listed = Vec::new();
        for (name, columns, rows) in tables {
            let text: String = rows.iter().map(|r| format!("{r}\n")).collect();
            fs::write(dir.join(format!("{name}.jsonl")), text).unwrap();
            listed.push(json!({"name": name, "file": format!("{name}.jsonl"), "rows": rows.len(), "columns": columns}));
        }
        let inventory = json!({"tool": "ro-gamedb", "format": 1, "build": build, "tables": listed});
        fs::write(dir.join("inventory.json"), inventory.to_string()).unwrap();
    }

    /// The earlier dump's inventory: `tables` as JSON objects of `ro-ramtables`.
    fn like(&self, tables: &[serde_json::Value]) {
        let inventory = json!({"build": "2026-12-17", "dump": "a dump", "tables": tables});
        fs::write(self.root.join("like/inventory.json"), inventory.to_string()).unwrap();
    }

    fn pak(&self, lines: &[serde_json::Value]) {
        let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
        fs::write(self.root.join("uexport").join(PAK_DATA_ASSETS), text).unwrap();
    }

    fn options(&self) -> FromGameDbOptions {
        FromGameDbOptions {
            build: ClientBuild::new(BUILD).unwrap(),
            gamedb: self.root.join("gamedb"),
            like: self.root.join("like"),
            uexport: self.root.join("uexport"),
            out: self.root.join("out"),
        }
    }

    fn written(&self, table: &str) -> String {
        fs::read_to_string(self.root.join("out").join(format!("{table}.jsonl"))).unwrap()
    }
}

fn column(name: &str, stored: &str) -> serde_json::Value {
    json!({"name": name, "member": name, "stored": stored})
}

fn table(name: &str, key: &[&str], columns: &[serde_json::Value]) -> serde_json::Value {
    json!({"name": name, "sqlite": true, "status": "extracted", "key": key, "columns": columns, "columns_not_loaded": []})
}

fn ram_form_of(error: SnapshotError) -> (String, String) {
    match error {
        SnapshotError::RamForm { table, detail } => (table, detail),
        other => panic!("expected RamForm, got {other:?}"),
    }
}

#[test]
fn every_stored_kind_is_written_as_the_loader_reads_it() {
    let temp = tempfile::tempdir().unwrap();
    let f = Fixture::new(temp.path());
    f.like(&[table(
        "LEVEL_UP",
        &["Level"],
        &[
            column("Level", "int32"),
            column("Exp", "float32"),
            column("Flag", "uint8"),
            column("Name", "string"),
            column("On", "bool"),
        ],
    )]);
    f.gamedb(
        BUILD,
        &[(
            "LEVEL_UP",
            &["Level", "Exp", "Flag", "Name", "On"],
            &[
                json!({"Level": 2, "Exp": 0.00013, "Flag": "", "Name": null, "On": 1}),
                json!({"Level": 1, "Exp": 1.0, "Flag": null, "Name": "Çırak \"x\"", "On": 0}),
                json!({"Level": 3.0, "Exp": 0.1, "Flag": 255, "Name": "a\tb", "On": null}),
            ],
        )],
    );
    let summary = ram_tables_from_gamedb(&f.options()).unwrap();
    assert_eq!(summary.tables, vec![("LEVEL_UP".to_owned(), 3)]);
    // Sorted by the key; whole floats without a fraction, the shortest f32 decimal otherwise; NULL and the
    // empty text 0, false or ""; a REAL without a fraction in an integer column is the integer.
    assert_eq!(
        f.written("LEVEL_UP"),
        concat!(
            "{\"Level\":1,\"Exp\":1,\"Flag\":0,\"Name\":\"Çırak \\\"x\\\"\",\"On\":false}\n",
            "{\"Level\":2,\"Exp\":0.00013,\"Flag\":0,\"Name\":\"\",\"On\":true}\n",
            "{\"Level\":3,\"Exp\":0.1,\"Flag\":255,\"Name\":\"a\\tb\",\"On\":false}\n",
        )
    );
}

#[test]
fn the_later_row_of_a_repeated_item_number_wins_and_load_index_is_the_position() {
    let temp = tempfile::tempdir().unwrap();
    let f = Fixture::new(temp.path());
    let mut reduce = table(
        "CLASS_REDUCE",
        &["_load_index"],
        &[
            column("Description", "string"),
            column("Rate", "int32"),
            column("_load_index", "int32"),
        ],
    );
    reduce["columns_not_loaded"] = json!(["Id"]);
    f.like(&[
        table(
            "ITEMBASE",
            &["Num"],
            &[column("Num", "int32"), column("strName", "string")],
        ),
        reduce,
    ]);
    f.gamedb(
        BUILD,
        &[
            (
                "ITEMBASE",
                &["Num", "strName"],
                &[
                    json!({"Num": 20, "strName": "first"}),
                    json!({"Num": 10, "strName": "ten"}),
                    json!({"Num": 20, "strName": "second"}),
                ],
            ),
            (
                "CLASS_REDUCE",
                &["Id", "Description", "Rate"],
                &[
                    json!({"Id": 1, "Description": "Warrior", "Rate": 100}),
                    json!({"Id": 2, "Description": "Rogue", "Rate": 50}),
                ],
            ),
        ],
    );
    let summary = ram_tables_from_gamedb(&f.options()).unwrap();
    assert_eq!(
        summary.tables,
        vec![("ITEMBASE".to_owned(), 2), ("CLASS_REDUCE".to_owned(), 2)]
    );
    assert_eq!(
        f.written("ITEMBASE"),
        "{\"Num\":10,\"strName\":\"ten\"}\n{\"Num\":20,\"strName\":\"second\"}\n"
    );
    assert_eq!(
        f.written("CLASS_REDUCE"),
        concat!(
            "{\"Description\":\"Warrior\",\"Rate\":100,\"_load_index\":0}\n",
            "{\"Description\":\"Rogue\",\"Rate\":50,\"_load_index\":1}\n",
        )
    );
}

#[test]
fn an_empty_table_stays_empty_and_unlisted_tables_are_left_out() {
    let temp = tempfile::tempdir().unwrap();
    let f = Fixture::new(temp.path());
    let mut empty = table("ITEMEXT_42", &["Num"], &[column("Num", "int32")]);
    empty["status"] = json!("empty");
    f.like(&[
        empty,
        table("DT_NOT_LISTED", &["Num"], &[column("Num", "int32")]),
    ]);
    f.gamedb(BUILD, &[("ITEMEXT_42", &["Num"], &[])]);
    let summary = ram_tables_from_gamedb(&f.options()).unwrap();
    assert_eq!(summary.tables, vec![("ITEMEXT_42".to_owned(), 0)]);
    assert_eq!(f.written("ITEMEXT_42"), "");
    assert!(!f.root.join("out/DT_NOT_LISTED.jsonl").exists());
}

#[test]
fn a_table_whose_columns_changed_is_refused() {
    let temp = tempfile::tempdir().unwrap();
    let f = Fixture::new(temp.path());
    f.like(&[table("LEVEL_UP", &["Level"], &[column("Level", "int32")])]);
    f.gamedb(
        BUILD,
        &[(
            "LEVEL_UP",
            &["Level", "NewColumn"],
            &[json!({"Level": 1, "NewColumn": 2})],
        )],
    );
    let (table, detail) = ram_form_of(ram_tables_from_gamedb(&f.options()).unwrap_err());
    assert_eq!(table, "LEVEL_UP");
    assert!(detail.contains("NewColumn"), "{detail}");
}

#[test]
fn a_value_outside_the_stored_width_is_refused() {
    let temp = tempfile::tempdir().unwrap();
    let f = Fixture::new(temp.path());
    f.like(&[table("LEVEL_UP", &["Level"], &[column("Level", "uint8")])]);
    f.gamedb(BUILD, &[("LEVEL_UP", &["Level"], &[json!({"Level": 256})])]);
    let (_, detail) = ram_form_of(ram_tables_from_gamedb(&f.options()).unwrap_err());
    assert!(detail.contains("256"), "{detail}");
}

#[test]
fn a_fraction_in_an_integer_column_is_refused() {
    let temp = tempfile::tempdir().unwrap();
    let f = Fixture::new(temp.path());
    f.like(&[table("LEVEL_UP", &["Level"], &[column("Level", "int32")])]);
    f.gamedb(BUILD, &[("LEVEL_UP", &["Level"], &[json!({"Level": 1.5})])]);
    let (_, detail) = ram_form_of(ram_tables_from_gamedb(&f.options()).unwrap_err());
    assert!(detail.contains("no integer"), "{detail}");
}

#[test]
fn the_export_of_another_build_is_refused() {
    let temp = tempfile::tempdir().unwrap();
    let f = Fixture::new(temp.path());
    f.like(&[table("LEVEL_UP", &["Level"], &[column("Level", "int32")])]);
    f.gamedb(
        "2026-12-17",
        &[("LEVEL_UP", &["Level"], &[json!({"Level": 1})])],
    );
    assert!(matches!(
        ram_tables_from_gamedb(&f.options()),
        Err(SnapshotError::GameDbExport { .. })
    ));
    assert!(!f.root.join("out").exists());
}

#[test]
fn an_output_directory_with_files_is_refused() {
    let temp = tempfile::tempdir().unwrap();
    let f = Fixture::new(temp.path());
    f.like(&[table("LEVEL_UP", &["Level"], &[column("Level", "int32")])]);
    f.gamedb(BUILD, &[("LEVEL_UP", &["Level"], &[json!({"Level": 1})])]);
    fs::create_dir_all(f.root.join("out")).unwrap();
    fs::write(f.root.join("out/old.jsonl"), "{}\n").unwrap();
    assert!(matches!(
        ram_tables_from_gamedb(&f.options()),
        Err(SnapshotError::AlreadyExists(_))
    ));
}

#[test]
fn the_career_levels_come_from_the_pak_export() {
    let temp = tempfile::tempdir().unwrap();
    let f = Fixture::new(temp.path());
    let mut levels = json!({
        "name": "MMOCraftInfoLevel_ExpLevel", "sqlite": false, "status": "extracted",
        "key": ["_object", "_index"],
        "columns": [column("CraftLevel", "int32"), column("MinXp", "int64"), column("MaxXp", "int64"), column("CraftingGroup", "name")],
        "containers": [
            {"at": "/Game/MMO/MMOObje/CareerDatabase/Mining.Mining", "declared": 2, "read": 2},
            {"at": "/Game/MMO/MMOObje/CareerDatabase/Alchemy.Alchemy", "declared": 1, "read": 1}
        ],
    });
    levels["columns_not_loaded"] = json!([]);
    f.like(&[levels]);
    f.gamedb(BUILD, &[]);
    let asset = |package: &str, name: &str, levels: serde_json::Value| {
        json!({"path": format!("RiseOnline/Content{package}.uasset"), "exports": [
            {"Type": "MMOCraftInfoLevel", "Name": name, "Package": package, "Properties": {"Type": "x", "ExpLevel": levels}}
        ]})
    };
    let mining = json!([
        {"CraftLevel": 1, "MinXp": 0, "MaxXp": 3000, "CraftingGroup": "Çırak"},
        {"CraftLevel": 2, "MinXp": 3001, "MaxXp": 299988000, "CraftingGroup": "Usta"}
    ]);
    f.pak(&[
        asset("/Game/MMO/MMOObje/CareerDatabase/Mining", "Mining", mining.clone()),
        asset("/Game/MMO/MMOObje/CareerDatabase/Alchemy", "Alchemy", json!([
            {"CraftLevel": 1, "MinXp": 0, "MaxXp": 6000, "CraftingGroup": "Çırak"}
        ])),
        // a second spelling of the same path: the same content, read once
        asset("/Game/MMO/MMOObje/CareerDatabase/Mining", "Mining", mining),
        json!({"path": "RiseOnline/Content/Other.uasset", "exports": [{"Type": "FishInfo", "Name": "Other"}]}),
        // an asset the client does not load (the earlier dump has no container of it)
        asset("/Game/MMO/MMOObje/CareerDatabase/Others", "Others", json!([
            {"CraftLevel": 1, "MinXp": 0, "MaxXp": 1, "CraftingGroup": "x"}
        ])),
    ]);
    let summary = ram_tables_from_gamedb(&f.options()).unwrap();
    assert_eq!(
        summary.tables,
        vec![("MMOCraftInfoLevel_ExpLevel".to_owned(), 3)]
    );
    assert_eq!(
        summary.skipped_assets,
        vec!["/Game/MMO/MMOObje/CareerDatabase/Others.Others".to_owned()]
    );
    assert_eq!(
        f.written("MMOCraftInfoLevel_ExpLevel"),
        concat!(
            "{\"_object\":\"/Game/MMO/MMOObje/CareerDatabase/Alchemy.Alchemy\",\"_index\":0,\"CraftLevel\":1,\"MinXp\":0,\"MaxXp\":6000,\"CraftingGroup\":\"Çırak\"}\n",
            "{\"_object\":\"/Game/MMO/MMOObje/CareerDatabase/Mining.Mining\",\"_index\":0,\"CraftLevel\":1,\"MinXp\":0,\"MaxXp\":3000,\"CraftingGroup\":\"Çırak\"}\n",
            "{\"_object\":\"/Game/MMO/MMOObje/CareerDatabase/Mining.Mining\",\"_index\":1,\"CraftLevel\":2,\"MinXp\":3001,\"MaxXp\":299988000,\"CraftingGroup\":\"Usta\"}\n",
        )
    );
}

#[test]
fn the_output_is_a_dump_of_the_build_for_the_snapshot() {
    let temp = tempfile::tempdir().unwrap();
    let f = Fixture::new(temp.path());
    f.like(&[table("LEVEL_UP", &["Level"], &[column("Level", "int32")])]);
    f.gamedb(BUILD, &[("LEVEL_UP", &["Level"], &[json!({"Level": 1})])]);
    ram_tables_from_gamedb(&f.options()).unwrap();
    let out = f.root.join("out").canonicalize().unwrap();
    let found = super::super::dumps::dumps(&out, &ClientBuild::new(BUILD).unwrap()).unwrap();
    assert_eq!(found, vec![out.clone()]);
    assert_eq!(
        fs::read_to_string(out.join(SCHEMA_SOURCE)).unwrap(),
        "CREATE TABLE X (a INTEGER);\n"
    );
    let inventory: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(out.join("inventory.json")).unwrap()).unwrap();
    assert_eq!(inventory["tool"], FROM_GAMEDB_TOOL);
    assert_eq!(inventory["dump"], serde_json::Value::Null);
    assert_eq!(inventory["form_of"]["build"], "2026-12-17");
    // a dump of another build is refused, as for a memory dump
    assert!(matches!(
        super::super::dumps::dumps(&out, &ClientBuild::new("2026-12-17").unwrap()),
        Err(SnapshotError::DumpBuild { .. })
    ));
}

#[test]
fn the_columns_follow_the_order_of_the_earlier_dumps_file() {
    let temp = tempfile::tempdir().unwrap();
    let f = Fixture::new(temp.path());
    f.like(&[table(
        "LEVEL_UP",
        &["Level"],
        &[
            column("Level", "int32"),
            column("Exp", "int32"),
            column("Gold", "int32"),
        ],
    )]);
    // the client's struct puts Gold before Exp
    fs::write(
        f.root.join("like/LEVEL_UP.jsonl"),
        "{\"Level\":9,\"Gold\":0,\"Exp\":0}\n",
    )
    .unwrap();
    f.gamedb(
        BUILD,
        &[(
            "LEVEL_UP",
            &["Level", "Exp", "Gold"],
            &[json!({"Level": 1, "Exp": 2, "Gold": 3})],
        )],
    );
    ram_tables_from_gamedb(&f.options()).unwrap();
    assert_eq!(
        f.written("LEVEL_UP"),
        "{\"Level\":1,\"Gold\":3,\"Exp\":2}\n"
    );
}

#[test]
fn a_career_asset_the_earlier_dump_read_must_be_in_the_pak_export() {
    let temp = tempfile::tempdir().unwrap();
    let f = Fixture::new(temp.path());
    f.like(&[json!({
        "name": "MMOCraftInfoLevel_ExpLevel", "sqlite": false, "status": "extracted",
        "key": ["_object", "_index"], "columns": [column("CraftLevel", "int32")],
        "containers": [{"at": "/Game/MMO/MMOObje/CareerDatabase/Mining.Mining"}],
    })]);
    f.gamedb(BUILD, &[]);
    let (_, detail) = ram_form_of(ram_tables_from_gamedb(&f.options()).unwrap_err());
    assert!(detail.contains("Mining.Mining"), "{detail}");
}

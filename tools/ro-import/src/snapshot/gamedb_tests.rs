//! Unit tests of the `gamedb` root and of the cross-check against the `ramtables` dump.

use std::fs;
use std::path::Path;

use ro_util::ClientBuild;

use super::*;

fn build() -> ClientBuild {
    ClientBuild::new("2026-12-17").unwrap()
}

fn inventory(dir: &Path, tool: &str, build: &str, tables: &[&str]) {
    fs::create_dir_all(dir).unwrap();
    let tables: Vec<String> = tables
        .iter()
        .map(|t| format!("{{\"name\":\"{t}\",\"file\":\"{t}.jsonl\",\"rows\":0}}"))
        .collect();
    fs::write(
        dir.join("inventory.json"),
        format!(
            "{{\"tool\":\"{tool}\",\"format\":1,\"build\":\"{build}\",\"tables\":[{}]}}",
            tables.join(",")
        ),
    )
    .unwrap();
}

fn write(dir: &Path, file: &str, lines: &[&str]) {
    fs::create_dir_all(dir).unwrap();
    let mut text = lines.join("\n");
    text.push('\n');
    fs::write(dir.join(file), text).unwrap();
}

#[test]
fn the_root_must_be_a_ro_gamedb_export_of_the_build() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("export");
    inventory(&dir, GAMEDB_TOOL, "2026-12-17", &["ZONE_BONUS", "ITEMBASE"]);
    assert_eq!(
        export_tables(&dir, &build()).unwrap(),
        [
            ("ZONE_BONUS".to_owned(), "ZONE_BONUS.jsonl".to_owned()),
            ("ITEMBASE".to_owned(), "ITEMBASE.jsonl".to_owned())
        ]
    );
    inventory(&dir, GAMEDB_TOOL, "2026-12-04", &[]);
    assert!(
        matches!(export_tables(&dir, &build()), Err(SnapshotError::GameDbExport { found, .. }) if found == "build 2026-12-04")
    );
    // a ro-ramtables dump given as the gamedb root
    fs::write(dir.join("inventory.json"), "{\"build\":\"2026-12-17\"}").unwrap();
    assert!(matches!(
        export_tables(&dir, &build()),
        Err(SnapshotError::GameDbExport { .. })
    ));
    inventory(&dir, "ro-ramtables", "2026-12-17", &[]);
    assert!(matches!(
        export_tables(&dir, &build()),
        Err(SnapshotError::GameDbExport { .. })
    ));
    let empty = temp.path().join("empty");
    fs::create_dir_all(&empty).unwrap();
    assert!(
        matches!(export_tables(&empty, &build()), Err(SnapshotError::GameDbExport { found, .. }) if found == "no inventory.json")
    );
}

#[test]
fn values_compare_as_the_client_holds_them() {
    let v = |text: &str| -> Value { serde_json::from_str(text).unwrap() };
    let same = |a: &str, b: &str| cell(Some(&v(a))) == cell(Some(&v(b)));
    // a real of the file against the 32-bit float the RAM extraction printed
    assert!(same("0.00013", "0.00013"));
    assert!(same("0.0001300000001", "0.00013"));
    assert!(!same("0.00014", "0.00013"));
    // a real without a fraction against an integer
    assert!(same("2.0", "2"));
    assert!(same("-0.0", "0"));
    // NULL and the empty text are 0
    assert!(same("null", "0") && same("\"\"", "0") && cell(None) == cell(Some(&v("0"))));
    assert!(!same("\"0\"", "0"), "a text is no number");
    assert!(!same("\"a \"", "\"a\""), "texts are compared exactly");
    assert!(same("18446744073709551615", "18446744073709551615"));
    assert!(
        !same("9007199254740993", "9007199254740992"),
        "integers are exact"
    );
}

#[test]
fn equal_tables_in_another_order_pass_and_any_difference_stops() {
    let temp = tempfile::tempdir().unwrap();
    let (game, ram) = (temp.path().join("game"), temp.path().join("ram"));
    let tables = [("T".to_owned(), "T.jsonl".to_owned())];
    write(
        &game,
        "T.jsonl",
        &[
            r#"{"a":1,"b":0.5,"c":null,"only_file":7}"#,
            r#"{"a":2,"b":1.0,"c":"x","only_file":8}"#,
        ],
    );
    write(
        &ram,
        "T.jsonl",
        &[r#"{"a":2,"b":1,"c":"x"}"#, r#"{"a":1,"b":0.5,"c":0}"#],
    );
    let game = game.canonicalize().unwrap();
    let ram = ram.canonicalize().unwrap();
    assert_eq!(
        cross_check(&game, &tables, &ram).unwrap(),
        [("T".to_owned(), 2)]
    );

    write(
        &ram,
        "T.jsonl",
        &[r#"{"a":2,"b":1,"c":"x"}"#, r#"{"a":1,"b":0.25,"c":0}"#],
    );
    let result = cross_check(&game, &tables, &ram);
    assert!(
        matches!(&result, Err(SnapshotError::OriginsDiffer { table, detail }) if table == "T" && detail.starts_with("1 rows")),
        "{result:?}"
    );
    write(&ram, "T.jsonl", &[r#"{"a":2,"b":1,"c":"x"}"#]);
    assert!(matches!(
        cross_check(&game, &tables, &ram),
        Err(SnapshotError::OriginsDiffer { .. })
    ));
    // the same rows twice on one side and once on the other
    write(
        &ram,
        "T.jsonl",
        &[r#"{"a":2,"b":1,"c":"x"}"#, r#"{"a":2,"b":1,"c":"x"}"#],
    );
    assert!(matches!(
        cross_check(&game, &tables, &ram),
        Err(SnapshotError::OriginsDiffer { .. })
    ));
}

#[test]
fn origins_that_share_no_table_are_refused() {
    let temp = tempfile::tempdir().unwrap();
    let (game, ram) = (temp.path().join("game"), temp.path().join("ram"));
    write(&game, "A.jsonl", &[r#"{"a":1}"#]);
    write(&ram, "B.jsonl", &[r#"{"a":1}"#]);
    let tables = [("A".to_owned(), "A.jsonl".to_owned())];
    assert!(matches!(
        cross_check(
            &game.canonicalize().unwrap(),
            &tables,
            &ram.canonicalize().unwrap()
        ),
        Err(SnapshotError::OriginsShareNoTable)
    ));
}

/// ITEMBASE: the file holds three keys twice, the client keeps the later row.
#[test]
fn the_later_row_of_a_repeated_item_number_wins() {
    let temp = tempfile::tempdir().unwrap();
    let (game, ram) = (temp.path().join("game"), temp.path().join("ram"));
    write(
        &game,
        "ITEMBASE.jsonl",
        &[
            r#"{"Num":1,"Name":"old"}"#,
            r#"{"Num":2,"Name":"b"}"#,
            r#"{"Num":1,"Name":"new"}"#,
        ],
    );
    write(
        &ram,
        "ITEMBASE.jsonl",
        &[r#"{"Num":2,"Name":"b"}"#, r#"{"Num":1,"Name":"new"}"#],
    );
    let tables = [("ITEMBASE".to_owned(), "ITEMBASE.jsonl".to_owned())];
    let (game, ram) = (game.canonicalize().unwrap(), ram.canonicalize().unwrap());
    assert_eq!(
        cross_check(&game, &tables, &ram).unwrap(),
        [("ITEMBASE".to_owned(), 2)]
    );
    // the earlier row is not the one the client keeps
    write(
        &ram,
        "ITEMBASE.jsonl",
        &[r#"{"Num":2,"Name":"b"}"#, r#"{"Num":1,"Name":"old"}"#],
    );
    assert!(matches!(
        cross_check(&game, &tables, &ram),
        Err(SnapshotError::OriginsDiffer { .. })
    ));
    // the rule is for the declared table only
    let other = [("OTHER".to_owned(), "OTHER.jsonl".to_owned())];
    write(&game, "OTHER.jsonl", &[r#"{"Num":1}"#, r#"{"Num":1}"#]);
    write(&ram, "OTHER.jsonl", &[r#"{"Num":1}"#]);
    assert!(matches!(
        cross_check(&game, &other, &ram),
        Err(SnapshotError::OriginsDiffer { .. })
    ));
    assert_eq!(LATER_ROW_WINS, [("ITEMBASE", "Num")]);
}

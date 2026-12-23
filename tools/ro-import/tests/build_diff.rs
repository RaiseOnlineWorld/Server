//! `ro_import::diff`: two small made-up snapshots, without a database.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use ro_import::diff::readers::Reading;
use ro_import::diff::rows::{FieldKind, RowNote};
use ro_import::diff::schema::SchemaChange;
use ro_import::diff::{ContentDiff, DiffOptions, Presence, TableDiff, diff_builds};
use ro_util::ClientBuild;
use sha2::{Digest, Sha256};
use tempfile::TempDir;

const ITEMS: &str = "dump_ram_ITEMBASE.jsonl";
const SCHEMA: &str = "schema/client_schema.sql";
const TABLES: &str = "data/database/pak_mmo_datatables.jsonl";
const LEVELS: &str = "data/levels/level-actors.jsonl";
const QUESTS: &str = "live_ram_QUEST_MANAGER.jsonl";

const ITEM_MAPPING: &str = r#"
target = "content.item_base"
kind = "imported"
status = "verified"
basis = "test"
key = ["item_base_id"]

[[source]]
file = "dump_ram_ITEMBASE.jsonl"
table = "ITEMBASE"

[[source.ignored]]
source = "IconID"
reason = "client picture"

[[column]]
target = "item_base_id"
source = "Num"
ty = "integer"

[[column]]
target = "damage"
source = "Damage"
ty = "integer"

[[column]]
target = "name"
source = "strName"
ty = "text"
"#;

/// A file of a snapshot: path, origin, content.
type File<'a> = (&'a str, &'a str, String);

/// Two snapshots, `old` and `new`, and the mapping directory.
struct Fixture {
    dir: TempDir,
}

impl Fixture {
    fn new(old: &[File<'_>], new: &[File<'_>]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        snapshot(&dir.path().join("builds/old"), "old", old);
        snapshot(&dir.path().join("builds/new"), "new", new);
        let mappings = dir.path().join("mapping");
        fs::create_dir_all(&mappings).unwrap();
        fs::write(mappings.join("item_base.toml"), ITEM_MAPPING).unwrap();
        Self { dir }
    }

    fn builds(&self) -> PathBuf {
        self.dir.path().join("builds")
    }

    fn options(&self) -> DiffOptions {
        DiffOptions {
            builds_dir: self.builds(),
            from: ClientBuild::new("old").unwrap(),
            to: ClientBuild::new("new").unwrap(),
            mapping_dir: self.dir.path().join("mapping"),
        }
    }

    fn diff(&self) -> ContentDiff {
        diff_builds(&self.options()).unwrap()
    }
}

fn snapshot(dir: &Path, build: &str, files: &[File<'_>]) {
    let mut manifest = format!(
        "client_build = \"{build}\"\ncreated_at = \"2026-12-22T00:00:00Z\"\ngenerated_by = \"test\"\n\
         [source_root]\nprototype = \"p\"\nramtables = \"dump-{build}\"\nuexport = \"export-{build}\"\n"
    );
    for (path, origin, content) in files {
        let file = dir.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, content).unwrap();
        let sha256 = hex::encode(Sha256::digest(content.as_bytes()));
        manifest.push_str(&format!(
            "[[file]]\npath = \"{path}\"\norigin = \"{origin}\"\nsha256 = \"{sha256}\"\n"
        ));
        if path.ends_with(".jsonl") {
            manifest.push_str(&format!("rows = {}\n", content.lines().count()));
        }
    }
    fs::write(dir.join("manifest.toml"), manifest).unwrap();
}

fn item(id: u32, name: &str, damage: u32) -> String {
    format!("{{\"Num\":{id},\"strName\":\"{name}\",\"Damage\":{damage},\"IconID\":1}}\n")
}

fn items(rows: &[String]) -> Vec<File<'static>> {
    vec![(ITEMS, "ramtables", rows.concat())]
}

/// The only table that differs.
#[track_caller]
fn single(diff: &ContentDiff) -> &TableDiff {
    match &diff.tables[..] {
        [table] => table,
        other => panic!("one table expected: {other:?}"),
    }
}

fn row(key: &str, name: &str) -> RowNote {
    RowNote {
        key: key.to_owned(),
        name: Some(name.to_owned()),
    }
}

/// The changed values of a table as `row: field from -> to`.
fn values(table: &TableDiff) -> Vec<String> {
    table
        .changed
        .iter()
        .flat_map(|r| r.fields.iter().map(move |f| format!("{}: {f}", r.row.key)))
        .collect()
}

#[test]
fn equal_builds_give_an_empty_report() {
    let mut files = items(&[item(1, "Knife", 4)]);
    files.push((QUESTS, "prototype", "{\"ID\":2}\n".to_owned()));
    let diff = Fixture::new(&files, &files).diff();
    assert!(diff.is_empty(), "{diff}");
    // Vacuum guard: both files were compared.
    assert_eq!(diff.equal_files, 2);
    // The prototype's file may be the old one, copied: said, not hidden.
    let not_refreshed: Vec<_> = diff.not_refreshed.iter().map(|n| &n.file).collect();
    assert_eq!(not_refreshed, [QUESTS]);
    assert!(diff.same_source.is_empty());
}

#[test]
fn rows_are_matched_by_the_key_of_the_mapping() {
    let old = items(&[
        item(1, "Knife", 4),
        item(2, "Sword", 7),
        item(3, "Axe", 9),
        item(5, "Bow", 3),
    ]);
    // Another order, one value and one name changed, one row gone, one new.
    let new = items(&[
        item(5, "Long Bow", 3),
        item(2, "Sword", 8),
        item(1, "Knife", 4),
        item(4, "Mace", 6),
    ]);
    let diff = Fixture::new(&old, &new).diff();
    let table = single(&diff);
    assert_eq!(
        (table.table.as_str(), table.file.as_str()),
        ("ITEMBASE", ITEMS)
    );
    assert_eq!(table.presence, Presence::Both);
    assert_eq!(table.added, [row("4", "Mace")]);
    assert_eq!(table.removed, [row("3", "Axe")]);
    assert_eq!(
        values(table),
        ["2: Damage 7 -> 8", "5: strName \"Bow\" -> \"Long Bow\""]
    );
    let kinds: Vec<_> = table.changed.iter().map(|r| r.fields[0].kind).collect();
    assert_eq!(kinds, [FieldKind::Number, FieldKind::Text]);
}

#[test]
fn a_reader_says_what_the_mapping_does_with_a_field() {
    let new = "{\"Num\":1,\"strName\":\"Knife\",\"Damage\":4,\"IconID\":2,\"Glow\":1}\n";
    let diff = Fixture::new(
        &items(&[item(1, "Knife", 4)]),
        &[(ITEMS, "ramtables", new.to_owned())],
    )
    .diff();
    let table = single(&diff);
    assert_eq!(values(table), ["1: IconID 1 -> 2", "1: Glow new: 1"]);
    let [reader] = &table.readers[..] else {
        panic!("one reader expected: {:?}", table.readers)
    };
    assert_eq!(reader.target, "content.item_base");
    assert_eq!(reader.mapping_file(), "item_base.toml");
    assert!(reader.exact);
    assert_eq!(
        reader.reading("Damage"),
        Reading::Column("damage".to_owned())
    );
    assert_eq!(reader.reading("IconID"), Reading::Ignored);
    assert_eq!(reader.reading("Glow"), Reading::NotNamed);
}

#[test]
fn a_table_no_mapping_reads_is_compared_too_and_keyed_by_the_client_schema() {
    let schema = "CREATE TABLE PETS (Nick TEXT, PetId INTEGER PRIMARY KEY, Speed INTEGER);\n";
    let file = "dump_ram_PETS.jsonl";
    let files = |speed: u32| {
        vec![
            (SCHEMA, "ramtables", schema.to_owned()),
            (
                file,
                "ramtables",
                format!("{{\"Nick\":\"a\",\"PetId\":7,\"Speed\":{speed}}}\n"),
            ),
        ]
    };
    let diff = Fixture::new(&files(1), &files(2)).diff();
    let table = single(&diff);
    assert_eq!(values(table), ["7: Speed 1 -> 2"]);
    assert!(table.readers.is_empty());
}

#[test]
fn changes_of_the_client_schema_are_reported() {
    let files = |text: &str| vec![(SCHEMA, "ramtables", text.to_owned())];
    let diff = Fixture::new(
        &files("CREATE TABLE A (Id INTEGER, X INTEGER);"),
        &files("CREATE TABLE A (Id INTEGER, Y TEXT);"),
    )
    .diff();
    assert!(!diff.is_empty());
    let changes: Vec<_> = diff.schema.iter().map(|d| &d.change).collect();
    assert_eq!(
        changes,
        [
            &SchemaChange::ColumnRemoved {
                column: "X".to_owned()
            },
            &SchemaChange::ColumnAdded {
                column: "Y".to_owned(),
                declaration: "TEXT".to_owned()
            },
        ]
    );
}

#[test]
fn the_rows_of_a_data_table_are_compared_and_a_new_package_is_named() {
    let package = |name: &str, rows: &str| {
        format!(
            "{{\"path\":\"RiseOnline/Content/MMO/{name}.uasset\",\"exports\":[{{\"Type\":\"DataTable\",\
             \"Name\":\"{name}\",\"Rows\":{{{rows}}}}}]}}\n"
        )
    };
    let old = package(
        "DT_Mounts",
        r#""Wolf":{"Speed":10,"Bonus":[1,2]},"Bear":{"Speed":8,"Bonus":[]}"#,
    );
    let new = package(
        "DT_Mounts",
        r#""Wolf":{"Speed":12,"Bonus":[1,2,3]},"Bear":{"Speed":8,"Bonus":[]}"#,
    ) + &package("DT_Season", "");
    let files = |text: String| vec![(TABLES, "uexport", text)];
    let diff = Fixture::new(&files(old), &files(new)).diff();
    let [mounts, season] = &diff.tables[..] else {
        panic!("two packages expected: {:?}", diff.tables)
    };
    assert_eq!(mounts.table, "/Game/MMO/DT_Mounts");
    assert_eq!(
        values(mounts),
        ["Wolf: Bonus[] new: 3", "Wolf: Speed 10 -> 12"]
    );
    assert_eq!(
        (season.table.as_str(), season.presence),
        ("/Game/MMO/DT_Season", Presence::Added)
    );
}

#[test]
fn a_moved_level_actor_is_reported_but_not_its_place_in_the_package() {
    let level = |index: u32, x: u32| {
        format!(
            "{{\"path\":\"RiseOnline/Content/Maps/L_Town.umap\",\"exports\":[{{\"index\":{index},\
             \"outerIndex\":{index},\"class\":\"Gate_C\",\"name\":\"Gate1\",\"outer\":\"PersistentLevel\",\
             \"properties\":{{\"X\":{x},\"Root\":{{\"ObjectPath\":\"/Game/Maps/L_Town.{index}\"}}}}}}]}}\n"
        )
    };
    let files = |index, x| vec![(LEVELS, "uexport", level(index, x))];
    let saved_again = Fixture::new(&files(5, 100), &files(6, 100)).diff();
    assert!(saved_again.is_empty(), "{saved_again}");
    assert_eq!(saved_again.same_values, [LEVELS]);

    let moved = Fixture::new(&files(5, 100), &files(6, 150)).diff();
    let table = single(&moved);
    assert_eq!(table.table, "/Game/Maps/L_Town");
    assert_eq!(values(table), ["PersistentLevel/Gate1: X 100 -> 150"]);
    assert!(table.classes.contains("Gate_C"));
}

#[test]
fn files_of_one_build_only_and_files_of_an_unknown_kind_are_named() {
    let mut old = items(&[item(1, "Knife", 4)]);
    old.push(("data/extra.bin", "uexport", "a".to_owned()));
    let new: Vec<File<'_>> = vec![
        ("data/extra.bin", "uexport", "b".to_owned()),
        ("data/new.jsonl", "uexport", "{\"ID\":1}\n".to_owned()),
    ];
    let diff = Fixture::new(&old, &new).diff();
    assert_eq!(diff.unread, ["data/extra.bin"]);
    let names = |notes: &[ro_import::diff::FileNote]| -> Vec<String> {
        notes.iter().map(|n| n.file.clone()).collect()
    };
    assert_eq!(names(&diff.files_removed), [ITEMS]);
    assert_eq!(names(&diff.files_added), ["data/new.jsonl"]);
    assert_eq!(diff.files_removed[0].readers[0].target, "content.item_base");
    assert!(!diff.is_empty());
}

#[test]
fn a_file_that_is_not_the_one_of_its_manifest_is_refused() {
    let files = items(&[item(1, "Knife", 4)]);
    let fixture = Fixture::new(&files, &files);
    fs::write(
        fixture.builds().join("new").join(ITEMS),
        item(1, "Knife", 5),
    )
    .unwrap();
    let error = diff_builds(&fixture.options()).unwrap_err().to_string();
    assert!(error.contains(ITEMS), "{error}");
}

#[test]
fn the_command_prints_the_differences_and_exits_with_one() {
    let old = items(&[item(1, "Knife", 4)]);
    let run = |fixture: &Fixture| {
        let output = Command::new(env!("CARGO_BIN_EXE_ro-import"))
            .args(["diff", "--from", "old", "--to", "new", "--builds-dir"])
            .arg(fixture.builds())
            .arg("--mapping-dir")
            .arg(fixture.dir.path().join("mapping"))
            .output()
            .unwrap();
        (
            output.status.code(),
            String::from_utf8(output.stdout).unwrap(),
        )
    };
    let (code, text) = run(&Fixture::new(&old, &items(&[item(1, "Knife", 5)])));
    assert_eq!(code, Some(1), "{text}");
    assert!(
        text.contains("ITEMBASE: 0 added, 0 removed, 1 changed; dump_ram_ITEMBASE.jsonl; read by content.item_base"),
        "{text}"
    );
    assert!(text.contains("  ~ 1 \"Knife\": Damage 4 -> 5"), "{text}");
    let (code, text) = run(&Fixture::new(&old, &old));
    assert_eq!(code, Some(0), "{text}");
}

/// The real snapshot against itself: every file is read and checked, the client's schema is read.
#[test]
#[ignore = "full data: reads the real snapshot (400 MB) twice"]
fn the_real_snapshot_equals_itself() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let build = ClientBuild::new("2026-12-04").unwrap();
    let diff = diff_builds(&DiffOptions {
        builds_dir: root.join("data/builds"),
        from: build.clone(),
        to: build.clone(),
        mapping_dir: root.join("docs/data/mapping"),
    })
    .unwrap();
    assert!(diff.is_empty(), "{diff}");
    assert!(diff.equal_files > 80, "vacuum guard: {}", diff.equal_files);
    let schema = fs::read_to_string(root.join("data/builds/2026-12-04").join(SCHEMA)).unwrap();
    // `authoritative-source-map.md` section 1: the client's game database has 88 tables.
    assert_eq!(ro_import::diff::schema::parse(&schema).unwrap().len(), 88);
}

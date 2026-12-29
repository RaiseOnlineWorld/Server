//! Group 14a (character, level, account; approved 2026-12-07, K68), plan Task 14 Steps 5-6: the three
//! imported tables against the real snapshot of build 2026-12-04 (`level_exp.md`, `class_coefficient.md`,
//! `class_start.md` with its extractor), and the five game tables (`account.md`, `character.md`,
//! `character_punishment.md`, `character_skillbar.md`, `character_saved_skill.md`).
//! The read-only checks share ONE import (`read_only_checks_of_the_imported_group`, see
//! `common/shared.rs`); the migration and constraint tests have their own databases, the extractor tests
//! need none (`RO_TEST_DB_URL` is mandatory for the others).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]

mod common;
#[path = "group_14a/extractor.rs"]
mod extractor;
#[path = "group_14a/game.rs"]
mod game;
#[path = "group_14a/schema.rs"]
mod schema;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

use common::shared::{ImportedGroup, check};
use common::{BUILD, build, count, texts};
use ro_import::ImportOptions;
use ro_import::extract::ExtractorRegistry;
use ro_import::mapping::{Kind, Mapping, ValueSource, parse_mapping};
use ro_import::registry::RegistrySteps;
use ro_import::value::ColumnType;
use serde_json::{Map, Value};
use sqlx::AssertSqlSafe;
use tempfile::TempDir;

/// The mappings of the group.
const GROUP: [&str; 8] = [
    "level_exp",
    "class_coefficient",
    "class_start",
    "account",
    "character",
    "character_punishment",
    "character_skillbar",
    "character_saved_skill",
];

/// The imported tables and their rows in the snapshot (table documents, field "Rows"), sorted.
const IMPORTED: [(&str, i64); 3] = [
    ("content.class_coefficient", 30),
    ("content.class_start", 16),
    ("content.level_exp", 100),
];

/// The game tables: dynamic, no rows after the migration and the import.
const GAME: [&str; 5] = [
    "game.account",
    "game.character",
    "game.character_punishment",
    "game.character_skillbar",
    "game.character_saved_skill",
];

/// The repository root.
fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The snapshot directory of the build.
fn snapshot_dir() -> PathBuf {
    repository().join("data/builds").join(BUILD)
}

/// The mapping `docs/data/mapping/<name>.toml`.
fn mapping(name: &str) -> Mapping {
    let path = repository().join(format!("docs/data/mapping/{name}.toml"));
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    parse_mapping(name, &text, &ExtractorRegistry::builtin()).unwrap_or_else(|e| panic!("{e:?}"))
}

/// Options for the group alone (and the `extra` mappings): the full directory also holds mappings of
/// groups whose tables and extractors do not exist yet. The snapshot is the real one.
fn group_options(extra: &[&str]) -> (TempDir, ImportOptions) {
    let dir = tempfile::tempdir().unwrap();
    for name in GROUP.iter().chain(extra) {
        let file = format!("{name}.toml");
        fs::copy(
            repository().join("docs/data/mapping").join(&file),
            dir.path().join(&file),
        )
        .unwrap();
    }
    let options = ImportOptions {
        builds_dir: repository().join("data/builds"),
        build: build(BUILD),
        mapping_dir: dir.path().to_owned(),
        only: None,
        registry: ExtractorRegistry::builtin(),
        registries: RegistrySteps::builtin(),
        repository_root: repository(),
    };
    (dir, options)
}

/// The stored row of `table` whose `key_column` is `key`, as a JSON object.
async fn stored_row(
    group: &ImportedGroup,
    table: &str,
    key_column: &str,
    key: i64,
) -> Map<String, Value> {
    let rows = texts(
        group.db.pool(),
        &format!("SELECT row_to_json(t)::text FROM {table} t WHERE {key_column} = {key}"),
    )
    .await;
    assert_eq!(rows.len(), 1, "{table} {key_column} = {key}");
    let Value::Object(row) = serde_json::from_str(&rows[0]).unwrap() else {
        panic!("{table}: not an object");
    };
    row
}

/// The line of a plain JSONL snapshot file whose `key` is `value`.
fn source_line(file: &str, key: &str, value: i64) -> Map<String, Value> {
    let text = fs::read_to_string(snapshot_dir().join(file)).unwrap();
    let found: Vec<Map<String, Value>> = text
        .lines()
        .map(|line| match serde_json::from_str(line).unwrap() {
            Value::Object(row) => row,
            other => panic!("{file}: {other}"),
        })
        .filter(|row| row.get(key).and_then(Value::as_i64) == Some(value))
        .collect();
    assert_eq!(found.len(), 1, "{file} {key} = {value}");
    found.into_iter().next().unwrap()
}

// --- parity ------------------------------------------------------------------------------------------------

async fn group_imports_from_the_real_snapshot_with_parity(shared: &ImportedGroup) {
    let import = &shared.import;
    let mut imported: Vec<(String, i64, i64, i64, i64)> = import
        .tables
        .iter()
        .map(|t| {
            (
                t.table.clone(),
                t.source_rows,
                t.db_rows,
                t.diff,
                t.collapsed_rows,
            )
        })
        .collect();
    imported.sort();
    let expected: Vec<(String, i64, i64, i64, i64)> = IMPORTED
        .iter()
        .map(|(table, rows)| ((*table).to_owned(), *rows, *rows, 0, 0))
        .collect();
    assert_eq!(imported, expected);
    assert!(import.build_info_updated);
    for (table, rows) in IMPORTED {
        assert_eq!(count(shared.db.pool(), table).await, rows, "{table}");
    }

    let parity = &shared.parity;
    assert!(parity.complete);
    assert!(parity.is_parity(), "{parity}");
    let mut compared: Vec<(String, i64, i64, i64, i64, i64)> = parity
        .tables
        .iter()
        .map(|t| {
            (
                t.table.clone(),
                t.db_rows,
                t.diff,
                t.missing,
                t.extra,
                t.changed,
            )
        })
        .collect();
    compared.sort();
    let expected: Vec<(String, i64, i64, i64, i64, i64)> = IMPORTED
        .iter()
        .map(|(table, rows)| ((*table).to_owned(), *rows, 0, 0, 0, 0))
        .collect();
    assert_eq!(compared, expected);
    assert!(parity.null_columns.is_empty(), "{:?}", parity.null_columns);
    // One checked reference (character.md section 3): awake_level = 0 or a row of content.awake_level
    // (group 14g); no character exists here, so it is counted with 0 rows.
    let declared: usize = GROUP.iter().map(|n| mapping(n).references.len()).sum();
    assert_eq!(declared, 1);
    let counted: Vec<(&str, &str, i64, bool)> = parity
        .references
        .iter()
        .map(|r| {
            (
                r.table.as_str(),
                r.reference.as_str(),
                r.violations,
                r.matches_expectation() && r.expected.is_some(),
            )
        })
        .collect();
    assert_eq!(
        counted,
        [(
            "game.character",
            "awake_level -> content.awake_level(awake_level), none = 0",
            0,
            true
        )]
    );
    assert!(parity.pending_references.is_empty());

    // The import never writes the dynamic tables.
    for table in GAME {
        assert_eq!(count(shared.db.pool(), table).await, 0, "{table}");
    }
}

/// The dropped list of the extractor (class_start.md 1d), as the report prints it.
async fn the_report_lists_what_the_extractor_drops(shared: &ImportedGroup) {
    let dropped: BTreeMap<(String, &str), u64> = shared
        .parity
        .dropped
        .iter()
        .map(|(table, d)| {
            assert_eq!(table, "content.class_start");
            assert_eq!(d.extractor, "class_start");
            ((d.path.clone(), d.reason), d.count)
        })
        .collect();
    let some = [
        // build 2026-12-23: 149 DataTables (12-04: 154; DT_BowAnimationMontageDB, DT_ChatEmotes,
        // DT_CollectionRaceInfo, DT_CookClassReferentialDB and DT_PlayerAwakening are gone) and 226 lines of the
        // level file (12-04: 214), one of each read. Export v9 (K390 (3)) adds three class-default lines (the castle
        // war's crystal and door, the Sevenfold monument), v10 one (the Five Clan crystal) and v11 three (the mount race's
        // gift box, Titan's Arena's base area and game mode): this extractor reads
        // L_Dorion only, so they stay in the bucket of the other lines, which the level spawner's mapping does not
        // change
        (
            "$",
            "another DataTable of the file; whole record, not parsed",
            148,
        ),
        (
            "$",
            "another level or class defaults; whole record, not parsed",
            225,
        ),
        ("exports[*].Rows.*.gender", "follows from race", 16),
        // the start actors of L_Dorion: 18, of which 16 belong to other zones
        (
            "exports[*].properties.GateName",
            "start point of another zone; content.map_start_point",
            16,
        ),
        (
            "exports[*].properties.GateName",
            "read by content.map_start_point",
            2,
        ),
        // 30 classes, of which 8 can be created
        (
            "$",
            "a class the creation screen does not offer; the row is in content.class_coefficient",
            22,
        ),
        ("ShortSword", "content.class_coefficient", 8),
    ];
    for (path, reason, times) in some {
        assert_eq!(
            dropped.get(&(path.to_owned(), reason)),
            Some(&times),
            "{path}: {reason}"
        );
    }
}

// --- sample rows -------------------------------------------------------------------------------------------

async fn level_exp_sample_row_equals_its_source(shared: &ImportedGroup) {
    // level_exp.md section 6: level 50 -> 8991124
    let stored = stored_row(shared, "content.level_exp", "level", 50).await;
    let source = source_line("dump_ram_LEVEL_UP.jsonl", "Level", 50);
    assert_eq!(stored.len(), 2);
    assert_eq!(stored["level"], source["Level"]);
    assert_eq!(
        stored["maximum_experience"].as_i64(),
        Some(source["MaxExp"].as_str().unwrap().parse().unwrap())
    );
    assert_eq!(stored["maximum_experience"].as_i64(), Some(8_991_124));
    // decision 2: the drop from level 85 to 86 is kept
    let rows = texts(
        shared.db.pool(),
        "SELECT level || ' ' || maximum_experience FROM content.level_exp WHERE level IN (85, 86) ORDER BY level",
    )
    .await;
    assert_eq!(rows, ["85 7987211031", "86 3543624531"]);
}

async fn class_coefficient_sample_row_equals_its_source(shared: &ImportedGroup) {
    let mapping = mapping("class_coefficient");
    let stored = stored_row(shared, "content.class_coefficient", "class", 112).await;
    let source = source_line("dump_ram_COEFFICIENT.jsonl", "sClassNum", 112);
    assert_eq!(stored.len(), mapping.columns.len());
    let mut compared = 0;
    for column in &mapping.columns {
        let ValueSource::Key { name, .. } = &column.value else {
            panic!("{}: {:?}", column.target, column.value);
        };
        let (actual, expected) = (&stored[&column.target], &source[name]);
        match column.ty {
            ColumnType::Integer => assert_eq!(actual.as_i64(), expected.as_i64(), "{name}"),
            #[allow(
                clippy::cast_possible_truncation,
                reason = "a real column holds the f32 of the source number"
            )]
            ColumnType::Real => assert_eq!(
                actual.as_f64().map(|v| v as f32),
                expected.as_f64().map(|v| v as f32),
                "{name}"
            ),
            other => panic!("{name}: {other:?}"),
        }
        compared += 1;
    }
    // vacuum guard: every column
    assert_eq!(compared, 16);
    // the documented values (class_coefficient.md section 6)
    let rows = texts(
        shared.db.pool(),
        "SELECT sword || ' ' || club || ' ' || health_factor || ' ' || intelligence_mana_factor || ' ' || stamina_mana_factor || ' ' || staff FROM content.class_coefficient WHERE class = 112",
    )
    .await;
    assert_eq!(rows, ["0.00025 0.00025 0.0015 0.0015 0 0.00015"]);
}

/// Start values per class family (class_start.md 1c, the mapping's params): STR, STA, DEX, INT, CHA,
/// stat points, stat status, HP, MP or SP, vital status.
const FAMILY_VALUES: [(i64, &str); 4] = [
    (0, "70 70 60 50 40 10 observed 41 21 observed"),
    (1, "60 55 70 55 50 10 guessed 36 16 observed"),
    (2, "50 40 50 75 75 10 guessed 32 62 guessed"),
    (3, "50 60 55 75 50 10 guessed 38 62 guessed"),
];

/// Race, nation and character class of the 16 rows (DT_CharacterGenderDefineGroupDB), sorted by race.
const COMBOS: [(i64, i64, i64); 16] = [
    (0, 2, 0),
    (2, 2, 1),
    (3, 2, 1),
    (4, 2, 2),
    (5, 2, 2),
    (6, 2, 3),
    (7, 2, 3),
    (8, 1, 0),
    (9, 1, 1),
    (10, 2, 0),
    (11, 1, 2),
    (12, 1, 3),
    (13, 1, 3),
    (14, 1, 1),
    (15, 1, 0),
    (16, 1, 2),
];

async fn class_start_holds_the_documented_rows(shared: &ImportedGroup) {
    let rows = texts(
        shared.db.pool(),
        "SELECT concat_ws(' ', race, nation, character_class, class, strength, stamina, dexterity, intelligence, charisma, stat_points, stat_status, maximum_health, maximum_mana, vital_status, zone_id) FROM content.class_start ORDER BY race",
    )
    .await;
    let expected: Vec<String> = COMBOS
        .iter()
        .map(|(race, nation, family)| {
            // class_start.md decision 3: 100 * nation + 6 + 2 * character class
            let class = 100 * nation + 6 + 2 * family;
            let values = FAMILY_VALUES.iter().find(|(f, _)| f == family).unwrap().1;
            format!("{race} {nation} {family} {class} {values} 7000")
        })
        .collect();
    assert_eq!(rows, expected);
}

async fn class_start_sample_row_equals_its_sources(shared: &ImportedGroup) {
    // class_start.md section 6: race 8
    let stored = stored_row(shared, "content.class_start", "race", 8).await;
    assert_eq!(stored.len(), mapping("class_start").columns.len());
    let expected = serde_json::json!({
        "race": 8, "nation": 1, "character_class": 0, "class": 106,
        "strength": 70, "stamina": 70, "dexterity": 60, "intelligence": 50, "charisma": 40,
        "stat_points": 10, "stat_status": "observed",
        "maximum_health": 41, "maximum_mana": 21, "vital_status": "observed",
        "zone_id": 7000,
    });
    let mut compared = 0;
    for (column, value) in expected.as_object().unwrap() {
        assert_eq!(&stored[column], value, "{column}");
        compared += 1;
    }
    // the start point: the actor of nation 1 in L_Dorion for zone 7000, `LunaskarCastleTown1_0`, and its
    // collision capsule
    for (column, value) in [
        ("position_x", -103_610.45),
        ("position_y", -2_891.393_6),
        ("position_z", -56.871_857),
    ] {
        assert_eq!(stored[column].as_f64(), Some(value), "{column}");
        compared += 1;
    }
    #[allow(
        clippy::cast_possible_truncation,
        reason = "a real column holds the f32 of the source number"
    )]
    for (column, value) in [("rotation_yaw", 0.0_f32), ("random_radius", 1_880.251_5)] {
        assert_eq!(
            stored[column].as_f64().map(|v| v as f32),
            Some(value),
            "{column}"
        );
        compared += 1;
    }
    // vacuum guard: every column
    assert_eq!(compared, 20);
}

// --- values ------------------------------------------------------------------------------------------------

/// Every enum of `catalog/enums`, by name, with its values.
fn catalog_enums() -> BTreeMap<String, BTreeSet<i64>> {
    let mut enums = BTreeMap::new();
    let mut dirs = vec![repository().join("catalog/enums")];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
                continue;
            }
            let file: toml::Table = toml::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
            for e in file.get("enum").and_then(|e| e.as_array()).unwrap() {
                let values = e["values"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| v["value"].as_integer().unwrap())
                    .collect::<BTreeSet<_>>();
                enums.insert(e["name"].as_str().unwrap().to_owned(), values);
            }
        }
    }
    enums
}

async fn enum_columns_hold_only_values_of_their_catalog_enum(shared: &ImportedGroup) {
    let enums = catalog_enums();
    let mut checked = Vec::new();
    for name in GROUP {
        let mapping = mapping(name);
        if mapping.kind != Kind::Imported {
            continue;
        }
        for column in &mapping.columns {
            let Some(enum_name) = &column.enum_name else {
                continue;
            };
            let known = enums
                .get(enum_name)
                .unwrap_or_else(|| panic!("{enum_name} is no catalog enum"));
            let values: Vec<i64> = sqlx::query_scalar(AssertSqlSafe(format!(
                "SELECT DISTINCT {}::bigint FROM {} ORDER BY 1",
                column.target, mapping.target
            )))
            .fetch_all(shared.db.pool())
            .await
            .unwrap();
            assert!(!values.is_empty());
            let unknown: Vec<_> = values.iter().filter(|v| !known.contains(v)).collect();
            assert!(
                unknown.is_empty(),
                "{}.{}: {unknown:?} not in {enum_name}",
                mapping.target,
                column.target
            );
            checked.push(format!("{}.{}", mapping.target, column.target));
        }
    }
    // vacuum guard: the four enum columns of class_start (class_coefficient.class has none, decision 2)
    assert_eq!(
        checked,
        [
            "content.class_start.race",
            "content.class_start.nation",
            "content.class_start.character_class",
            "content.class_start.class",
        ]
    );
}

async fn every_start_class_has_its_coefficient_row(shared: &ImportedGroup) {
    // class_start.md section 3: class_start_class_fkey, 0 violations; the six Kurian/Portu ids
    // (class_coefficient.md decision 3) have no start row
    let rows = texts(
        shared.db.pool(),
        "SELECT string_agg(class::text, ' ' ORDER BY class) FROM content.class_coefficient c WHERE NOT EXISTS (SELECT 1 FROM content.class_start s WHERE s.class = c.class)",
    )
    .await;
    assert_eq!(
        rows,
        ["101 102 103 104 105 107 109 111 113 114 115 201 202 203 204 205 207 209 211 213 214 215"]
    );
}

// --- the read-only checks, on one import --------------------------------------------------------------

#[tokio::test]
async fn read_only_checks_of_the_imported_group() {
    let (_dir, options) = group_options(&[]);
    let group = ImportedGroup::import(&options).await;
    check(
        "parity",
        group_imports_from_the_real_snapshot_with_parity(&group),
    )
    .await;
    check(
        "dropped list",
        the_report_lists_what_the_extractor_drops(&group),
    )
    .await;
    check(
        "level_exp sample",
        level_exp_sample_row_equals_its_source(&group),
    )
    .await;
    check(
        "class_coefficient sample",
        class_coefficient_sample_row_equals_its_source(&group),
    )
    .await;
    check(
        "class_start rows",
        class_start_holds_the_documented_rows(&group),
    )
    .await;
    check(
        "class_start sample",
        class_start_sample_row_equals_its_sources(&group),
    )
    .await;
    check(
        "enum columns",
        enum_columns_hold_only_values_of_their_catalog_enum(&group),
    )
    .await;
    check(
        "coefficient rows",
        every_start_class_has_its_coefficient_row(&group),
    )
    .await;
}

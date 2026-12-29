//! Group 14b (items), plan Task 14 Steps 5-6: the six imported item tables against the real snapshot of
//! build 2026-12-04, and the two game tables (`docs/data/tables/item*.md`, `inventory_slot.md`).
//! The group is imported ONCE (`read_only_checks_of_the_imported_group`, see `common/shared.rs`); the game
//! table tests keep their own databases (`RO_TEST_DB_URL` is mandatory).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]

mod common;
#[path = "group_14b/game.rs"]
mod game;
#[path = "group_14b/source.rs"]
mod source;

use std::fs;
use std::path::PathBuf;

use common::shared::{ImportedGroup, check};
use common::{BUILD, build, count, texts};
use ro_db::PgPool;
use ro_import::ImportOptions;
use ro_import::extract::ExtractorRegistry;
use ro_import::mapping::{Kind, Mapping, ValueSource, parse_mapping};
use ro_import::registry::RegistrySteps;
use tempfile::TempDir;

/// The mappings of the group.
const GROUP: [&str; 8] = [
    "item",
    "item_base",
    "item_set",
    "item_set_extra",
    "item_change",
    "item_rune_gear_score",
    "item_instance",
    "inventory_slot",
];

/// The imported tables and their rows in the snapshot (table documents, field "Rows").
/// The rows of build 2026-12-23 (P9-460): the item rows of its 45 `dump_ram_ITEMEXT_*` dumps (27,711; 12-04
/// had 27,682: 29 added, in ITEMEXT 0, 5, 6, 8, 9, 10, 12 and 18 to 22), ITEMBASE 2,834 (2 added) and
/// SET_ITEM 6,045 (50 added); the other three dumps are unchanged.
const IMPORTED: [(&str, i64); 6] = [
    ("content.item", 27711),
    ("content.item_base", 2834),
    ("content.item_change", 2681),
    ("content.item_rune_gear_score", 273),
    ("content.item_set", 6045),
    ("content.item_set_extra", 1976),
];

/// The repository root.
fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The mapping `docs/data/mapping/<name>.toml`.
fn mapping(name: &str) -> Mapping {
    let path = repository().join(format!("docs/data/mapping/{name}.toml"));
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    parse_mapping(name, &text, &ExtractorRegistry::builtin()).unwrap_or_else(|e| panic!("{e:?}"))
}

/// Options for the group alone: its mapping files are copied into a directory of their own, because
/// the full directory also holds the mappings of groups whose tables and extractors do not exist yet.
/// The snapshot is the real one.
fn group_options(only: Option<&str>) -> (TempDir, ImportOptions) {
    let dir = tempfile::tempdir().unwrap();
    for name in GROUP {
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
        only: only.map(ToOwned::to_owned),
        registry: ExtractorRegistry::builtin(),
        registries: RegistrySteps::builtin(),
        repository_root: repository(),
    };
    (dir, options)
}

async fn number(pool: &PgPool, sql: &str) -> i64 {
    let values = texts(pool, &format!("SELECT ({sql})::text")).await;
    values[0].parse().unwrap()
}

// --- parity ------------------------------------------------------------------------------------------------

async fn group_imports_from_the_real_snapshot_with_parity(shared: &ImportedGroup) {
    let db = &shared.db;

    let report = &shared.import;
    let mut imported: Vec<(String, i64, i64, i64, i64)> = report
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
    assert!(report.build_info_updated);

    let parity = &shared.parity;
    assert!(parity.complete);
    assert!(parity.is_parity(), "{:?}", parity.tables);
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

    // The import never writes the dynamic tables.
    assert_eq!(count(db.pool(), "game.item_instance").await, 0);
    assert_eq!(count(db.pool(), "game.inventory_slot").await, 0);
}

// --- sample rows -------------------------------------------------------------------------------------------

/// One row per imported table: mapping, key column, hard-coded key, and a column with its value as
/// the table document names it (section 6), so a wrong row cannot pass.
const SAMPLES: [(&str, &str, i64, &str, &str); 7] = [
    ("item", "item_id", 110010041, "name", "Basic Knife (+1)"),
    ("item", "item_id", 389020000, "name", "Great mana potion"),
    (
        "item_base",
        "item_base_id",
        110010000,
        "name",
        "Basic Knife",
    ),
    (
        "item_set",
        "item_set_id",
        1016384,
        "set_name",
        "Acc_Storms_|Earring|Earring|",
    ),
    (
        "item_set_extra",
        "item_set_extra_id",
        134955026,
        "set_name",
        "Arm_WRadiant8SET_+8.0_|Helmet|Pauldron|",
    ),
    (
        "item_change",
        "item_change_id",
        2538,
        "description",
        "Supreme Warlord Earring",
    ),
    (
        "item_rune_gear_score",
        "item_rune_gear_score_id",
        2,
        "description",
        "ACBONUS_COMMON",
    ),
];

async fn sample_rows_equal_the_source_column_by_column(imported: &ImportedGroup) {
    let db = &imported.db;
    let snapshot = repository().join("data/builds").join(BUILD);
    let mut tables = std::collections::BTreeSet::new();
    for (name, key_column, key, named_column, named_value) in SAMPLES {
        let mapping = mapping(name);
        assert_eq!(mapping.kind, Kind::Imported);
        let key_source = match &mapping
            .columns
            .iter()
            .find(|c| c.target == key_column)
            .unwrap()
            .value
        {
            ValueSource::Key { name, .. } => name.clone(),
            other => panic!("{name}.{key_column}: {other:?}"),
        };
        let source = source::row(&snapshot, &mapping, &key_source, key);
        let stored = source::stored_row(db.pool(), &mapping, key_column, key).await;
        assert_eq!(
            stored[named_column].as_str(),
            Some(named_value),
            "{name} {key}"
        );
        let compared = source::assert_same_row(&mapping, &source, &stored);
        // Vacuum guard: every column of the table was compared.
        assert_eq!(compared, mapping.columns.len(), "{name} {key}");
        assert!(compared >= 8, "{name}: {compared} columns");
        tables.insert(name);
    }
    assert_eq!(tables.len(), IMPORTED.len());

    // A few values written out, independent of the column-by-column comparison.
    let pool = db.pool();
    assert_eq!(
        number(
            pool,
            "SELECT extension_number FROM content.item WHERE item_id = 389020000"
        )
        .await,
        22
    );
    assert_eq!(
        number(
            pool,
            "SELECT rate FROM content.item_change WHERE item_change_id = 2538"
        )
        .await,
        2500
    );
    assert_eq!(
        number(
            pool,
            "SELECT recover_item_id FROM content.item_change WHERE item_change_id = 2538"
        )
        .await,
        310685122
    );
    assert_eq!(
        texts(pool, "SELECT warrior_gear_score_multiplier::text || ' ' || priest_gear_score_multiplier::text FROM content.item_rune_gear_score WHERE item_rune_gear_score_id = 2").await,
        ["0.5 0.5"]
    );
}

// --- values ------------------------------------------------------------------------------------------------

async fn enum_columns_hold_only_values_of_their_catalog_enum(imported: &ImportedGroup) {
    let db = &imported.db;
    let catalog = source::catalog_enums(&repository().join("catalog/enums"));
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
            let members = catalog
                .get(enum_name)
                .unwrap_or_else(|| panic!("enum {enum_name} is not in the catalog"));
            let values = texts(
                db.pool(),
                &format!(
                    "SELECT DISTINCT {}::text FROM {}",
                    column.target, mapping.target
                ),
            )
            .await;
            assert!(!values.is_empty(), "{}.{}", mapping.target, column.target);
            for value in values {
                let value: i64 = value.parse().unwrap();
                assert!(
                    members.contains(&value),
                    "{}.{} = {value} is not a member of {enum_name}",
                    mapping.target,
                    column.target
                );
            }
            checked.push(format!("{}.{}", mapping.target, column.target));
        }
    }
    // Vacuum guard: the five enum columns of the imported tables (table documents, section 6).
    checked.sort();
    assert_eq!(
        checked,
        [
            "content.item.given_item_flag",
            "content.item.item_class",
            "content.item_change.nation",
            "content.item_rune_gear_score.item_class",
            "content.item_rune_gear_score.rune_type",
        ]
    );
}

async fn every_item_a_recipe_names_exists(imported: &ImportedGroup) {
    // item_change.md section 3: no foreign key (0 = no item); the test checks the references instead.
    let db = &imported.db;
    let mapping = mapping("item_change");
    let columns: Vec<&str> = mapping
        .columns
        .iter()
        .map(|c| c.target.as_str())
        .filter(|c| {
            c.starts_with("required_item_id")
                || c.starts_with("given_item_id")
                || *c == "recover_item_id"
        })
        .collect();
    assert_eq!(columns.len(), 21);
    let list = columns
        .iter()
        .map(|c| format!("(c.{c})"))
        .collect::<Vec<_>>()
        .join(", ");
    let from = format!(
        "content.item_change c CROSS JOIN LATERAL (VALUES {list}) AS v(item_id) WHERE v.item_id <> 0"
    );
    // Vacuum guard: the number of references counted in the design (item.md section 4).
    assert_eq!(
        number(db.pool(), &format!("SELECT count(*) FROM {from}")).await,
        8269
    );
    assert_eq!(
        number(
            db.pool(),
            &format!(
                "SELECT count(*) FROM {from} AND NOT EXISTS (SELECT 1 FROM content.item i WHERE i.item_id = v.item_id)"
            )
        )
        .await,
        0
    );
}

async fn every_base_names_an_extension_table_with_rows(imported: &ImportedGroup) {
    // Gap report of item_base.md section 6: bases whose ext number has no rows. 0 with the complete data.
    let db = &imported.db;
    assert_eq!(
        number(
            db.pool(),
            "SELECT count(*) FROM content.item_base b WHERE NOT EXISTS (SELECT 1 FROM content.item i WHERE i.extension_number = b.extension_number)"
        )
        .await,
        0
    );
    assert_eq!(
        number(
            db.pool(),
            "SELECT count(DISTINCT extension_number) FROM content.item"
        )
        .await,
        42
    );
}

// --- the read-only checks, on one import --------------------------------------------------------------

#[tokio::test]
async fn read_only_checks_of_the_imported_group() {
    let (_dir, options) = group_options(None);
    let group = ImportedGroup::import(&options).await;
    check(
        "parity",
        group_imports_from_the_real_snapshot_with_parity(&group),
    )
    .await;
    check(
        "sample rows",
        sample_rows_equal_the_source_column_by_column(&group),
    )
    .await;
    check(
        "enum columns",
        enum_columns_hold_only_values_of_their_catalog_enum(&group),
    )
    .await;
    check("recipes", every_item_a_recipe_names_exists(&group)).await;
    check(
        "bases",
        every_base_names_an_extension_table_with_rows(&group),
    )
    .await;
}

//! Group 14c, skills and magic (`docs/data/tables/magic*.md`, approved 2026-12-07: K53, K52, K69):
//! migration `archive/content/0003_magic.sql` against the mappings and table documents, the import of the real
//! snapshot `data/builds/2026-12-04` with parity, one sample row per table, the enum values, and the
//! five companion tables `*_server_setting` that the import never touches.
//! The read-only checks share ONE import (`read_only_checks_of_the_imported_group`, see
//! `common/shared.rs`); every other test has its own database (`RO_TEST_DB_URL` is mandatory).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use common::shared::{ImportedGroup, check};
use common::{BUILD, build, count, exec, texts};
use ro_db::PgPool;
use ro_db::test_support::TestDb;
use ro_import::extract::ExtractorRegistry;
use ro_import::mapping::{Kind, Mapping, ValueSource, load_mappings};
use ro_import::registry::RegistrySteps;
use ro_import::value::ColumnType;
use ro_import::{ImportOptions, OrphanSettings, run_import, run_report};
use serde_json::Value;
use sqlx::AssertSqlSafe;
use tempfile::TempDir;

/// The imported tables of the group, their row count in the snapshot (table documents, section
/// "Rows") and the key of the sample row (table documents, section 6). Build 2026-12-23 (P9-460): MAGIC
/// 1,894 and MAGIC_TYPE18 226 rows, 3 more each than 12-04; the other dumps are unchanged.
const IMPORTED: &[(&str, i64, i64)] = &[
    ("magic", 1894, 29_923_582),
    ("magic_type_1", 276, 30_147_261),
    ("magic_type_2", 86, 30_154_407),
    ("magic_type_3", 665, 29_950_995),
    ("magic_type_4", 740, 29_923_582),
    ("magic_type_5", 26, 29_951_295),
    ("magic_type_6", 1, 30_056_957),
    ("magic_type_7", 18, 30_029_282),
    ("magic_type_8", 33, 29_960_744),
    ("magic_type_9", 17, 30_075_636),
    ("magic_type_18", 226, 29_951_237),
    ("magic_trigger", 24, 30_154_864),
];

/// The companion tables (K52) and the column comments of their HDKO-inspired columns (`magic.md` 4.7).
const COMPANIONS: &[(&str, &[(&str, &str)])] = &[
    (
        "magic_server_setting",
        &[
            ("ice_lightning_status_rate", "HDKO: magics.ice_light_rate"),
            ("is_operator_skill", "HDKO: magics.isopskill"),
            (
                "success_rate_percent",
                "server: new; stands in for content.magic.success_rate, the chance of a debuff (guessed); unit: percent",
            ),
        ],
    ),
    (
        "magic_type_1_server_setting",
        &[
            (
                "player_damage_percent",
                "HDKO: magic_type1.adddmgperctouser; unit: percent x 1",
            ),
            (
                "monster_damage_percent",
                "HDKO: magic_type1.adddmgperctonpc; unit: percent x 1",
            ),
        ],
    ),
    (
        "magic_type_2_server_setting",
        &[
            (
                "player_damage_percent",
                "HDKO: magic_type2.adddmgperctouser; unit: percent x 1",
            ),
            (
                "monster_damage_percent",
                "HDKO: magic_type2.adddmgperctonpc; unit: percent x 1",
            ),
        ],
    ),
    (
        "magic_type_3_server_setting",
        &[
            (
                "player_damage_percent",
                "HDKO: magic_type3.adddmgperctouser; unit: percent x 1",
            ),
            (
                "monster_damage_percent",
                "HDKO: magic_type3.adddmgperctonpc; unit: percent x 1",
            ),
        ],
    ),
    (
        "magic_type_4_server_setting",
        &[("is_passive_ability", "HDKO: magic_type4.isabilty")],
    ),
];

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn group_tables() -> impl Iterator<Item = &'static str> {
    IMPORTED
        .iter()
        .map(|(t, _, _)| *t)
        .chain(COMPANIONS.iter().map(|(t, _)| *t))
}

/// The mapping files of this group only, so the import and the report cover exactly its tables
/// (the tables of the other groups do not exist in this migration state).
struct Group {
    _dir: TempDir,
    options: ImportOptions,
    mappings: BTreeMap<String, Mapping>,
}

fn group() -> Group {
    let dir = tempfile::tempdir().unwrap();
    let source = repository().join("docs/data/mapping");
    for table in group_tables() {
        let name = format!("{table}.toml");
        fs::copy(source.join(&name), dir.path().join(&name)).unwrap();
    }
    let registry = ExtractorRegistry::builtin();
    let mappings = load_mappings(dir.path(), &registry)
        .unwrap()
        .into_iter()
        .map(|m| (m.target.table().to_owned(), m))
        .collect::<BTreeMap<_, _>>();
    assert_eq!(mappings.len(), IMPORTED.len() + COMPANIONS.len());
    let options = ImportOptions {
        builds_dir: repository().join("data/builds"),
        build: build(BUILD),
        mapping_dir: dir.path().to_owned(),
        only: None,
        registry,
        registries: RegistrySteps::builtin(),
        repository_root: repository(),
    };
    Group {
        _dir: dir,
        options,
        mappings,
    }
}

/// The source rows of a mapping (one plain JSONL block) by the value of the key column.
fn source_rows(mapping: &Mapping) -> BTreeMap<i64, serde_json::Map<String, Value>> {
    assert_eq!(mapping.sources.len(), 1, "{}", mapping.target);
    let block = &mapping.sources[0];
    assert_eq!(block.files.len(), 1);
    assert!(block.extractor.is_none());
    let key = key_source(mapping);
    let path = repository()
        .join("data/builds")
        .join(BUILD)
        .join(&block.files[0]);
    let text = fs::read_to_string(&path).unwrap();
    text.lines()
        .map(|line| {
            let Value::Object(row) = serde_json::from_str(line).unwrap() else {
                panic!("{}: not an object", path.display());
            };
            (row[&key].as_i64().unwrap(), row)
        })
        .collect()
}

fn source_name(value: &ValueSource) -> &str {
    match value {
        ValueSource::Key { name, .. } => name,
        other => panic!("not a plain source key: {other:?}"),
    }
}

fn key_source(mapping: &Mapping) -> String {
    let key: Vec<_> = mapping.key_columns().collect();
    assert_eq!(key.len(), 1, "{}", mapping.target);
    source_name(&key[0].value).to_owned()
}

// --- the import -------------------------------------------------------------------------------------

/// The checked references of the group (`[[reference]]`; `magic.md` 3 and 4.3, `magic_type_18.md` 3,
/// `magic_trigger.md` 3): every count the documents state is reproduced. Item numbers need
/// `content.item` (group 14b) and the targets of group 14g (`skill_tree_page`, `magic_flying_effect`,
/// `skill_actor`), imported here too.
#[tokio::test]
async fn checked_references_reproduce_the_documented_counts() {
    let db = TestDb::pooled().await;
    let group = group();
    for referred in [
        "item",
        "skill_tree_page",
        "magic_flying_effect",
        "skill_actor",
    ] {
        fs::copy(
            repository().join(format!("docs/data/mapping/{referred}.toml")),
            group.options.mapping_dir.join(format!("{referred}.toml")),
        )
        .unwrap();
    }
    run_import(db.pool(), &group.options).await.unwrap();
    let report = run_report(db.pool(), &group.options).await.unwrap();
    assert!(report.is_parity(), "{report}");

    let declared: usize = group.mappings.values().map(|m| m.references.len()).sum();
    // vacuum guard: magic 3 + 2 x 10 type tables, each type table 1, type 18 one more, trigger 2
    assert_eq!(declared, 23 + 10 + 1 + 2);
    assert_eq!(
        report.references.len() + report.pending_references.len(),
        declared,
        "{report}"
    );
    let mismatches: Vec<_> = report
        .references
        .iter()
        .filter(|r| !r.matches_expectation() || r.expected.is_none())
        .collect();
    assert!(
        mismatches.is_empty(),
        "{mismatches:#?}
{report}"
    );
    // the targets of group 14g are imported too, so no reference waits
    assert!(report.pending_references.is_empty(), "{report}");
    let counted: BTreeSet<&str> = report
        .references
        .iter()
        .flat_map(|r| r.reference.split(' ').filter(|w| w.starts_with("content.")))
        .map(|w| w.trim_end_matches(','))
        .collect();
    for target in [
        "content.magic_flying_effect(flying_effect_id)",
        "content.skill_actor(action_id)",
        "content.skill_tree_page(skill_page_id)",
    ] {
        assert!(counted.contains(target), "{target}: {counted:?}");
    }
    let items = report
        .references
        .iter()
        .find(|r| r.reference.starts_with("required_item_id"))
        .unwrap();
    assert_eq!(
        items.values,
        [
            "381001000",
            "389082000",
            "389340000",
            "389350000",
            "389360000",
            "389400000",
            "399285000"
        ]
    );
    // the documented 59 skills without a type row (44 via the first, 15 via the second type)
    let without_type_row: i64 = report
        .references
        .iter()
        .filter(|r| r.table == "content.magic" && r.reference.contains("effect_type"))
        .map(|r| r.violations)
        .sum();
    assert_eq!(without_type_row, 59);
}

#[allow(
    clippy::print_stdout,
    reason = "prints the report like the other group tests"
)]
async fn the_group_imports_from_the_real_snapshot_with_parity(shared: &ImportedGroup) {
    let db = &shared.db;
    let import = &shared.import;
    assert!(import.build_info_updated);
    let imported: BTreeMap<&str, (i64, i64)> = import
        .tables
        .iter()
        .map(|t| (t.table.as_str(), (t.db_rows, t.diff)))
        .collect();
    for (table, rows, _) in IMPORTED {
        let name = format!("content.{table}");
        assert_eq!(imported.get(name.as_str()), Some(&(*rows, 0)), "{name}");
        assert_eq!(count(db.pool(), &name).await, *rows, "{name}");
    }
    assert_eq!(imported.len(), IMPORTED.len());

    let report = &shared.parity;
    println!("{report}");
    assert!(report.is_parity(), "{report}");
    assert_eq!(report.tables.len(), IMPORTED.len());
    for t in &report.tables {
        assert_eq!(
            (t.diff, t.missing, t.extra, t.changed, t.collapsed_rows),
            (0, 0, 0, 0, 0),
            "{}",
            t.table
        );
    }
    assert!(report.orphan_settings.is_empty());
}

async fn a_sample_row_of_every_table_equals_its_source_row(shared: &ImportedGroup) {
    let group = group();
    let db = &shared.db;
    let mut compared = 0;
    for (table, _, key) in IMPORTED {
        let mapping = &group.mappings[*table];
        let source = &source_rows(mapping)[key];
        let key_column = &mapping.key[0];
        let row: String = sqlx::query_scalar(AssertSqlSafe(format!(
            "SELECT row_to_json(t)::text FROM content.{table} t WHERE {key_column} = $1"
        )))
        .bind(i32::try_from(*key).unwrap())
        .fetch_one(db.pool())
        .await
        .unwrap();
        let Value::Object(row) = serde_json::from_str(&row).unwrap() else {
            panic!("{table}: not an object");
        };
        assert_eq!(row.len(), mapping.columns.len(), "{table}: {row:?}");
        for column in &mapping.columns {
            let expected = &source[source_name(&column.value)];
            let actual = &row[&column.target];
            let at = format!("{table}.{} (key {key})", column.target);
            match column.ty {
                ColumnType::SmallInt | ColumnType::Integer | ColumnType::BigInt => {
                    assert_eq!(actual.as_i64(), Some(expected.as_i64().unwrap()), "{at}");
                }
                #[allow(
                    clippy::cast_possible_truncation,
                    reason = "a real column holds the f32 of the source number"
                )]
                ColumnType::Real => assert_eq!(
                    actual.as_f64().map(|v| v as f32),
                    Some(expected.as_f64().unwrap() as f32),
                    "{at}"
                ),
                ColumnType::Text => {
                    assert_eq!(actual.as_str(), Some(expected.as_str().unwrap()), "{at}");
                }
                other => panic!("{at}: unexpected type {other:?}"),
            }
            compared += 1;
        }
    }
    // vacuum guard: every column of every imported table (27 + 22 + 11 + 9 + 34 + 4 + 26 + 14 + 8 + 14
    // + 5 + 10)
    assert_eq!(compared, 184);
}

async fn the_sample_rows_hold_the_documented_values(shared: &ImportedGroup) {
    let db = &shared.db;
    let rows = texts(
        db.pool(),
        "SELECT magic_id || ' ' || english_name || ' ' || first_effect_type || ' ' || special_type FROM content.magic WHERE magic_id = 29923582",
    )
    .await;
    assert_eq!(rows, ["29923582 Actor Shocking Footsteps 4 0"]);
    // plain 109556 "Hatred" is stored under the plain number 1 (magic.md 4.2), its effect row under 109556
    let hatred = 109_556 ^ 30_249_183;
    let rows = texts(
        db.pool(),
        &format!(
            "SELECT 'magic ' || count(*) FROM content.magic WHERE magic_id = {hatred} UNION ALL SELECT 'type_3 ' || count(*) FROM content.magic_type_3 WHERE magic_id = {hatred}"
        ),
    )
    .await;
    assert_eq!(rows, ["magic 0", "type_3 1"]);
}

async fn enum_columns_hold_only_values_of_their_catalog_enum(shared: &ImportedGroup) {
    let group = group();
    let db = &shared.db;
    let enums = catalog_enums();
    let mut checked = 0;
    for mapping in group.mappings.values() {
        for column in &mapping.columns {
            let Some(name) = &column.enum_name else {
                continue;
            };
            let known = enums
                .get(name)
                .unwrap_or_else(|| panic!("{name} is no catalog enum"));
            let values: Vec<i64> = sqlx::query_scalar(AssertSqlSafe(format!(
                "SELECT DISTINCT {}::bigint FROM {} ORDER BY 1",
                column.target, mapping.target
            )))
            .fetch_all(db.pool())
            .await
            .unwrap();
            assert!(!values.is_empty());
            let unknown: Vec<_> = values.iter().filter(|v| !known.contains(v)).collect();
            assert!(
                unknown.is_empty(),
                "{}.{}: {unknown:?} not in {name}",
                mapping.target,
                column.target
            );
            checked += 1;
        }
    }
    // vacuum guard: target_type, special_type, base_type, charge_type, execution_type, allowed_nation
    assert_eq!(checked, 6);
}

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

// --- the migration ----------------------------------------------------------------------------------

/// Name, type, NOT NULL and comment of the columns of a table, in column order.
async fn columns(pool: &PgPool, table: &str) -> Vec<(String, String, bool, Option<String>)> {
    sqlx::query_as(
        "SELECT a.attname::text, format_type(a.atttypid, a.atttypmod), a.attnotnull, col_description(a.attrelid, a.attnum) \
         FROM pg_attribute a WHERE a.attrelid = $1::regclass AND a.attnum > 0 AND NOT a.attisdropped ORDER BY a.attnum",
    )
    .bind(format!("content.{table}"))
    .fetch_all(pool)
    .await
    .unwrap()
}

/// The table comment as the table document states it.
fn documented_table_comment(table: &str) -> String {
    let path = repository().join(format!("docs/data/tables/{table}.md"));
    let text = fs::read_to_string(path).unwrap();
    let line = text
        .lines()
        .find_map(|l| l.strip_prefix("| Table comment | `"))
        .unwrap_or_else(|| panic!("{table}.md has no table comment"));
    line.strip_suffix("` |").unwrap().to_owned()
}

/// The table comment in the first line of the mapping file.
fn mapped_table_comment(table: &str) -> String {
    let path = repository().join(format!("docs/data/mapping/{table}.toml"));
    let text = fs::read_to_string(path).unwrap();
    let prefix = format!("# COMMENT ON TABLE content.{table}: ");
    text.lines()
        .next()
        .and_then(|l| l.strip_prefix(&prefix))
        .unwrap_or_else(|| panic!("{table}.toml has no table comment"))
        .to_owned()
}

#[tokio::test]
async fn the_tables_match_their_mappings_and_documents() {
    let db = TestDb::tx().await;
    let group = group();
    let hdko: BTreeMap<(&str, &str), &str> = COMPANIONS
        .iter()
        .flat_map(|(t, cs)| cs.iter().map(move |(c, comment)| ((*t, *c), *comment)))
        .collect();
    let mut compared = 0;
    for table in group_tables() {
        let mapping = &group.mappings[table];
        let companion = mapping.kind == Kind::ServerOwned;
        assert_eq!(
            mapping.kind,
            if companion {
                Kind::ServerOwned
            } else {
                Kind::Imported
            }
        );
        let expected: Vec<(String, String, bool, Option<String>)> = mapping
            .columns
            .iter()
            .map(|c| {
                let mut comment = match &c.value {
                    ValueSource::Key { name, .. } => format!("Rise: {name}"),
                    ValueSource::NotImported { original: None } if c.target == "magic_id" => {
                        let parent = table.strip_suffix("_server_setting").unwrap();
                        format!("server: new; magic_id of content.{parent}")
                    }
                    ValueSource::NotImported { original: None } => {
                        hdko[&(table, c.target.as_str())].to_owned()
                    }
                    other => panic!("{table}.{}: {other:?}", c.target),
                };
                // the companions' HDKO comments above already name their unit
                if !companion && let Some(unit) = c.unit {
                    comment.push_str(&format!("; unit: {}", unit.comment_word()));
                }
                if let Some(e) = &c.enum_name {
                    comment.push_str(&format!("; enum: {e}"));
                }
                (
                    c.target.clone(),
                    c.ty.sql_name().to_owned(),
                    !c.nullable,
                    Some(comment),
                )
            })
            .collect();
        assert_eq!(columns(db.pool(), table).await, expected, "{table}");
        compared += expected.len();

        let comment: Option<String> =
            sqlx::query_scalar("SELECT obj_description($1::regclass, 'pg_class')")
                .bind(format!("content.{table}"))
                .fetch_one(db.pool())
                .await
                .unwrap();
        assert_eq!(
            comment.as_deref(),
            Some(mapped_table_comment(table).as_str())
        );
        assert_eq!(mapped_table_comment(table), documented_table_comment(table));

        // only the primary key: no foreign key, check, unique constraint or other index (table
        // documents, section 3); NOT NULL constraints (PostgreSQL 18 lists them too) are compared above
        let constraints = texts(
            db.pool(),
            &format!(
                "SELECT conname || ' ' || contype::text || ' ' || pg_get_constraintdef(oid) FROM pg_constraint WHERE conrelid = 'content.{table}'::regclass AND contype <> 'n'"
            ),
        )
        .await;
        let key = if companion {
            "magic_id".to_owned()
        } else {
            mapping.key.join(", ")
        };
        assert_eq!(
            constraints,
            [format!("{table}_pkey p PRIMARY KEY ({key})")],
            "{table}"
        );
        let indexes = texts(
            db.pool(),
            &format!("SELECT indexrelid::regclass::text FROM pg_index WHERE indrelid = 'content.{table}'::regclass"),
        )
        .await;
        assert_eq!(indexes, [format!("content.{table}_pkey")], "{table}");
    }
    // vacuum guard: 184 imported and 15 companion columns
    assert_eq!(compared, 199);
}

#[tokio::test]
async fn companion_tables_hold_only_decided_rows_and_only_the_key_is_required() {
    let db = TestDb::tx().await;
    let group = group();
    for (table, settings) in COMPANIONS {
        // The two rows of K244 (1): the chance of Thunder Shock.
        let rows = if *table == "magic_server_setting" {
            2
        } else {
            0
        };
        assert_eq!(count(db.pool(), &format!("content.{table}")).await, rows);
        let mapping = &group.mappings[*table];
        let nullable: Vec<&str> = mapping
            .columns
            .iter()
            .filter(|c| c.nullable)
            .map(|c| c.target.as_str())
            .collect();
        let named: Vec<&str> = settings.iter().map(|(c, _)| *c).collect();
        assert_eq!(nullable, named, "{table}");
        assert_eq!(mapping.columns[0].target, "magic_id");
        assert!(!mapping.columns[0].nullable);
    }
}

// --- the companion tables ---------------------------------------------------------------------------

#[tokio::test]
async fn the_import_never_touches_the_companion_tables_and_the_report_lists_orphans() {
    let db = TestDb::pooled().await;
    let group = group();
    // 29923582 exists in magic and magic_type_4; 1 and 2 exist nowhere
    exec(
        db.pool(),
        "INSERT INTO content.magic_server_setting VALUES (29923582, 30, true), (1, NULL, false);
         INSERT INTO content.magic_type_1_server_setting VALUES (30147261, 120, NULL);
         INSERT INTO content.magic_type_2_server_setting VALUES (2, 90, 90);
         INSERT INTO content.magic_type_4_server_setting VALUES (29923582, true);",
    )
    .await;
    let before = companion_rows(db.pool()).await;
    run_import(db.pool(), &group.options).await.unwrap();
    assert_eq!(companion_rows(db.pool()).await, before);
    // The 5 rows above and the 2 of K244 (1).
    assert_eq!(before.len(), 7);
    assert_eq!(
        count(db.pool(), "content.magic_type_3_server_setting").await,
        0
    );

    let report = run_report(db.pool(), &group.options).await.unwrap();
    // operator data is no content difference
    assert!(report.is_parity(), "{report}");
    assert_eq!(
        report.orphan_settings,
        [
            OrphanSettings {
                table: "content.magic_server_setting".to_owned(),
                parent: "content.magic".to_owned(),
                keys: vec!["1".to_owned()],
            },
            OrphanSettings {
                table: "content.magic_type_2_server_setting".to_owned(),
                parent: "content.magic_type_2".to_owned(),
                keys: vec!["2".to_owned()],
            },
        ]
    );
    let text = report.to_string();
    assert!(
        text.contains("content.magic_type_2_server_setting (row of content.magic_type_2 gone): 2"),
        "{text}"
    );
    // reported, never deleted
    assert_eq!(companion_rows(db.pool()).await, before);
}

async fn companion_rows(pool: &PgPool) -> Vec<String> {
    texts(
        pool,
        "SELECT 's ' || xmin::text || ' ' || magic_id || ' ' || coalesce(ice_lightning_status_rate::text, '-') || ' ' || coalesce(is_operator_skill::text, '-') FROM content.magic_server_setting \
         UNION ALL SELECT 't1 ' || xmin::text || ' ' || magic_id || ' ' || coalesce(player_damage_percent::text, '-') || ' ' || coalesce(monster_damage_percent::text, '-') FROM content.magic_type_1_server_setting \
         UNION ALL SELECT 't2 ' || xmin::text || ' ' || magic_id || ' ' || player_damage_percent || ' ' || monster_damage_percent FROM content.magic_type_2_server_setting \
         UNION ALL SELECT 't4 ' || xmin::text || ' ' || magic_id || ' ' || is_passive_ability FROM content.magic_type_4_server_setting \
         ORDER BY 1",
    )
    .await
}

// --- the read-only checks, on one import --------------------------------------------------------------

#[tokio::test]
async fn read_only_checks_of_the_imported_group() {
    let group = ImportedGroup::import(&group().options).await;
    check(
        "parity",
        the_group_imports_from_the_real_snapshot_with_parity(&group),
    )
    .await;
    check(
        "sample rows",
        a_sample_row_of_every_table_equals_its_source_row(&group),
    )
    .await;
    check(
        "documented values",
        the_sample_rows_hold_the_documented_values(&group),
    )
    .await;
    check(
        "enum columns",
        enum_columns_hold_only_values_of_their_catalog_enum(&group),
    )
    .await;
}

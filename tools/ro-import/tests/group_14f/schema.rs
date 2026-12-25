//! The migration of group 14f against the mappings and table documents (section 3), and the refusals
//! of its constraints.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use ro_db::PgPool;
use ro_db::test_support::TestDb;
use ro_import::mapping::{Kind, ValueSource};

use super::common::{exec, texts};
use super::{group_tables, mapping, repository};

/// Every enum of `catalog/enums`, by name, with its values.
pub fn catalog_enums() -> BTreeMap<String, BTreeSet<i64>> {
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

/// The comment N-24 asks for: `Rise: <original>` (`server: new` for a column Rise does not have), the
/// unit word and the enum.
fn expected_comment(kind: Kind, column: &ro_import::mapping::Column) -> String {
    let mut comment = match (&column.value, kind) {
        (ValueSource::Key { name, .. }, _) => format!("Rise: {name}"),
        (ValueSource::Line, _) => "server: new; row number of the source file ($line)".to_owned(),
        (ValueSource::NotImported { original: Some(o) }, _) => format!("Rise: {o}"),
        (ValueSource::NotImported { original: None }, _) => "server: new".to_owned(),
        (other, _) => panic!("{}: {other:?}", column.target),
    };
    if let Some(unit) = column.unit {
        comment.push_str(&format!("; unit: {}", unit.comment_word()));
    }
    if let Some(e) = &column.enum_name {
        comment.push_str(&format!("; enum: {e}"));
    }
    comment
}

/// Constraints other than NOT NULL (`conname contype definition`) and indexes of every table
/// (table documents, section 3). zone_map has no foreign key to content.map: content.map is imported,
/// so the seed rows could not name a map when the migration runs; a checked reference replaces it.
fn expected_keys() -> BTreeMap<&'static str, (Vec<&'static str>, Vec<&'static str>)> {
    BTreeMap::from([
        (
            "map",
            (
                vec!["map_pkey p PRIMARY KEY (map_name)"],
                vec!["map_map_package_idx"],
            ),
        ),
        (
            "map_poi",
            (
                vec![
                    "map_poi_map_name_fkey f FOREIGN KEY (map_name) REFERENCES content.map(map_name) ON DELETE RESTRICT",
                    "map_poi_pkey p PRIMARY KEY (source_row)",
                ],
                vec!["map_poi_identifier_idx", "map_poi_map_name_idx"],
            ),
        ),
        (
            "npc_template",
            (vec!["npc_template_pkey p PRIMARY KEY (npc_id)"], vec![]),
        ),
        (
            "npc_template_variant",
            (
                vec!["npc_template_variant_pkey p PRIMARY KEY (row_name)"],
                vec![],
            ),
        ),
        (
            "npc_ai_setting",
            (
                vec!["npc_ai_setting_pkey p PRIMARY KEY (row_name)"],
                vec!["npc_ai_setting_npc_id_idx"],
            ),
        ),
        (
            "npc_ai_behavior",
            (
                vec!["npc_ai_behavior_pkey p PRIMARY KEY (row_name, behavior_configuration)"],
                vec![],
            ),
        ),
        (
            "npc_ai_trigger",
            (
                vec![
                    "npc_ai_trigger_pkey p PRIMARY KEY (row_name, behavior_configuration, trigger_list, trigger_index)",
                ],
                vec![],
            ),
        ),
        (
            "npc_agree_mode",
            (
                vec!["npc_agree_mode_pkey p PRIMARY KEY (row_name, turn_index, mode_index)"],
                vec![],
            ),
        ),
        (
            "npc_agree_spawn",
            (
                vec![
                    "npc_agree_spawn_pkey p PRIMARY KEY (row_name, turn_index, mode_index, spawn_index)",
                    "npc_agree_spawn_spawn_npc_id_fkey f FOREIGN KEY (spawn_npc_id) REFERENCES content.npc_template(npc_id) ON DELETE RESTRICT",
                ],
                // covering index of the foreign key (content 0015, K109)
                vec!["npc_agree_spawn_spawn_npc_id_fk_idx"],
            ),
        ),
        (
            "npc_stat",
            (vec!["npc_stat_pkey p PRIMARY KEY (npc_id)"], vec![]),
        ),
        (
            "npc_stat_value_status",
            (
                vec![
                    "npc_stat_value_status_npc_id_fkey f FOREIGN KEY (npc_id) REFERENCES content.npc_stat(npc_id) ON DELETE RESTRICT",
                    "npc_stat_value_status_pkey p PRIMARY KEY (npc_id, column_name)",
                ],
                vec![],
            ),
        ),
        (
            "npc_server_template",
            (
                vec!["npc_server_template_pkey p PRIMARY KEY (npc_id)"],
                vec![],
            ),
        ),
        (
            "deathmatch_character_data",
            (
                vec![
                    "deathmatch_character_data_pkey p PRIMARY KEY (deathmatch_preset_id, job_id, level)",
                ],
                vec![],
            ),
        ),
        (
            "zone_definition",
            (vec!["zone_definition_pkey p PRIMARY KEY (zone_id)"], vec![]),
        ),
        (
            "zone_map",
            (
                vec![
                    "zone_map_pkey p PRIMARY KEY (zone_id, level_path)",
                    "zone_map_zone_id_fkey f FOREIGN KEY (zone_id) REFERENCES content.zone_definition(zone_id) ON DELETE RESTRICT",
                ],
                vec!["zone_map_level_path_idx", "zone_map_zone_id_is_default_idx"],
            ),
        ),
        (
            "zone_channel_rule",
            (
                vec![
                    "zone_channel_rule_pkey p PRIMARY KEY (zone_id, channel_id)",
                    "zone_channel_rule_zone_id_fkey f FOREIGN KEY (zone_id) REFERENCES content.zone_definition(zone_id) ON DELETE RESTRICT",
                ],
                vec![],
            ),
        ),
        (
            "zone_requirement",
            (
                vec![
                    "zone_requirement_pkey p PRIMARY KEY (zone_id)",
                    "zone_requirement_zone_id_fkey f FOREIGN KEY (zone_id) REFERENCES content.zone_definition(zone_id) ON DELETE RESTRICT",
                ],
                vec![],
            ),
        ),
        (
            "map_level_setting",
            (
                vec!["map_level_setting_pkey p PRIMARY KEY (level_name)"],
                vec![],
            ),
        ),
        (
            "map_start_point",
            (
                vec!["map_start_point_pkey p PRIMARY KEY (level_path, actor_name)"],
                vec!["map_start_point_level_path_idx"],
            ),
        ),
        (
            "map_gate",
            (
                vec![
                    "map_gate_level_path_gate_guid_key u UNIQUE (level_path, gate_guid)",
                    "map_gate_pkey p PRIMARY KEY (level_path, actor_name)",
                ],
                vec!["map_gate_level_path_gate_guid_key"],
            ),
        ),
        (
            "map_gate_destination",
            (
                vec![
                    "map_gate_destination_level_path_actor_name_fkey f FOREIGN KEY (level_path, actor_name) REFERENCES content.map_gate(level_path, actor_name) ON DELETE RESTRICT",
                    "map_gate_destination_pkey p PRIMARY KEY (level_path, actor_name, list_index)",
                ],
                vec![],
            ),
        ),
        (
            "map_region",
            (
                vec!["map_region_pkey p PRIMARY KEY (level_path, actor_name)"],
                vec!["map_region_level_path_idx"],
            ),
        ),
        (
            "map_region_point",
            (
                vec![
                    "map_region_point_level_path_actor_name_fkey f FOREIGN KEY (level_path, actor_name) REFERENCES content.map_region(level_path, actor_name) ON DELETE RESTRICT",
                    "map_region_point_pkey p PRIMARY KEY (level_path, actor_name, curve, point_index)",
                ],
                vec![],
            ),
        ),
        (
            "map_region_skill_rule",
            (
                vec![
                    "map_region_skill_rule_level_path_actor_name_fkey f FOREIGN KEY (level_path, actor_name) REFERENCES content.map_region(level_path, actor_name) ON DELETE RESTRICT",
                    "map_region_skill_rule_magic_id_fkey f FOREIGN KEY (magic_id) REFERENCES content.magic(magic_id) ON DELETE RESTRICT",
                    "map_region_skill_rule_pkey p PRIMARY KEY (level_path, actor_name, rule_list, class_list, list_index)",
                ],
                // covering index of the foreign key on magic_id (content 0015, K109)
                vec!["map_region_skill_rule_magic_id_fk_idx"],
            ),
        ),
    ])
}

#[tokio::test]
async fn the_tables_match_their_mappings_and_documents() {
    let db = TestDb::tx().await;
    let keys = expected_keys();
    let mut compared = 0;
    let mut tables = 0;
    for table in group_tables() {
        let mapping = mapping(table);
        let expected: Vec<(String, String, bool, Option<String>)> = mapping
            .columns
            .iter()
            .map(|c| {
                (
                    c.target.clone(),
                    c.ty.sql_name().to_owned(),
                    !c.nullable,
                    Some(expected_comment(mapping.kind, c)),
                )
            })
            .collect();
        assert_eq!(columns(db.pool(), table).await, expected, "{table}");
        compared += expected.len();

        let comment = texts(
            db.pool(),
            &format!("SELECT obj_description('content.{table}'::regclass, 'pg_class')"),
        )
        .await;
        assert!(
            comment[0].starts_with("Rise: ") || comment[0].starts_with("server: new; "),
            "{table}: {comment:?}"
        );

        let (constraints, indexes) = &keys[table];
        let found = texts(
            db.pool(),
            &format!(
                "SELECT conname || ' ' || contype::text || ' ' || pg_get_constraintdef(oid) FROM pg_constraint WHERE conrelid = 'content.{table}'::regclass AND contype <> 'n' ORDER BY conname"
            ),
        )
        .await;
        assert_eq!(found, *constraints, "{table}");
        let mut expected_indexes: Vec<String> = indexes
            .iter()
            .map(|i| format!("content.{i}"))
            .chain([format!("content.{table}_pkey")])
            .collect();
        expected_indexes.sort();
        let found = texts(
            db.pool(),
            &format!("SELECT indexrelid::regclass::text FROM pg_index WHERE indrelid = 'content.{table}'::regclass ORDER BY 1"),
        )
        .await;
        assert_eq!(found, expected_indexes, "{table}");
        tables += 1;
    }
    assert_eq!(tables, 24);
    // vacuum guard: 292 imported columns that import now (npc_ai_behavior.animation_count of content
    // migration 0038 included, the three trigger paths of npc_agree_mode of content migration 0132,
    // K243 (1), commit 1bfc855b4), 34 + 18 + 6 of the region tables, 61 + 5 + 5 + 39 + 8 + 8 + 5
    // server-owned columns (npc_stat: 60 + box_drop_type of content migration 0014; zone_map: 7 +
    // landing_level_number of content migration 0300)
    assert_eq!(compared, 292 + 58 + 131);
    // the one partial unique index: one default level per zone
    assert_eq!(
        texts(
            db.pool(),
            "SELECT pg_get_indexdef('content.zone_map_zone_id_is_default_idx'::regclass)"
        )
        .await,
        [
            "CREATE UNIQUE INDEX zone_map_zone_id_is_default_idx ON content.zone_map USING btree (zone_id) WHERE is_default"
        ]
    );
}

/// Runs `sql` and expects the error SQLSTATE `code`.
async fn refused(pool: &PgPool, sql: &str, code: &str) {
    let error = sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_owned()))
        .execute(pool)
        .await
        .expect_err(sql);
    let state = error
        .as_database_error()
        .and_then(|e| e.code())
        .map(|c| c.into_owned());
    assert_eq!(state.as_deref(), Some(code), "{sql}: {error}");
}

const FOREIGN_KEY: &str = "23503";
const RESTRICT: &str = "23001";
const UNIQUE: &str = "23505";
const NOT_NULL: &str = "23502";

#[tokio::test]
async fn the_constraints_of_the_server_owned_tables_refuse_bad_rows() {
    let db = TestDb::pooled().await;
    let pool = db.pool();
    // zone_map: unknown zone, a second default level, a zone row in use
    refused(
        pool,
        "INSERT INTO content.zone_map VALUES (12345, '/Game/Maps/X/L_X', NULL, 'only', false, 'guessed', 'test')",
        FOREIGN_KEY,
    )
    .await;
    refused(
        pool,
        "INSERT INTO content.zone_map VALUES (7000, '/Game/Maps/X/L_X', NULL, 'only', true, 'guessed', 'test')",
        UNIQUE,
    )
    .await;
    exec(
        pool,
        "INSERT INTO content.zone_map VALUES (7000, '/Game/Maps/X/L_X', NULL, 'candidate', false, 'guessed', 'test')",
    )
    .await;
    refused(
        pool,
        "DELETE FROM content.zone_definition WHERE zone_id = 7000",
        RESTRICT,
    )
    .await;
    // zone rules need their zone
    refused(
        pool,
        "INSERT INTO content.zone_channel_rule VALUES (12345, 1, true, false, false, false, false, false)",
        FOREIGN_KEY,
    )
    .await;
    refused(
        pool,
        "INSERT INTO content.zone_requirement VALUES (12345, 0, 0, 0, 0)",
        FOREIGN_KEY,
    )
    .await;
    exec(
        pool,
        "INSERT INTO content.zone_channel_rule VALUES (7000, 11, true, false, false, false, false, false); \
         INSERT INTO content.zone_requirement VALUES (6000, 0, 100, 0, 100);",
    )
    .await;
    // a value status needs its stat row (the example of npc_stat_value_status.md section 6); 8199 is
    // an NPC no content migration seeds (8100, the example before, is an event NPC of 0240 now)
    refused(
        pool,
        "INSERT INTO content.npc_stat_value_status VALUES (8199, 'level', 'observed', 'test row', now())",
        FOREIGN_KEY,
    )
    .await;
    exec(
        pool,
        "INSERT INTO content.npc_stat (npc_id, level) VALUES (8199, 70); \
         INSERT INTO content.npc_stat_value_status VALUES (8199, 'level', 'observed', 'test row', now());",
    )
    .await;
    refused(
        pool,
        "DELETE FROM content.npc_stat WHERE npc_id = 8199",
        RESTRICT,
    )
    .await;
    refused(
        pool,
        "INSERT INTO content.npc_stat_value_status (npc_id, column_name, value_status, value_basis) VALUES (8199, 'experience', 'observed', 'x')",
        NOT_NULL,
    )
    .await;
    // the server-only templates are seeded, a second row with the same id is refused
    refused(
        pool,
        "INSERT INTO content.npc_server_template VALUES (4311, 'x', NULL, 'guessed', 'test')",
        UNIQUE,
    )
    .await;
}

#[tokio::test]
async fn the_foreign_keys_between_imported_tables_refuse_unknown_rows() {
    let db = TestDb::pooled().await;
    let pool = db.pool();
    refused(
        pool,
        "INSERT INTO content.map_poi VALUES (1, 'NoSuchMap', '/Game/X', 0, '', 0, 0, 0, 'None', 0, 'None', 1)",
        FOREIGN_KEY,
    )
    .await;
    refused(
        pool,
        "INSERT INTO content.map_gate_destination VALUES ('/Game/X', 'Gate', 0, 'Dorion')",
        FOREIGN_KEY,
    )
    .await;
    refused(
        pool,
        "INSERT INTO content.map_region_point VALUES ('/Game/X', 'Area', 'Position', 0, 0, 0, 0, 0, 0, NULL, 0, 0, 0, 0, 0, 0, NULL, NULL)",
        FOREIGN_KEY,
    )
    .await;
    // a spawn helper needs its template (npc_agree_spawn.md section 3)
    refused(
        pool,
        "INSERT INTO content.npc_agree_spawn VALUES ('11001', 11001, 0, 0, 0, 3600, 0, 1, 999999, 1000, 0)",
        FOREIGN_KEY,
    )
    .await;
}

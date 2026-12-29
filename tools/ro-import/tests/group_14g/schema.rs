//! The migrations of group 14g (`archive/content/0009_pak_datatables.sql`, `archive/game/0008_pak_datatables.sql`)
//! against the mappings and the table documents (section 3): columns, comments, keys, checks and
//! indexes, and the refusals of the constraints of the operator and game tables. Each test has its own
//! database.

use ro_db::PgPool;
use ro_db::test_support::TestDb;
use ro_import::mapping::{Column, Kind, Mapping, Param, ValueSource};

use super::common::{exec, texts};
use super::{GROUP, mapping};

/// Table comments of the operator and game tables (the imported ones follow from their mapping).
const OTHER_TABLE_COMMENTS: [(&str, &str); 9] = [
    // No longer imported (client 17.0.0 has no such DataTable); the comment is the migration's.
    (
        "content.collection_race",
        "Rise: DT_CollectionRaceInfo (RiseDataAssetList)",
    ),
    (
        "content.event_calendar_reward_server_setting",
        "server: new; operator rank range and chance of a calendar reward (K67), never written by the import",
    ),
    (
        "content.collection_race_scenario",
        "Rise: SDK CollectionRacePlusScenario",
    ),
    (
        "game.character_event_reward",
        "server: new; exactly-once grant record of an event reward, per room or per occurrence (K66, K229)",
    ),
    (
        "game.collection_race_run",
        "Rise: SDK CollectionRacePlusEventState",
    ),
    (
        "game.character_collection_race",
        "Rise: SDK CollectionRacePlusCurrentStatus",
    ),
    (
        "game.character_collection_race_kill_counter",
        "Rise: SDK CollectionRacePlusKillCounter",
    ),
    (
        "game.character_collection_race_gather_counter",
        "Rise: SDK CollectionRacePlusGatherCounter",
    ),
    (
        "game.character_collection_race_fish_counter",
        "Rise: SDK CollectionRacePlusFishCounter",
    ),
];

fn text_param(mapping: &Mapping, block: usize, name: &str) -> Option<String> {
    match mapping.sources[block].params.get(name) {
        Some(Param::Text(text)) => Some(text.clone()),
        _ => None,
    }
}

/// The DataTable names of an imported mapping (`DT_A, DT_B`).
fn tables(mapping: &Mapping) -> String {
    text_param(mapping, 0, "path")
        .unwrap()
        .split('|')
        .map(|p| p.rsplit('/').next().unwrap().to_owned())
        .collect::<Vec<_>>()
        .join(", ")
}

/// The array entries of all blocks, in order, without the blocks that lack `field`.
fn arrays(mapping: &Mapping, field: Option<&str>) -> Vec<String> {
    let mut found = Vec::new();
    for (n, block) in mapping.sources.iter().enumerate() {
        if field.is_some_and(|f| block.absent.iter().any(|a| a == f)) {
            continue;
        }
        for entry in text_param(mapping, n, "array")
            .unwrap_or_default()
            .split('|')
        {
            if !entry.is_empty() && !found.iter().any(|f| f == entry) {
                found.push(entry.to_owned());
            }
        }
    }
    found
}

fn table_comment(mapping: &Mapping) -> String {
    let table = mapping.target.to_string();
    if let Some((_, comment)) = OTHER_TABLE_COMMENTS.iter().find(|(t, _)| *t == table) {
        return (*comment).to_owned();
    }
    let row_struct = text_param(mapping, 0, "row_struct").unwrap();
    let mut comment = format!("Rise: {} ({row_struct})", tables(mapping));
    let arrays = arrays(mapping, None);
    if !arrays.is_empty() {
        let word = if arrays.len() == 1 { "array" } else { "arrays" };
        comment.push_str(&format!(", {word} {}", arrays.join(", ")));
    }
    comment
}

/// The comment N-24 asks for. Fields the extractor writes itself are named by what they are in the
/// DataTable (migration header).
fn column_comment(mapping: &Mapping, column: &Column) -> String {
    let base = match &column.value {
        ValueSource::Key { name, .. } => match name.as_str() {
            "_row" => format!("Rise: row name of {}", tables(mapping)),
            "_table" => format!("Rise: DataTable name ({})", tables(mapping)),
            "_row_enum" => format!("Rise: row name of {} as enum value", tables(mapping)),
            "_array" => format!("Rise: array name ({})", arrays(mapping, None).join(", ")),
            "_index" => format!("Rise: position in {}", arrays(mapping, None).join(", ")),
            "_value" => format!(
                "Rise: element of {}",
                arrays(mapping, Some("_value")).join(", ")
            ),
            other => format!("Rise: {}", other.trim_start_matches('^')),
        },
        ValueSource::NotImported { original } => original
            .as_ref()
            .map_or_else(|| "server: new".to_owned(), |o| format!("Rise: {o}")),
        other => panic!("{}: {other:?}", column.target),
    };
    let mut parts = vec![base];
    if let Some(unit) = column.unit {
        parts.push(format!("unit: {}", unit.comment_word()));
    }
    if let Some(name) = &column.enum_name {
        parts.push(format!("enum: {name}"));
    }
    parts.join("; ")
}

#[tokio::test]
async fn every_table_and_column_is_as_its_mapping_says_with_its_rise_name() {
    let db = TestDb::tx().await;
    let mut columns = 0;
    let mut imported = 0;
    for name in GROUP {
        let mapping = mapping(name);
        let table = mapping.target.to_string();
        if mapping.kind == Kind::Imported {
            imported += 1;
        }
        assert_eq!(
            texts(
                db.pool(),
                &format!("SELECT coalesce(obj_description('{table}'::regclass, 'pg_class'), '')")
            )
            .await,
            [table_comment(&mapping)],
            "{table}"
        );
        let stored = texts(
            db.pool(),
            &format!(
                "SELECT attname || ' ' || format_type(atttypid, atttypmod) || ' ' || CASE WHEN attnotnull THEN 'not null' ELSE 'null' END \
                 || ' | ' || coalesce(col_description(attrelid, attnum), '') FROM pg_attribute \
                 WHERE attrelid = '{table}'::regclass AND attnum > 0 AND NOT attisdropped ORDER BY attnum"
            ),
        )
        .await;
        let designed: Vec<String> = mapping
            .columns
            .iter()
            .map(|c| {
                let null = if c.nullable { "null" } else { "not null" };
                format!(
                    "{} {} {null} | {}",
                    c.target,
                    c.ty.sql_name(),
                    column_comment(&mapping, c)
                )
            })
            .collect();
        assert_eq!(stored, designed, "{table}");
        columns += designed.len();
    }
    // 23: content.collection_race is schema_only since client 17.0.0 dropped its DataTable.
    assert_eq!(imported, 23);
    // vacuum guard: the columns of the 32 mappings (morph_random_limit: 7, Phase 2 Task 38)
    assert_eq!(columns, 200);
}

async fn constraints(pool: &PgPool, table: &str) -> Vec<String> {
    texts(
        pool,
        &format!(
            "SELECT conname || ' ' || pg_get_constraintdef(oid) FROM pg_constraint \
             WHERE conrelid = '{table}'::regclass AND contype <> 'n' ORDER BY conname"
        ),
    )
    .await
}

async fn indexes(pool: &PgPool, table: &str) -> Vec<String> {
    texts(
        pool,
        &format!(
            "SELECT indexdef FROM pg_indexes i WHERE schemaname || '.' || tablename = '{table}' AND NOT EXISTS \
             (SELECT FROM pg_constraint c WHERE c.conrelid = '{table}'::regclass AND c.conname = i.indexname) \
             ORDER BY indexdef COLLATE \"C\""
        ),
    )
    .await
}

fn pkey(table: &str, columns: &str) -> String {
    format!("{table}_pkey PRIMARY KEY ({columns})")
}

fn fk(name: &str, columns: &str, target: &str) -> String {
    format!("{name} FOREIGN KEY ({columns}) REFERENCES {target} ON DELETE RESTRICT")
}

/// The constraints of the table documents (section 3), with the names PostgreSQL shows.
fn designed_constraints() -> Vec<(&'static str, Vec<String>)> {
    let child = |table: &str, columns: &str, column: &str, parent: &str| {
        vec![
            fk(&format!("{table}_{column}_fkey"), column, parent),
            pkey(table, columns),
        ]
    };
    let mut counters = Vec::new();
    for (table, key, check) in [
        (
            "character_collection_race_fish_counter",
            "character_id, event_serial, character_class, rule_id",
            "(((catch_count >= 0) AND (escape_count >= 0)))",
        ),
        (
            "character_collection_race_gather_counter",
            "character_id, event_serial, character_class, rule_id, gathering_object_id",
            "((gathered_count >= 0))",
        ),
        (
            "character_collection_race_kill_counter",
            "character_id, event_serial, character_class, rule_id, npc_id",
            "(((solo_count >= 0) AND (party2_count >= 0) AND (party3_count >= 0) AND (party4_count >= 0) AND \
             (party5_count >= 0) AND (party6_count >= 0) AND (party7_count >= 0) AND (party8_count >= 0)))",
        ),
    ] {
        counters.push((
            table,
            vec![
                fk(
                    &format!("{table}_character_id_fkey"),
                    "character_id, event_serial",
                    "game.character_collection_race(character_id, event_serial)",
                ),
                format!("{table}_count_check CHECK {check}"),
                pkey(table, key),
            ],
        ));
    }
    let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
    let mut designed: Vec<(&'static str, Vec<String>)> = vec![
        ("content.race_appearance_option", vec![pkey("race_appearance_option", "race, option_list, \"position\"")]),
        ("content.race_tattoo_option", vec![pkey("race_tattoo_option", "race, \"position\"")]),
        ("content.morph_slider_limit", vec![pkey("morph_slider_limit", "morph_table, morph_key")]),
        ("content.morph_random_limit", vec![pkey("morph_random_limit", "morph_table, morph_key")]),
        ("content.mount", vec![pkey("mount", "item_id")]),
        ("content.teleport_gate", vec![pkey("teleport_gate", "gate_name")]),
        ("content.skill_tree_page", vec![pkey("skill_tree_page", "skill_page_id")]),
        (
            "content.skill_tree_page_skill",
            child("skill_tree_page_skill", "skill_page_id, \"position\"", "skill_page_id", "content.skill_tree_page(skill_page_id)"),
        ),
        ("content.skill_actor", vec![pkey("skill_actor", "action_id")]),
        ("content.trigger_skill_pool", vec![pkey("trigger_skill_pool", "trigger_pool_id")]),
        (
            "content.trigger_skill_pool_skill",
            vec![
                pkey("trigger_skill_pool_skill", "trigger_pool_id, \"position\""),
                fk("trigger_skill_pool_skill_trigger_pool_id_fkey", "trigger_pool_id", "content.trigger_skill_pool(trigger_pool_id)"),
            ],
        ),
        ("content.magic_flying_effect", vec![pkey("magic_flying_effect", "flying_effect_id")]),
        (
            "content.awake_level",
            vec![
                "awake_level_awake_key_key UNIQUE (awake_key)".to_owned(),
                pkey("awake_level", "awake_level"),
            ],
        ),
        (
            "content.awake_level_required_item",
            vec![
                fk("awake_level_required_item_awake_level_fkey", "awake_level", "content.awake_level(awake_level)"),
                pkey("awake_level_required_item", "awake_level, \"position\""),
            ],
        ),
        (
            "content.awake_level_bonus",
            vec![
                fk("awake_level_bonus_awake_level_fkey", "awake_level", "content.awake_level(awake_level)"),
                pkey("awake_level_bonus", "awake_level, bonus_list, \"position\""),
            ],
        ),
        (
            "content.dungeon",
            vec![
                "dungeon_dungeon_key_key UNIQUE (dungeon_key)".to_owned(),
                pkey("dungeon", "zone_id"),
            ],
        ),
        (
            "content.dungeon_difficulty",
            vec![
                pkey("dungeon_difficulty", "zone_id, difficulty"),
                fk("dungeon_difficulty_zone_id_fkey", "zone_id", "content.dungeon(zone_id)"),
            ],
        ),
        (
            "content.dungeon_feature",
            vec![
                pkey("dungeon_feature", "zone_id, feature_list, \"position\""),
                fk("dungeon_feature_zone_id_fkey", "zone_id", "content.dungeon(zone_id)"),
            ],
        ),
        (
            "content.dungeon_displayed_drop",
            vec![
                pkey("dungeon_displayed_drop", "zone_id, grade_list, \"position\""),
                fk("dungeon_displayed_drop_zone_id_fkey", "zone_id", "content.dungeon(zone_id)"),
            ],
        ),
        (
            "content.dungeon_quest",
            vec![
                pkey("dungeon_quest", "zone_id, \"position\""),
                fk("dungeon_quest_quest_id_fkey", "quest_id", "content.quest_map(quest_id)"),
                fk("dungeon_quest_zone_id_fkey", "zone_id", "content.dungeon(zone_id)"),
            ],
        ),
        ("content.event_calendar", vec![pkey("event_calendar", "event_key")]),
        (
            "content.event_calendar_reward",
            vec![
                fk("event_calendar_reward_event_key_fkey", "event_key", "content.event_calendar(event_key)"),
                pkey("event_calendar_reward", "event_key, reward_list, \"position\""),
            ],
        ),
        (
            "content.event_calendar_reward_server_setting",
            vec![
                "event_calendar_reward_server_setting_chance_basis_points_check CHECK (((chance_basis_points >= 1) AND (chance_basis_points <= 10000)))".to_owned(),
                "event_calendar_reward_server_setting_kind_check CHECK (((minimum_rank IS NOT NULL) OR (chance_basis_points IS NOT NULL)))".to_owned(),
                pkey("event_calendar_reward_server_setting", "event_key, reward_list, \"position\""),
                "event_calendar_reward_server_setting_rank_check CHECK ((((minimum_rank IS NULL) = (maximum_rank IS NULL)) AND ((minimum_rank IS NULL) OR ((minimum_rank >= 1) AND (maximum_rank >= minimum_rank)))))".to_owned(),
            ],
        ),
        ("content.event_default_skill", vec![pkey("event_default_skill", "level_name, \"position\"")]),
        ("content.collection_race", vec![pkey("collection_race", "collection_race_key")]),
        (
            "content.collection_race_scenario",
            vec![
                "collection_race_scenario_level_check CHECK ((minimum_level <= maximum_level))".to_owned(),
                pkey("collection_race_scenario", "scenario_id"),
            ],
        ),
        (
            "game.character_event_reward",
            vec![
                fk("character_event_reward_character_id_fkey", "character_id", "game.\"character\"(character_id)"),
                fk("character_event_reward_event_run_id_fkey", "event_run_id", "game.event_run(event_run_id)"),
                fk("character_event_reward_event_room_run_id_fkey", "event_room_run_id", "game.event_room_run(event_room_run_id)"),
                "character_event_reward_run_check CHECK (((event_run_id IS NULL) <> (event_room_run_id IS NULL)))".to_owned(),
                "character_event_reward_placement_check CHECK (((placement IS NULL) OR (placement >= 1)))".to_owned(),
            ],
        ),
        (
            "game.collection_race_run",
            vec![
                "collection_race_run_completed_total_check CHECK ((completed_total >= 0))".to_owned(),
                "collection_race_run_event_run_id_key UNIQUE (event_run_id)".to_owned(),
                fk("collection_race_run_event_run_id_fkey", "event_run_id", "game.event_run(event_run_id)"),
                pkey("collection_race_run", "event_serial"),
                fk("collection_race_run_scenario_id_fkey", "scenario_id", "content.collection_race_scenario(scenario_id)"),
            ],
        ),
        (
            "game.character_collection_race",
            vec![
                "character_collection_race_accepted_check CHECK ((is_accepted = (accepted_at IS NOT NULL)))".to_owned(),
                fk("character_collection_race_character_id_fkey", "character_id", "game.\"character\"(character_id)"),
                "character_collection_race_completed_count_check CHECK ((completed_count >= 0))".to_owned(),
                fk("character_collection_race_event_serial_fkey", "event_serial", "game.collection_race_run(event_serial)"),
                pkey("character_collection_race", "character_id, event_serial"),
            ],
        ),
    ];
    for (table, constraints) in counters {
        designed.push((leak(format!("game.{table}")), constraints));
    }
    designed
}

#[tokio::test]
async fn keys_checks_and_indexes_are_as_the_table_documents_say() {
    let db = TestDb::tx().await;
    let pool = db.pool();
    let designed = designed_constraints();
    // vacuum guard: every table of the group
    assert_eq!(designed.len(), GROUP.len());
    for (table, mut expected) in designed {
        expected.sort();
        let mut stored = constraints(pool, table).await;
        stored.sort();
        assert_eq!(stored, expected, "{table}");
        let wanted: Vec<&str> = match table {
            "game.character_event_reward" => vec![
                "CREATE INDEX character_event_reward_character_id_fk_idx ON game.character_event_reward USING btree (character_id)",
                "CREATE INDEX character_event_reward_event_room_run_id_idx ON game.character_event_reward USING btree (event_room_run_id)",
                "CREATE INDEX character_event_reward_event_run_id_idx ON game.character_event_reward USING btree (event_run_id)",
                "CREATE UNIQUE INDEX character_event_reward_character_id_event_room_run_id_key ON game.character_event_reward USING btree (character_id, event_room_run_id) WHERE (event_room_run_id IS NOT NULL)",
                "CREATE UNIQUE INDEX character_event_reward_character_id_event_run_id_key ON game.character_event_reward USING btree (character_id, event_run_id) WHERE (event_run_id IS NOT NULL)",
            ],
            // covering indexes of foreign keys (content 0015, game 0011, K109)
            "content.dungeon_quest" => vec![
                "CREATE INDEX dungeon_quest_quest_id_fk_idx ON content.dungeon_quest USING btree (quest_id)",
            ],
            "game.character_collection_race" => vec![
                "CREATE INDEX character_collection_race_event_serial_fk_idx ON game.character_collection_race USING btree (event_serial)",
            ],
            "game.collection_race_run" => vec![
                "CREATE INDEX collection_race_run_scenario_id_fk_idx ON game.collection_race_run USING btree (scenario_id)",
            ],
            _ => Vec::new(),
        };
        assert_eq!(indexes(pool, table).await, wanted, "{table}");
    }
}

/// A placeholder in the form of an argon2id PHC string; not the hash of any password.
const HASH: &str = "$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHQ$aGFzaGhhc2hoYXNo";

/// `sql` must fail on `constraint` in a transaction (rolled back) that first writes account `ali` and
/// character 1 with the key checks off (their 14a content rows are not imported here) and then checks keys
/// again, so a key of a character table other than the character key is tested. The character is a
/// level-1 warrior of nation 1 (class_start.md section 6, as in the 14h game tests).
async fn refused_with_character(pool: &PgPool, sql: &str, constraint: &str) {
    let mut tx = pool.begin().await.unwrap();
    let setup = format!(
        "SET LOCAL session_replication_role = replica; \
         INSERT INTO game.account (login_name, password_hash, nation) VALUES ('ali', '{HASH}', 1); \
         INSERT INTO game.character (character_id, account_id, slot, name, nation, race, class, health, mana, \
         strength, stamina, dexterity, intelligence, charisma, stat_points, skill_point0, zone_id, position_x, \
         position_y, position_z, rotation_yaw, skin_color_index, eye_index, hair_index, hair_color, eye_color, \
         lip_edge_color, lip_center_color, eye_shadow_color, eyelash_color, head_tattoo_image_index, tattoo_color, \
         mask_scalar, fade_distance, morph_array) OVERRIDING SYSTEM VALUE VALUES (1, (SELECT account_id FROM \
         game.account WHERE login_name = 'ali'), 0, 'Hero_1', 1, 8, 106, 41, 21, 70, 70, 60, 50, 40, 10, 0, 7000, \
         -103610, -2891, -57, 0, 0, 0, 0, -1, 0, 0, 0, 0, 0, 255, 0, 16, 1, decode(repeat('00', 123), 'hex')); \
         SET LOCAL session_replication_role = origin;"
    );
    sqlx::raw_sql(sqlx::AssertSqlSafe(setup))
        .execute(&mut *tx)
        .await
        .unwrap();
    let error = sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_owned()))
        .execute(&mut *tx)
        .await
        .expect_err(sql);
    assert!(error.to_string().contains(constraint), "{sql}: {error}");
    tx.rollback().await.unwrap();
}

async fn refused(pool: &PgPool, sql: &str, constraint: &str) {
    let error = sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_owned()))
        .execute(pool)
        .await
        .expect_err(sql);
    assert!(error.to_string().contains(constraint), "{sql}: {error}");
}

/// One event (-1, a collection race of the 14h `content.event_definition`), its event runs 1 and 2
/// (`game.event_run`, 14h), one scenario (901: content 0910 seeds scenario 1 with its rules) and one race run
/// (serial 5, event run 1).
async fn race_rows(pool: &PgPool) {
    exec(
        pool,
        "INSERT INTO content.event_definition (event_id, code, name, module, run_mode, priority, rule_override, \
         configuration, configuration_version, row_status, row_basis) VALUES \
         (-1, 'collection_race_test', 'Collection Race', 'collection_race', 'attach', 0, '{}', '{}', 1, 'guessed', 'test'); \
         INSERT INTO game.event_run (event_run_id, event_id, trigger, state, updated_at) OVERRIDING SYSTEM VALUE \
         VALUES (1, -1, 'admin', 0, now()), (2, -1, 'admin', 0, now()); \
         INSERT INTO content.collection_race_scenario VALUES (901, 'Dorion', 3600, 10, 1, true, 1, 1, 85, 0, 10, 0, 0, 0, 0, 1, now(), now()); \
         INSERT INTO game.collection_race_run VALUES (5, 1, 901, 'Dorion', 0, 10, 1, 1);",
    )
    .await;
}

#[tokio::test]
async fn the_operator_and_game_tables_refuse_rows_that_break_their_rules() {
    let db = TestDb::pooled().await;
    let pool = db.pool();
    let setting = |position: i64, rest: &str| {
        format!(
            "INSERT INTO content.event_calendar_reward_server_setting VALUES              ('CrystalFortressWar', 'RewardWinner.GiftInfo', {position}, {rest})"
        )
    };
    exec(pool, &setting(0, "1, 3, NULL")).await;
    exec(pool, &setting(1, "NULL, NULL, 5000")).await;
    refused(
        pool,
        &setting(2, "NULL, NULL, NULL"),
        "event_calendar_reward_server_setting_kind_check",
    )
    .await;
    refused(
        pool,
        &setting(2, "1, NULL, NULL"),
        "event_calendar_reward_server_setting_rank_check",
    )
    .await;
    refused(
        pool,
        &setting(2, "3, 2, NULL"),
        "event_calendar_reward_server_setting_rank_check",
    )
    .await;
    refused(
        pool,
        &setting(2, "0, 2, NULL"),
        "event_calendar_reward_server_setting_rank_check",
    )
    .await;
    refused(
        pool,
        &setting(2, "NULL, NULL, 0"),
        "event_calendar_reward_server_setting_chance_basis_points_check",
    )
    .await;
    refused(
        pool,
        &setting(2, "NULL, NULL, 10001"),
        "event_calendar_reward_server_setting_chance_basis_points_check",
    )
    .await;
    refused(
        pool,
        "INSERT INTO content.collection_race_scenario VALUES (2, 'x', 1, 1, 1, false, 1, 86, 85, 0, 0, 0, 0, 0, 0, 1, now(), now())",
        "collection_race_scenario_level_check",
    )
    .await;
    race_rows(pool).await;
    refused(
        pool,
        "INSERT INTO game.collection_race_run VALUES (6, 2, 9, 'x', 0, 1, 1, 1)",
        "collection_race_run_scenario_id_fkey",
    )
    .await;
    refused(
        pool,
        "INSERT INTO game.collection_race_run VALUES (6, 1, 901, 'x', 0, 1, 1, 1)",
        "collection_race_run_event_run_id_key",
    )
    .await;
    refused(
        pool,
        "INSERT INTO game.collection_race_run VALUES (6, 2, 901, 'x', -1, 1, 1, 1)",
        "collection_race_run_completed_total_check",
    )
    .await;
    refused(
        pool,
        "DELETE FROM content.collection_race_scenario WHERE scenario_id = 901",
        "collection_race_run_scenario_id_fkey",
    )
    .await;
    refused(
        pool,
        "INSERT INTO game.collection_race_run VALUES (6, 99, 901, 'x', 0, 1, 1, 1)",
        "collection_race_run_event_run_id_fkey",
    )
    .await;
    refused(
        pool,
        "DELETE FROM game.event_run WHERE event_run_id = 1",
        "collection_race_run_event_run_id_fkey",
    )
    .await;
    // the event run key of a reward, with a real character; event run 2 has no race, so only the reward
    // key can refuse its delete
    refused_with_character(
        pool,
        "INSERT INTO game.character_event_reward VALUES (1, 99, NULL, 1, NULL, now())",
        "character_event_reward_event_run_id_fkey",
    )
    .await;
    refused_with_character(
        pool,
        "INSERT INTO game.character_event_reward VALUES (1, 2, NULL, 1, NULL, now()); \
         DELETE FROM game.event_run WHERE event_run_id = 2",
        "character_event_reward_event_run_id_fkey",
    )
    .await;
    // a second grant for the same run, a grant for no run, and one for a room that does not exist
    refused_with_character(
        pool,
        "INSERT INTO game.character_event_reward VALUES (1, 2, NULL, 1, NULL, now()); \
         INSERT INTO game.character_event_reward VALUES (1, 2, NULL, 2, NULL, now())",
        "character_event_reward_character_id_event_run_id_key",
    )
    .await;
    refused_with_character(
        pool,
        "INSERT INTO game.character_event_reward VALUES (1, NULL, NULL, 1, NULL, now())",
        "character_event_reward_run_check",
    )
    .await;
    refused_with_character(
        pool,
        "INSERT INTO game.character_event_reward VALUES (1, 2, NULL, 1, NULL, now(), 1)",
        "character_event_reward_run_check",
    )
    .await;
    refused_with_character(
        pool,
        "INSERT INTO game.character_event_reward VALUES (1, NULL, NULL, 1, NULL, now(), 99)",
        "character_event_reward_event_room_run_id_fkey",
    )
    .await;
    // the same for a room
    refused_with_character(
        pool,
        "INSERT INTO game.event_room_run (event_room_run_id, event_id, zone_id, room_id, opened_by, state) \
         OVERRIDING SYSTEM VALUE VALUES (1, -1, 7000, 1, 'player', 0); \
         INSERT INTO game.character_event_reward VALUES (1, NULL, NULL, 1, NULL, now(), 1); \
         INSERT INTO game.character_event_reward VALUES (1, NULL, NULL, 1, NULL, now(), 1)",
        "character_event_reward_character_id_event_room_run_id_key",
    )
    .await;
    // the character tables need a game.character row; without one the key refuses first
    refused(
        pool,
        "INSERT INTO game.character_collection_race VALUES (999999, 5, false, NULL, 0)",
        "character_collection_race_character_id_fkey",
    )
    .await;
    refused(
        pool,
        "INSERT INTO game.character_event_reward VALUES (999999, 1, NULL, 1, NULL, now())",
        "character_event_reward_character_id_fkey",
    )
    .await;
    refused(
        pool,
        "INSERT INTO game.character_collection_race_kill_counter VALUES (999999, 5, 0, 1, 7101, 0, 0, 0, 0, 0, 0, 0, 0)",
        "character_collection_race_kill_counter_character_id_fkey",
    )
    .await;
    // the checks, with the key checks out of the way (deferred to the end of a transaction that rolls back)
    for (sql, constraint) in [
        (
            "INSERT INTO game.character_event_reward VALUES (1, 1, NULL, 0, NULL, now())",
            "character_event_reward_placement_check",
        ),
        (
            "INSERT INTO game.character_collection_race VALUES (1, 5, true, NULL, 0)",
            "character_collection_race_accepted_check",
        ),
        (
            "INSERT INTO game.character_collection_race VALUES (1, 5, false, now(), 0)",
            "character_collection_race_accepted_check",
        ),
        (
            "INSERT INTO game.character_collection_race VALUES (1, 5, false, NULL, -1)",
            "character_collection_race_completed_count_check",
        ),
        (
            "INSERT INTO game.character_collection_race_kill_counter VALUES (1, 5, 0, 1, 7101, 0, 0, 0, 0, 0, 0, 0, -1)",
            "character_collection_race_kill_counter_count_check",
        ),
        (
            "INSERT INTO game.character_collection_race_gather_counter VALUES (1, 5, 0, 1, 3, -1)",
            "character_collection_race_gather_counter_count_check",
        ),
        (
            "INSERT INTO game.character_collection_race_fish_counter VALUES (1, 5, 0, 1, 0, -1)",
            "character_collection_race_fish_counter_count_check",
        ),
    ] {
        refused_without_keys(pool, sql, constraint).await;
    }
}

/// `sql` must fail on `constraint` in a transaction (rolled back) that does not check foreign keys
/// (`session_replication_role = replica` skips the key triggers; checks still apply), so a check of a
/// character table is tested without a character row.
async fn refused_without_keys(pool: &PgPool, sql: &str, constraint: &str) {
    let mut tx = pool.begin().await.unwrap();
    sqlx::raw_sql("SET LOCAL session_replication_role = replica")
        .execute(&mut *tx)
        .await
        .unwrap();
    let error = sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_owned()))
        .execute(&mut *tx)
        .await
        .expect_err(sql);
    assert!(error.to_string().contains(constraint), "{sql}: {error}");
    tx.rollback().await.unwrap();
}

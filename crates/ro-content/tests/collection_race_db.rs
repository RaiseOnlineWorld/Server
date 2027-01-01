//! The Collection Race Plus scenarios against a migrated test database (K391 (1), migration content 0910): the seeded
//! first scenario and a rule row written by hand are loaded by `load_content`. Without an import the seeded rules that
//! name imported rows are absent: the header stands alone. `RO_TEST_DB_URL` is mandatory (db category, never skipped).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use std::fs;
use std::path::PathBuf;

use ro_content::collection_race::Gate;
use ro_content::event::config::EventConfig;
use ro_content::load_content;
use ro_db::PgPool;
use ro_db::test_support::TestDb;
use ro_import::extract::ExtractorRegistry;
use ro_import::mapping::{Column, Mapping, ValueSource, parse_mapping};
use ro_util::EventId;
use sqlx::AssertSqlSafe;

const BUILD: &str = "2026-12-23";

/// The seven tables of K391 (1) and their mappings.
const TABLES: [&str; 7] = [
    "content.collection_race_scenario_profession",
    "content.collection_race_scenario_kill_target",
    "content.collection_race_scenario_consume_target",
    "content.collection_race_scenario_gather_target",
    "content.collection_race_scenario_fish_rule",
    "content.collection_race_scenario_reward",
    "game.character_collection_race_consume_counter",
];

fn mapping(table: &str) -> Mapping {
    let name = table.split_once('.').unwrap().1;
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(format!("docs/data/mapping/{name}.toml"));
    let text = fs::read_to_string(path).unwrap();
    parse_mapping(name, &text, &ExtractorRegistry::builtin())
        .unwrap_or_else(|e| panic!("{name}: {e:?}"))
}

/// The comment of a column as the naming standard writes it (N-24): its Rise name or `server: new`, its unit, its
/// enum.
fn comment(column: &Column) -> String {
    let original = match &column.value {
        ValueSource::NotImported { original } => original.clone(),
        other => panic!("{}: {other:?}", column.target),
    };
    let mut parts =
        vec![original.map_or_else(|| "server: new".to_owned(), |o| format!("Rise: {o}"))];
    if let Some(unit) = column.unit {
        parts.push(format!("unit: {}", unit.comment_word()));
    }
    if let Some(name) = &column.enum_name {
        parts.push(format!("enum: {name}"));
    }
    parts.join("; ")
}

async fn texts(pool: &PgPool, sql: &str) -> Vec<String> {
    sqlx::query_scalar(AssertSqlSafe(sql.to_owned()))
        .fetch_all(pool)
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"))
}

#[tokio::test]
async fn every_table_and_column_is_as_its_mapping_says() {
    let db = TestDb::tx().await;
    let mut columns = 0;
    for table in TABLES {
        let mapping = mapping(table);
        assert_eq!(mapping.target.to_string(), table);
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
                format!("{} {} {null} | {}", c.target, c.ty.sql_name(), comment(c))
            })
            .collect();
        assert_eq!(stored, designed, "{table}");
        columns += designed.len();
    }
    // vacuum guard: 4 + 13 + 12 + 5 + 4 + 10 + 6 columns
    assert_eq!(columns, 54);
}

async fn exec(pool: &PgPool, sql: &str) {
    sqlx::raw_sql(AssertSqlSafe(sql.to_owned()))
        .execute(pool)
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"));
}

#[tokio::test]
async fn the_seeded_first_scenario_and_its_event_are_loaded() {
    let db = TestDb::pooled().await;
    exec(
        db.pool(),
        &format!(
            "INSERT INTO content.build_info VALUES (1, '{BUILD}'); {}",
            ro_content::test_support::NO_IMPORTED_NAMES
        ),
    )
    .await;
    // A rule that names no imported row.
    exec(
        db.pool(),
        "DELETE FROM content.collection_race_scenario_fish_rule; \
         INSERT INTO content.collection_race_scenario_fish_rule VALUES (1, 3, 10, 2);",
    )
    .await;
    let c = load_content(db.pool()).await.unwrap();
    assert_eq!(c.collection_races.len(), 1);
    let scenario = c.collection_races.get(1).unwrap();
    assert_eq!(scenario.header.title, "Dorion Hunt");
    assert_eq!(scenario.header.duration_seconds, 604_800);
    assert_eq!(
        (
            scenario.header.maximum_completions,
            scenario.header.per_user_limit
        ),
        (500, 500),
        "F 31119 (content 1016): repeatable per character up to the total"
    );
    assert_eq!(
        scenario.header.level,
        Gate {
            minimum: 60,
            maximum: 85
        }
    );
    assert_eq!(
        scenario
            .fish
            .iter()
            .map(|r| (r.rule, r.catches, r.escapes))
            .collect::<Vec<_>>(),
        [(3, 10, 2)]
    );
    // Without an import no monster, gathering object or item exists: the seed wrote no such rule.
    assert!(scenario.kills.is_empty() && scenario.gathers.is_empty());
    assert!(scenario.rewards.is_empty());
    let event = c.events.definition(EventId(-104)).unwrap();
    assert!(
        matches!(event.config, EventConfig::CollectionRace(config) if config.scenario_id == 1),
        "{:?}",
        event.config
    );
}

#[tokio::test]
async fn the_constraints_refuse_what_the_document_excludes() {
    let db = TestDb::pooled().await;
    for sql in [
        // a fish rule that asks for nothing
        "INSERT INTO content.collection_race_scenario_fish_rule VALUES (1, 9, 0, 0)",
        // a pool line without its pool, and a chance above certain
        "INSERT INTO content.collection_race_scenario_reward VALUES (1, 9, 1, 1, 100, 1, 1, 0, 0, NULL)",
        "INSERT INTO content.collection_race_scenario_reward VALUES (1, 9, 2, 0, 10001, 1, 1, 0, 0, NULL)",
        // a rule of a scenario that does not exist
        "INSERT INTO content.collection_race_scenario_fish_rule VALUES (99, 1, 1, 0)",
    ] {
        let refused = sqlx::raw_sql(AssertSqlSafe(sql.to_owned()))
            .execute(db.pool())
            .await;
        assert!(refused.is_err(), "{sql}");
    }
}

/// Inserts a row of `table` with `key` = `value` and every other NOT NULL column at its zero value: the rows the rule
/// tables refer to, without an import.
fn zero_row(table: &str, key: &str, value: i32) -> String {
    format!(
        "DO $$ DECLARE c text; v text; BEGIN \
         SELECT string_agg(quote_ident(column_name), ', ' ORDER BY ordinal_position), \
                string_agg(CASE WHEN column_name = '{key}' THEN '{value}' \
                WHEN data_type = 'text' THEN '''''' WHEN data_type = 'boolean' THEN 'false' \
                WHEN data_type = 'ARRAY' THEN '''{{}}''' WHEN data_type = 'jsonb' THEN '''{{}}''' \
                ELSE '0' END, ', ' ORDER BY ordinal_position) INTO c, v \
         FROM information_schema.columns WHERE table_schema = 'content' \
         AND table_name = '{table}' AND is_nullable = 'NO' AND column_default IS NULL; \
         EXECUTE format('INSERT INTO content.{table} (%s) VALUES (%s) ON CONFLICT DO NOTHING', c, v); END $$"
    )
}

/// The five rule tables the seed fills only after an import, written by hand and read by the loader: every column
/// decoded into its place.
#[tokio::test]
async fn every_rule_table_is_loaded_into_its_scenario() {
    use ro_content::collection_race::RewardKind;
    use ro_util::{ItemId, NpcId};
    let db = TestDb::pooled().await;
    for sql in [
        zero_row("npc_template", "npc_id", 50_001),
        zero_row("item", "item_id", 389_020_000),
        zero_row("item", "item_id", 385_054_000),
        "INSERT INTO content.gathering_object VALUES (4, 'herb_row', 'Herb', 0, 1) ON CONFLICT DO NOTHING"
            .to_owned(),
        "INSERT INTO content.profession VALUES ('/Game/Test/Fishing', 4, 0) ON CONFLICT DO NOTHING"
            .to_owned(),
        "DELETE FROM content.collection_race_scenario_kill_target; \
         DELETE FROM content.collection_race_scenario_gather_target; \
         DELETE FROM content.collection_race_scenario_reward; \
         INSERT INTO content.collection_race_scenario_profession VALUES (1, 4, 10, 20); \
         INSERT INTO content.collection_race_scenario_kill_target \
             VALUES (1, 1, 1, 50001, true, 10, 15, 20, 25, 30, 35, 40, 45); \
         INSERT INTO content.collection_race_scenario_consume_target \
             VALUES (1, 4, 1, 389020000, 5, 6, 7, 8, 9, 10, 11, 12); \
         INSERT INTO content.collection_race_scenario_gather_target VALUES (1, 2, 1, 4, 20); \
         INSERT INTO content.collection_race_scenario_reward VALUES \
             (1, 1, 1, 0, 10000, 385054000, 1, 24, 2, NULL), \
             (1, 1, 2, 1, 7000, 389020000, 3, 0, 0, 1);"
            .to_owned(),
    ] {
        exec(db.pool(), &sql).await;
    }
    let table = ro_content::load_collection_races(db.pool()).await.unwrap();
    let scenario = table.get(1).unwrap();
    let [need] = scenario.professions.as_slice() else {
        panic!("{:?}", scenario.professions)
    };
    assert_eq!(
        (need.crafting_type, need.level),
        (
            4,
            Gate {
                minimum: 10,
                maximum: 20
            }
        )
    );
    let [kill] = scenario.kills.as_slice() else {
        panic!("{:?}", scenario.kills)
    };
    assert_eq!(
        (kill.rule, kill.number, kill.npc, kill.is_bowl_only),
        (1, 1, NpcId(50_001), true)
    );
    assert_eq!(kill.needed, [10, 15, 20, 25, 30, 35, 40, 45]);
    let [consume] = scenario.consumes.as_slice() else {
        panic!("{:?}", scenario.consumes)
    };
    assert_eq!((consume.rule, consume.item), (4, ItemId(389_020_000)));
    assert_eq!(consume.needed, [5, 6, 7, 8, 9, 10, 11, 12]);
    let [gather] = scenario.gathers.as_slice() else {
        panic!("{:?}", scenario.gathers)
    };
    assert_eq!((gather.rule, gather.object, gather.needed), (2, 4, 20));
    let rewards: Vec<_> = scenario
        .rewards
        .iter()
        .map(|r| {
            (
                r.line,
                r.kind,
                r.rate_basis_points,
                r.item,
                r.count,
                r.duration_hours,
                r.flag,
            )
        })
        .collect();
    assert_eq!(
        rewards,
        [
            (1, RewardKind::Item, 10_000, ItemId(385_054_000), 1, 24, 2),
            (2, RewardKind::Pool(1), 7_000, ItemId(389_020_000), 3, 0, 0),
        ]
    );
}

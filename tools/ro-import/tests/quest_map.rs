//! The registry step of `content.quest_map` (`docs/data/tables/quest_map.md` section 4) in whole import
//! runs on small snapshots: numbering, re-import, removal and return, declared moves, and the stops of
//! rules 5 and 9. The quest tables are the real migration's; every test has its own database
//! (`RO_TEST_DB_URL` is mandatory).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]

mod common;

use std::fs;
use std::path::PathBuf;

use common::{Fixture, add_owners_without_their_content, count, exec, texts};
use ro_db::PgPool;
use ro_db::test_support::TestDb;
use ro_import::{ImportError, ImportOptions, run_import};

const FILE: &str = "data/quests/pak_quest_assets.jsonl";
const MANAGER: &str = "dump_ram_QUEST_MANAGER.jsonl";
const BUILD_2: &str = "2026-12-05";

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A Quest record of package `/Game/Q/<folder>/<name>`.
fn quest(folder: &str, name: &str, hash: i32) -> String {
    format!(
        r#"{{"path":"RiseOnline/Content/Q/{folder}/{name}.uasset","exports":[{{"Type":"Quest","Name":"{name}","Flags":"F","Class":"C","Package":"/Game/Q/{folder}/{name}","Properties":{{"AssetPath":"/Game/Q/{folder}/{name}.{name}","Name":{{"Namespace":"","Key":"K","SourceString":"{name}","LocalizedString":"{name}"}},"QuestHash":{hash},"QuestNation":1}}}}]}}"#
    )
}

/// Quest `T/<name>` whose previous quest (`LockQuest`) is `T/<lock>`.
fn locked_quest(name: &str, hash: i32, lock: &str) -> String {
    quest("T", name, hash).replace(
        "\"QuestNation\":1",
        &format!(
            r#""QuestNation":1,"LockQuest":{{"ObjectName":"Quest'{lock}'","ObjectPath":"/Game/Q/T/{lock}.0"}}"#
        ),
    )
}

fn lines(records: &[String]) -> String {
    records.iter().map(|r| format!("{r}\n")).collect()
}

/// The snapshot of `build`: quest assets and the registrations (only `AssetPath` is read by the step).
fn snapshot(fixture: &mut Fixture, build: &str, quests: &[String], registered: &[&str]) {
    fixture.file_of(build, FILE, lines(quests));
    let rows: Vec<String> = registered
        .iter()
        .map(|p| format!(r#"{{"AssetPath":"{p}"}}"#))
        .collect();
    fixture.file_of(build, MANAGER, lines(&rows));
}

/// The real mappings `quest_map` and `quest` (the import needs one imported table with `id_map`).
fn fixture() -> Fixture {
    let mut fixture = Fixture::new();
    for table in ["quest_map", "quest_map_former_path", "quest"] {
        let text = fs::read_to_string(repository().join(format!("docs/data/mapping/{table}.toml")))
            .unwrap();
        fixture.mapping(table, &text);
    }
    fixture
}

fn declare(fixture: &Fixture, build: &str, text: &str) {
    let dir = fixture
        .mapping_dir()
        .parent()
        .unwrap()
        .join("data/quest-map");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(format!("{build}.toml")), text).unwrap();
}

async fn map(pool: &PgPool) -> Vec<String> {
    texts(
        pool,
        "SELECT quest_id || ' ' || quest_path || ' ' || coalesce(name, '-') || ' ' || coalesce(quest_hash::text, '-') || ' ' \
         || first_build || ' ' || last_seen_build || ' ' || coalesce(removed_in_build, '-') FROM content.quest_map ORDER BY quest_id",
    )
    .await
}

async fn import(pool: &PgPool, options: &ImportOptions) -> Vec<String> {
    let report = run_import(pool, options).await.unwrap();
    assert_eq!(report.registries.len(), 1);
    assert_eq!(report.registries[0].table, "content.quest_map");
    report.registries[0].lines.clone()
}

/// Build 1: A and B with assets, R only registered.
async fn first_import(db: &TestDb, fixture: &mut Fixture) {
    snapshot(
        fixture,
        common::BUILD,
        &[quest("T", "B", 2), quest("T", "A", 1)],
        &["/Game/Q/T/A.A", "/Game/Q/R/R.R"],
    );
    import(db.pool(), &fixture.options()).await;
}

#[tokio::test]
async fn the_first_import_numbers_every_path_in_byte_order_and_a_second_changes_nothing() {
    let db = TestDb::pooled().await;
    let mut fixture = fixture();
    snapshot(
        &mut fixture,
        common::BUILD,
        &[quest("T", "B", 2), quest("T", "A", 1)],
        &["/Game/Q/T/A.A", "/Game/Q/R/R.R"],
    );
    let report = import(db.pool(), &fixture.options()).await;
    let expected = [
        "1 /Game/Q/R/R.R - - 2026-12-04 2026-12-04 -",
        "2 /Game/Q/T/A.A A 1 2026-12-04 2026-12-04 -",
        "3 /Game/Q/T/B.B B 2 2026-12-04 2026-12-04 -",
    ];
    assert_eq!(map(db.pool()).await, expected);
    assert!(
        report.contains(
            &"3 paths in the build: 3 new, 0 removed, 0 moved, 3 quest ids in all".to_owned()
        ),
        "{report:?}"
    );
    // the quest rows store the registry ids
    assert_eq!(
        texts(
            db.pool(),
            "SELECT quest_id || ' ' || name FROM content.quest ORDER BY quest_id"
        )
        .await,
        ["2 A", "3 B"]
    );

    let xmin = texts(
        db.pool(),
        "SELECT xmin::text FROM content.quest_map ORDER BY quest_id",
    )
    .await;
    import(db.pool(), &fixture.options()).await;
    assert_eq!(map(db.pool()).await, expected);
    // not even rewritten with equal values
    assert_eq!(
        texts(
            db.pool(),
            "SELECT xmin::text FROM content.quest_map ORDER BY quest_id"
        )
        .await,
        xmin
    );
}

#[tokio::test]
async fn a_missing_path_is_marked_removed_and_returns_with_its_id() {
    let db = TestDb::pooled().await;
    let mut fixture = fixture();
    first_import(&db, &mut fixture).await;
    snapshot(
        &mut fixture,
        BUILD_2,
        &[quest("T", "A", 1), quest("T", "C", 3)],
        &[],
    );
    let report = import(db.pool(), &fixture.options_of(BUILD_2)).await;
    assert_eq!(
        map(db.pool()).await,
        [
            "1 /Game/Q/R/R.R - - 2026-12-04 2026-12-04 2026-12-05",
            "2 /Game/Q/T/A.A A 1 2026-12-04 2026-12-05 -",
            "3 /Game/Q/T/B.B B 2 2026-12-04 2026-12-04 2026-12-05",
            "4 /Game/Q/T/C.C C 3 2026-12-05 2026-12-05 -",
        ]
    );
    assert!(
        report
            .iter()
            .any(|l| l.starts_with("removed: /Game/Q/T/B.B (quest_id 3"))
    );
    // the quest of B left content.quest, its id stays in the registry
    assert_eq!(count(db.pool(), "content.quest").await, 2);

    snapshot(&mut fixture, "2026-12-06", &[quest("T", "B", 2)], &[]);
    import(db.pool(), &fixture.options_of("2026-12-06")).await;
    let rows = map(db.pool()).await;
    assert_eq!(rows[2], "3 /Game/Q/T/B.B B 2 2026-12-04 2026-12-06 -");
    assert_eq!(rows.len(), 4);
}

#[tokio::test]
async fn a_declared_move_keeps_the_id_and_records_the_former_path() {
    let db = TestDb::pooled().await;
    let mut fixture = fixture();
    first_import(&db, &mut fixture).await;
    snapshot(
        &mut fixture,
        BUILD_2,
        &[quest("T", "A", 1), quest("New", "B", 2)],
        &["/Game/Q/R/R.R"],
    );
    declare(
        &fixture,
        BUILD_2,
        "[[move]]\nfrom = \"/Game/Q/T/B.B\"\nto = \"/Game/Q/New/B.B\"\n",
    );
    let report = import(db.pool(), &fixture.options_of(BUILD_2)).await;
    assert!(report.contains(&"moved: /Game/Q/T/B.B -> /Game/Q/New/B.B (quest_id 3)".to_owned()));
    assert_eq!(
        map(db.pool()).await[2],
        "3 /Game/Q/New/B.B B 2 2026-12-04 2026-12-05 -"
    );
    assert_eq!(
        texts(
            db.pool(),
            "SELECT quest_path || ' ' || quest_id || ' ' || replaced_in_build FROM content.quest_map_former_path"
        )
        .await,
        ["/Game/Q/T/B.B 3 2026-12-05"]
    );
    assert_eq!(
        texts(
            db.pool(),
            "SELECT quest_id::text FROM content.quest WHERE name = 'B'"
        )
        .await,
        ["3"]
    );
}

#[tokio::test]
async fn an_undeclared_removal_of_a_referenced_path_stops_the_import_and_keeps_nothing() {
    let db = TestDb::pooled().await;
    let mut fixture = fixture();
    first_import(&db, &mut fixture).await;
    // the owners of the progress rows (quest_progress_character_id_fkey, game 0010)
    add_owners_without_their_content(db.pool(), 1, &[(7, "Owner_7"), (8, "Owner_8")]).await;
    // a progress row of B, and a test table with an unindexed two-column key to the registry
    exec(
        db.pool(),
        "INSERT INTO game.quest_progress (character_id, quest_id, quest_hash, completed, task1, task2, task3, task4, task5, accepted_at, count) \
         VALUES (7, 3, 2, 1, 0, 0, 0, 0, 0, now(), 1);
         ALTER TABLE content.quest_map ADD CONSTRAINT quest_map_test_pair_key UNIQUE (quest_id, quest_path);
         CREATE SCHEMA test_operator;
         CREATE TABLE test_operator.pinned (quest_id integer, quest_path text,
             FOREIGN KEY (quest_id, quest_path) REFERENCES content.quest_map (quest_id, quest_path));
         INSERT INTO test_operator.pinned VALUES (3, '/Game/Q/T/B.B'), (3, '/Game/Q/T/B.B');",
    )
    .await;
    snapshot(
        &mut fixture,
        BUILD_2,
        &[quest("T", "A", 1), quest("New", "B", 2)],
        &["/Game/Q/R/R.R"],
    );
    let before = map(db.pool()).await;
    match run_import(db.pool(), &fixture.options_of(BUILD_2)).await {
        Err(ImportError::QuestMapBlocked {
            path,
            tables,
            rows,
            candidates,
        }) => {
            assert_eq!(path, "/Game/Q/T/B.B");
            assert_eq!(
                tables,
                ["game.quest_progress: 1", "test_operator.pinned: 2"]
            );
            assert_eq!(rows, 3);
            assert_eq!(candidates, ["/Game/Q/New/B.B"]);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(map(db.pool()).await, before);
    assert_eq!(count(db.pool(), "content.quest").await, 2);

    // a declared removal goes through; the progress row survives with its id
    declare(
        &fixture,
        BUILD_2,
        "[[remove]]\npath = \"/Game/Q/T/B.B\"\nreason = \"removed by the test patch\"\n",
    );
    let report = import(db.pool(), &fixture.options_of(BUILD_2)).await;
    assert!(
        report
            .contains(&"removed: /Game/Q/T/B.B (quest_id 3; removed by the test patch)".to_owned())
    );
    assert_eq!(
        map(db.pool()).await[2],
        "3 /Game/Q/T/B.B B 2 2026-12-04 2026-12-04 2026-12-05"
    );
    assert_eq!(
        map(db.pool()).await[3],
        "4 /Game/Q/New/B.B B 2 2026-12-05 2026-12-05 -"
    );
    assert_eq!(count(db.pool(), "game.quest_progress").await, 1);
}

#[tokio::test]
async fn a_changed_hash_with_progress_rows_stops_the_import() {
    let db = TestDb::pooled().await;
    let mut fixture = fixture();
    first_import(&db, &mut fixture).await;
    // the owners of the progress rows (quest_progress_character_id_fkey, game 0010)
    add_owners_without_their_content(db.pool(), 1, &[(7, "Owner_7"), (8, "Owner_8")]).await;
    snapshot(
        &mut fixture,
        BUILD_2,
        &[quest("T", "A", 1), quest("T", "B", 9)],
        &["/Game/Q/R/R.R"],
    );
    exec(
        db.pool(),
        "INSERT INTO game.quest_progress (character_id, quest_id, quest_hash, completed, task1, task2, task3, task4, task5, accepted_at, count) \
         VALUES (7, 3, 2, 0, 0, 0, 0, 0, 0, now(), 0)",
    )
    .await;
    match run_import(db.pool(), &fixture.options_of(BUILD_2)).await {
        Err(ImportError::QuestHashChanged { quest_id, old, new }) => {
            assert_eq!((quest_id, old, new), (3, 2, 9));
        }
        other => panic!("{other:?}"),
    }
    exec(db.pool(), "DELETE FROM game.quest_progress").await;
    let report = import(db.pool(), &fixture.options_of(BUILD_2)).await;
    assert!(report.contains(&"quest_hash changed: /Game/Q/T/B.B (quest_id 3) 2 -> 9".to_owned()));
    assert_eq!(
        map(db.pool()).await[2],
        "3 /Game/Q/T/B.B B 9 2026-12-04 2026-12-05 -"
    );
}

#[tokio::test]
async fn a_former_path_that_comes_back_undeclared_stops_the_import() {
    let db = TestDb::pooled().await;
    let mut fixture = fixture();
    first_import(&db, &mut fixture).await;
    snapshot(
        &mut fixture,
        BUILD_2,
        &[quest("T", "A", 1), quest("New", "B", 2)],
        &["/Game/Q/R/R.R"],
    );
    declare(
        &fixture,
        BUILD_2,
        "[[move]]\nfrom = \"/Game/Q/T/B.B\"\nto = \"/Game/Q/New/B.B\"\n",
    );
    import(db.pool(), &fixture.options_of(BUILD_2)).await;
    snapshot(
        &mut fixture,
        "2026-12-06",
        &[quest("T", "A", 1), quest("New", "B", 2), quest("T", "B", 4)],
        &["/Game/Q/R/R.R"],
    );
    match run_import(db.pool(), &fixture.options_of("2026-12-06")).await {
        Err(ImportError::Registry { table, problem }) => {
            assert_eq!(table, "content.quest_map");
            assert!(problem.contains("comes back undeclared"), "{problem}");
        }
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn a_removed_lock_quest_keeps_the_dependent_quest_and_is_reported() {
    // K74: lock_quest_id refers to the registry, which keeps the removed quest
    let db = TestDb::pooled().await;
    let mut fixture = fixture();
    snapshot(
        &mut fixture,
        common::BUILD,
        &[locked_quest("A", 1, "B"), quest("T", "B", 2)],
        &["/Game/Q/R/R.R"],
    );
    import(db.pool(), &fixture.options()).await;
    assert_eq!(
        texts(db.pool(), "SELECT quest_id || ' ' || coalesce(lock_quest_id::text, '-') FROM content.quest ORDER BY 1").await,
        ["2 3", "3 -"]
    );

    // the asset of B is gone, a registration still names it: no copy refresh, no removal, but reported
    snapshot(
        &mut fixture,
        BUILD_2,
        &[locked_quest("A", 1, "B")],
        &["/Game/Q/R/R.R", "/Game/Q/T/B.B"],
    );
    let report = import(db.pool(), &fixture.options_of(BUILD_2)).await;
    let lock_line = "lock quest removed: /Game/Q/T/A.A needs /Game/Q/T/B.B, which has no quest asset in this build";
    assert!(report.contains(&lock_line.to_owned()), "{report:?}");
    assert_eq!(
        map(db.pool()).await[2],
        "3 /Game/Q/T/B.B B 2 2026-12-04 2026-12-05 -"
    );
    assert_eq!(
        texts(db.pool(), "SELECT quest_id || ' ' || coalesce(lock_quest_id::text, '-') FROM content.quest ORDER BY 1").await,
        ["2 3"]
    );

    // B is gone entirely: removed, and the dependent quest still imports
    snapshot(
        &mut fixture,
        "2026-12-06",
        &[locked_quest("A", 1, "B")],
        &["/Game/Q/R/R.R"],
    );
    let report = import(db.pool(), &fixture.options_of("2026-12-06")).await;
    assert!(report.contains(&lock_line.to_owned()), "{report:?}");
    assert_eq!(
        map(db.pool()).await[2],
        "3 /Game/Q/T/B.B B 2 2026-12-04 2026-12-05 2026-12-06"
    );
    assert_eq!(
        texts(
            db.pool(),
            "SELECT quest_id || ' ' || lock_quest_id FROM content.quest"
        )
        .await,
        ["2 3"]
    );
}

#[tokio::test]
async fn a_registration_only_path_advances_its_last_build_and_keeps_its_copies() {
    // rule 9 as clarified: last_seen_build for every path of the build, the copies only from an asset
    let db = TestDb::pooled().await;
    let mut fixture = fixture();
    first_import(&db, &mut fixture).await;
    snapshot(
        &mut fixture,
        BUILD_2,
        &[quest("T", "A", 1)],
        &["/Game/Q/R/R.R", "/Game/Q/T/B.B"],
    );
    import(db.pool(), &fixture.options_of(BUILD_2)).await;
    assert_eq!(
        map(db.pool()).await,
        [
            "1 /Game/Q/R/R.R - - 2026-12-04 2026-12-05 -",
            "2 /Game/Q/T/A.A A 1 2026-12-04 2026-12-05 -",
            "3 /Game/Q/T/B.B B 2 2026-12-04 2026-12-05 -",
        ]
    );
}

#[tokio::test]
async fn the_report_counts_open_progress_rows_of_removed_quests() {
    let db = TestDb::pooled().await;
    let mut fixture = fixture();
    first_import(&db, &mut fixture).await;
    // the owners of the progress rows (quest_progress_character_id_fkey, game 0010)
    add_owners_without_their_content(db.pool(), 1, &[(7, "Owner_7"), (8, "Owner_8")]).await;
    exec(
        db.pool(),
        "INSERT INTO game.quest_progress (character_id, quest_id, quest_hash, completed, task1, task2, task3, task4, task5, accepted_at, count)          VALUES (7, 3, 2, 0, 0, 0, 0, 0, 0, now(), 0), (8, 3, 2, 1, 0, 0, 0, 0, 0, now(), 1)",
    )
    .await;
    snapshot(
        &mut fixture,
        BUILD_2,
        &[quest("T", "A", 1)],
        &["/Game/Q/R/R.R"],
    );
    declare(
        &fixture,
        BUILD_2,
        "[[remove]]
path = \"/Game/Q/T/B.B\"
reason = \"patch\"
",
    );
    let report = import(db.pool(), &fixture.options_of(BUILD_2)).await;
    assert!(
        report.contains(
            &"1 open progress row(s) of removed quests; the server closes them when the character loads"
                .to_owned()
        ),
        "{report:?}"
    );
}

#[tokio::test]
async fn a_new_path_that_differs_from_a_quest_path_only_in_case_stops_the_import() {
    let db = TestDb::pooled().await;
    let mut fixture = fixture();
    first_import(&db, &mut fixture).await;
    snapshot(
        &mut fixture,
        BUILD_2,
        &[quest("T", "A", 1), quest("T", "B", 2), quest("t", "B", 5)],
        &["/Game/Q/R/R.R"],
    );
    match run_import(db.pool(), &fixture.options_of(BUILD_2)).await {
        Err(ImportError::Registry { problem, .. }) => {
            assert!(
                problem.contains("/Game/Q/t/B.B") && problem.contains("only in case"),
                "{problem}"
            );
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(count(db.pool(), "content.quest_map").await, 3);
}

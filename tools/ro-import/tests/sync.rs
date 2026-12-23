//! Synchronizing single tables: parity, idempotence, deletes, blocked deletes, rollback.
//! Every test has its own database (`RO_TEST_DB_URL` is mandatory).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]

mod common;

use common::{
    Fixture, count, exec, simple_mapping, simple_rows, simple_table, snap_mini, texts,
    wait_until_blocked,
};
use ro_db::PgPool;
use ro_db::test_support::TestDb;
use ro_import::{ImportError, SchemaProblem, run_import};

/// A migrated database with `content.ware` and its fixture.
async fn item_db(rows: &[(i32, i32)]) -> (TestDb, Fixture) {
    let db = TestDb::pooled().await;
    exec(db.pool(), &simple_table("ware")).await;
    let mut fixture = Fixture::new();
    fixture
        .mapping("ware", &simple_mapping("ware"))
        .file("ware.jsonl", simple_rows(rows));
    (db, fixture)
}

async fn items(pool: &PgPool) -> Vec<String> {
    texts(
        pool,
        "SELECT id || '=' || coalesce(val::text, 'null') FROM content.ware ORDER BY id",
    )
    .await
}

/// `xmin` of every row: changes when the row is written again.
async fn row_versions(pool: &PgPool) -> Vec<String> {
    texts(
        pool,
        "SELECT id || ':' || xmin::text FROM content.ware ORDER BY id",
    )
    .await
}

#[tokio::test]
async fn import_mini_snapshot_reaches_parity() {
    let (options, schema) = snap_mini();
    let db = TestDb::pooled().await;
    exec(db.pool(), &schema).await;
    let report = run_import(db.pool(), &options).await.unwrap();

    let summary: Vec<_> = report
        .tables
        .iter()
        .map(|t| (t.table.as_str(), t.source_rows, t.collapsed_rows, t.db_rows))
        .collect();
    assert_eq!(
        summary,
        [("content.rank_row", 3, 0, 3), ("content.shop_row", 3, 1, 3)]
    );
    assert!(report.tables.iter().all(|t| t.diff == 0));
    assert!(report.build_info_updated);
    assert_eq!(
        texts(
            db.pool(),
            "SELECT level || ' ' || max_exp FROM content.rank_row ORDER BY level"
        )
        .await,
        ["1 50", "2 120", "100 8787513576"]
    );
    assert_eq!(
        texts(db.pool(), "SELECT concat_ws(' ', selling_group_id, item_template_id, buy_price, sell_price) FROM content.shop_row ORDER BY selling_group_id, item_template_id").await,
        ["1 10 100 25", "1 11 0 0", "2 10 3000000000 1"]
    );
    assert_eq!(
        texts(db.pool(), "SELECT table_name || ' ' || client_build || ' ' || row_count || ' ' || length(source_sha256) FROM content.import_meta ORDER BY 1").await,
        ["content.rank_row 2026-12-04 3 64", "content.shop_row 2026-12-04 3 64"]
    );
    assert_eq!(
        texts(db.pool(), "SELECT client_build FROM content.build_info").await,
        ["2026-12-04"]
    );
}

#[tokio::test]
async fn reimport_changes_nothing_when_the_source_is_the_same() {
    let (db, fixture) = item_db(&[(1, 10), (2, 20)]).await;
    let first = run_import(db.pool(), &fixture.options()).await.unwrap();
    assert_eq!(first.tables[0].inserted, 2);
    let before = row_versions(db.pool()).await;
    let second = run_import(db.pool(), &fixture.options()).await.unwrap();
    let t = &second.tables[0];
    assert_eq!((t.inserted, t.updated, t.deleted, t.diff), (0, 0, 0, 0));
    assert_eq!(row_versions(db.pool()).await, before);
}

#[tokio::test]
async fn reimport_is_idempotent_and_deletes_removed_rows() {
    let (db, mut fixture) = item_db(&[(1, 10), (2, 20), (3, 30), (4, 40)]).await;
    run_import(db.pool(), &fixture.options()).await.unwrap();
    let before = row_versions(db.pool()).await;

    // 2 left, 3 changed, 4 became null, 5 is new
    fixture.file(
        "ware.jsonl",
        "{\"Id\":1,\"Val\":10}\n{\"Id\":3,\"Val\":31}\n{\"Id\":4,\"Val\":null}\n{\"Id\":5,\"Val\":50}\n",
    );
    let report = run_import(db.pool(), &fixture.options()).await.unwrap();
    let t = &report.tables[0];
    assert_eq!((t.inserted, t.updated, t.deleted, t.diff), (1, 2, 1, 0));
    assert_eq!(items(db.pool()).await, ["1=10", "3=31", "4=null", "5=50"]);
    // the row that did not change was not written
    assert_eq!(row_versions(db.pool()).await[0], before[0]);
}

#[tokio::test]
async fn rows_written_by_hand_are_brought_back_to_the_source() {
    let (db, fixture) = item_db(&[(1, 10), (2, 20)]).await;
    run_import(db.pool(), &fixture.options()).await.unwrap();
    exec(db.pool(), "UPDATE content.ware SET val = 99 WHERE id = 1; DELETE FROM content.ware WHERE id = 2; INSERT INTO content.ware VALUES (7, 7)").await;
    run_import(db.pool(), &fixture.options()).await.unwrap();
    assert_eq!(items(db.pool()).await, ["1=10", "2=20"]);
}

#[tokio::test]
async fn values_arrive_exactly_and_are_never_sql() {
    let db = TestDb::pooled().await;
    exec(db.pool(), "CREATE TABLE content.exact (id bigint PRIMARY KEY, small smallint NOT NULL, r real NOT NULL, d double precision NOT NULL, flag boolean NOT NULL, label text)").await;
    let column = |name: &str, ty: &str, extra: &str| {
        format!("\n[[column]]\ntarget = \"{name}\"\nsource = \"{name}\"\nty = \"{ty}\"\n{extra}\n")
    };
    let mapping = "target = \"content.exact\"\nkind = \"imported\"\nstatus = \"verified\"\nbasis = \"test\"\nkey = [\"id\"]\n\n[[source]]\nfile = \"exact.jsonl\"\ntable = \"E\"\n".to_owned()
        + &column("id", "bigint", "")
        + &column("small", "smallint", "")
        + &column("r", "real", "")
        + &column("d", "double precision", "")
        + &column("flag", "boolean", "convert = \"int_to_bool\"")
        + &column("label", "text", "nullable = true");
    let mut fixture = Fixture::new();
    fixture.mapping("exact", &mapping).file(
        "exact.jsonl",
        concat!(
            r#"{"id":9223372036854775807,"small":-32768,"r":5736.9683,"d":0.1,"flag":1,"label":"'); DROP TABLE content.exact; -- \" \\ {NULL}"}"#,
            "\n",
            r#"{"id":9007199254740993,"small":0,"r":9.99e-05,"d":1.7976931348623157e308,"flag":0,"label":""}"#,
            "\n",
            r#"{"id":-9223372036854775808,"small":1,"r":3,"d":5e-324,"flag":0,"label":null}"#,
            "\n",
        ),
    );
    run_import(db.pool(), &fixture.options()).await.unwrap();
    let rows: Vec<(i64, i16, f32, f64, bool, Option<String>)> =
        sqlx::query_as("SELECT id, small, r, d, flag, label FROM content.exact ORDER BY id DESC")
            .fetch_all(db.pool())
            .await
            .unwrap();
    assert_eq!(
        rows,
        [
            (
                i64::MAX,
                i16::MIN,
                5736.9683,
                0.1,
                true,
                Some("'); DROP TABLE content.exact; -- \" \\ {NULL}".to_owned())
            ),
            (
                9_007_199_254_740_993,
                0,
                9.99e-5,
                f64::MAX,
                false,
                Some(String::new())
            ),
            (i64::MIN, 1, 3.0, 5e-324, false, None),
        ]
    );
    let again = run_import(db.pool(), &fixture.options()).await.unwrap();
    assert_eq!(again.tables[0].updated, 0);
}

#[tokio::test]
async fn many_batches_arrive_completely() {
    let rows: Vec<(i32, i32)> = (0..12_345).map(|i| (i, i * 7)).collect();
    let (db, fixture) = item_db(&rows).await;
    let report = run_import(db.pool(), &fixture.options()).await.unwrap();
    assert_eq!(report.tables[0].db_rows, 12_345);
    let wrong: i64 = sqlx::query_scalar("SELECT count(*) FROM content.ware WHERE val <> id * 7")
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert_eq!(wrong, 0);
}

// --- failures leave the table unchanged -------------------------------------------------------------

#[tokio::test]
async fn bad_jsonl_row_reports_location_and_rolls_back() {
    let (mut options, schema) = snap_mini();
    let db = TestDb::pooled().await;
    exec(db.pool(), &schema).await;
    let mut fixture = Fixture::new();
    fixture.file(
        "live_ram_LEVEL_UP.jsonl",
        "{\"Level\":1,\"MaxExp\":\"50\"}\n{\"Level\":2,\"MaxExp\":\"120\"}\n{\"Level\":3,\"MaxExp\":\"12x\"}\n",
    );
    fixture.file(
        "live_ram_SELLINGITEM.jsonl",
        "{\"SellingGroup\":1,\"ItemNum\":1,\"BuyPrice\":1,\"SellPrice\":1}\n",
    );
    options.builds_dir = fixture.builds_dir();
    let e = run_import(db.pool(), &options).await.unwrap_err();
    assert!(
        matches!(e, ImportError::Row { line: 3, ref path, ref file, .. } if path.contains("MaxExp") && file == "live_ram_LEVEL_UP.jsonl"),
        "{e:?}"
    );
    assert_eq!(count(db.pool(), "content.rank_row").await, 0);
    assert_eq!(count(db.pool(), "content.import_meta").await, 0);
    assert_eq!(count(db.pool(), "content.build_info").await, 0);
}

#[tokio::test]
async fn an_error_after_many_written_batches_keeps_the_old_rows() {
    let (db, mut fixture) = item_db(&[(1, 10)]).await;
    run_import(db.pool(), &fixture.options()).await.unwrap();
    let mut rows = simple_rows(&(0..9_000).map(|i| (i, 0)).collect::<Vec<_>>());
    rows.push_str("{\"Id\":9000,\"Val\":0,\"New\":1}\n");
    fixture.file("ware.jsonl", rows);
    let e = run_import(db.pool(), &fixture.options()).await.unwrap_err();
    assert!(matches!(e, ImportError::Coverage { .. }), "{e:?}");
    assert_eq!(items(db.pool()).await, ["1=10"]);
}

#[tokio::test]
async fn a_failed_constraint_of_the_table_rolls_back() {
    let (db, mut fixture) = item_db(&[(1, 10)]).await;
    exec(db.pool(), "ALTER TABLE content.ware ADD CHECK (val >= 0)").await;
    run_import(db.pool(), &fixture.options()).await.unwrap();
    fixture.file("ware.jsonl", simple_rows(&[(1, 11), (2, -1)]));
    let e = run_import(db.pool(), &fixture.options()).await.unwrap_err();
    assert!(matches!(e, ImportError::Db(_)), "{e:?}");
    assert_eq!(items(db.pool()).await, ["1=10"]);
}

// --- blocked deletes --------------------------------------------------------------------------------

#[tokio::test]
async fn referenced_row_blocks_delete_whatever_the_foreign_key_would_do() {
    for action in [
        "NO ACTION",
        "RESTRICT",
        "CASCADE",
        "SET NULL",
        "SET DEFAULT",
        "NO ACTION DEFERRABLE INITIALLY DEFERRED",
    ] {
        let (db, mut fixture) = item_db(&[(1, 10), (2, 20), (3, 30), (4, 40)]).await;
        exec(db.pool(), &format!("CREATE TABLE game.bag (bag_id integer PRIMARY KEY, item_id integer, CONSTRAINT bag_item_fkey FOREIGN KEY (item_id) REFERENCES content.ware (id) ON DELETE {action})")).await;
        run_import(db.pool(), &fixture.options()).await.unwrap();
        exec(
            db.pool(),
            "INSERT INTO game.bag VALUES (1, 2), (2, 2), (3, 3), (4, NULL)",
        )
        .await;

        // 2 and 3 are in bags, 4 is not; 1 changes
        fixture.file("ware.jsonl", simple_rows(&[(1, 11)]));
        match run_import(db.pool(), &fixture.options()).await {
            Err(ImportError::BlockedDelete {
                table,
                keys,
                referenced_by,
            }) => {
                assert_eq!(table, "content.ware", "{action}");
                assert_eq!(keys, ["2", "3"], "{action}");
                assert_eq!(referenced_by, ["game.bag (bag_item_fkey)"]);
            }
            other => panic!("{action}: {other:?}"),
        }
        // nothing changed: neither the table nor the player's rows
        assert_eq!(
            items(db.pool()).await,
            ["1=10", "2=20", "3=30", "4=40"],
            "{action}"
        );
        assert_eq!(
            texts(
                db.pool(),
                "SELECT bag_id || ':' || coalesce(item_id::text, '-') FROM game.bag ORDER BY bag_id"
            )
            .await,
            ["1:2", "2:2", "3:3", "4:-"],
            "{action}"
        );

        // once the references are gone the import goes through
        exec(db.pool(), "DELETE FROM game.bag WHERE item_id IS NOT NULL").await;
        run_import(db.pool(), &fixture.options()).await.unwrap();
        assert_eq!(items(db.pool()).await, ["1=11"]);
    }
}

#[tokio::test]
async fn a_composite_foreign_key_blocks_too() {
    let (options, schema) = snap_mini();
    let db = TestDb::pooled().await;
    exec(db.pool(), &schema).await;
    // the columns are listed in another order than in the primary key
    exec(db.pool(), "CREATE TABLE game.\"Odd \"\"name\" (item integer, \"group\" integer, FOREIGN KEY (item, \"group\") REFERENCES content.shop_row (item_template_id, selling_group_id) ON DELETE CASCADE)").await;
    run_import(db.pool(), &options).await.unwrap();
    exec(
        db.pool(),
        "INSERT INTO game.\"Odd \"\"name\" VALUES (10, 2)",
    )
    .await;

    let mut fixture = Fixture::new();
    fixture.file(
        "live_ram_LEVEL_UP.jsonl",
        "{\"Level\":1,\"MaxExp\":\"50\"}\n",
    );
    fixture.file(
        "live_ram_SELLINGITEM.jsonl",
        "{\"SellingGroup\":1,\"ItemNum\":10,\"BuyPrice\":1,\"SellPrice\":1}\n",
    );
    let mut changed = options;
    changed.builds_dir = fixture.builds_dir();
    match run_import(db.pool(), &changed).await {
        Err(ImportError::BlockedDelete { table, keys, .. }) => {
            assert_eq!(table, "content.shop_row");
            assert_eq!(keys, ["(2, 10)"]);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(count(db.pool(), "content.shop_row").await, 3);
    assert_eq!(count(db.pool(), "game.\"Odd \"\"name\"").await, 1);
}

#[tokio::test]
async fn a_reference_that_is_being_written_during_the_import_blocks_as_well() {
    let (db, mut fixture) = item_db(&[(1, 10), (2, 20)]).await;
    exec(
        db.pool(),
        "CREATE TABLE game.bag (item_id integer REFERENCES content.ware (id) ON DELETE CASCADE)",
    )
    .await;
    run_import(db.pool(), &fixture.options()).await.unwrap();

    let mut player = db.pool().begin().await.unwrap();
    sqlx::query("INSERT INTO game.bag VALUES (2)")
        .execute(&mut *player)
        .await
        .unwrap();
    fixture.file("ware.jsonl", simple_rows(&[(1, 10)]));
    let (pool, options) = (db.pool().clone(), fixture.options());
    let import = tokio::spawn(async move { run_import(&pool, &options).await });
    wait_until_blocked(db.pool()).await;
    assert!(!import.is_finished(), "the import must wait for the player");
    player.commit().await.unwrap();
    let result = import.await.unwrap();
    assert!(
        matches!(result, Err(ImportError::BlockedDelete { ref keys, .. }) if *keys == ["2"]),
        "{result:?}"
    );
    assert_eq!(count(db.pool(), "game.bag").await, 1);
}

#[tokio::test]
async fn a_foreign_key_added_while_the_import_waits_is_respected() {
    let (db, mut fixture) = item_db(&[(1, 10), (2, 20)]).await;
    exec(
        db.pool(),
        "CREATE TABLE game.bag (bag_id integer PRIMARY KEY, item_id integer)",
    )
    .await;
    run_import(db.pool(), &fixture.options()).await.unwrap();
    exec(db.pool(), "INSERT INTO game.bag VALUES (1, 2)").await;

    // A migration adds the key after the import read the catalog and before it locks the table.
    let mut migration = db.pool().begin().await.unwrap();
    sqlx::query("ALTER TABLE game.bag ADD CONSTRAINT bag_item_fkey FOREIGN KEY (item_id) REFERENCES content.ware (id) ON DELETE SET NULL")
        .execute(&mut *migration)
        .await
        .unwrap();
    fixture.file("ware.jsonl", simple_rows(&[(1, 10)]));
    let (pool, options) = (db.pool().clone(), fixture.options());
    let import = tokio::spawn(async move { run_import(&pool, &options).await });
    wait_until_blocked(db.pool()).await;
    migration.commit().await.unwrap();

    let result = import.await.unwrap();
    assert!(
        matches!(&result, Err(ImportError::BlockedDelete { keys, referenced_by, .. })
            if *keys == ["2"] && *referenced_by == ["game.bag (bag_item_fkey)"]),
        "{result:?}"
    );
    assert_eq!(
        texts(
            db.pool(),
            "SELECT bag_id || ':' || coalesce(item_id::text, 'null') FROM game.bag"
        )
        .await,
        ["1:2"]
    );
    assert_eq!(items(db.pool()).await, ["1=10", "2=20"]);
}

#[tokio::test]
async fn a_column_change_while_the_import_waits_is_found() {
    let (db, fixture) = item_db(&[(1, 10)]).await;
    let mut migration = db.pool().begin().await.unwrap();
    sqlx::query("ALTER TABLE content.ware ALTER COLUMN val TYPE bigint")
        .execute(&mut *migration)
        .await
        .unwrap();
    let (pool, options) = (db.pool().clone(), fixture.options());
    let import = tokio::spawn(async move { run_import(&pool, &options).await });
    wait_until_blocked(db.pool()).await;
    migration.commit().await.unwrap();
    let result = import.await.unwrap();
    assert!(
        matches!(&result, Err(ImportError::Schema { problems, .. })
            if matches!(problems.as_slice(), [SchemaProblem::TypeDiffers { .. }])),
        "{result:?}"
    );
    assert_eq!(count(db.pool(), "content.ware").await, 0);
}

#[tokio::test]
async fn a_snapshot_file_changed_while_the_import_waits_is_refused() {
    let (db, fixture) = item_db(&[(1, 10)]).await;
    let mut other = db.pool().begin().await.unwrap();
    sqlx::query("LOCK TABLE content.ware IN ACCESS EXCLUSIVE MODE")
        .execute(&mut *other)
        .await
        .unwrap();
    let (pool, options) = (db.pool().clone(), fixture.options());
    let import = tokio::spawn(async move { run_import(&pool, &options).await });
    wait_until_blocked(db.pool()).await;
    // Same number of rows, other content; the manifest is not touched.
    let file = fixture.builds_dir().join(common::BUILD).join("ware.jsonl");
    std::fs::write(&file, simple_rows(&[(1, 99)])).unwrap();
    other.rollback().await.unwrap();

    let result = import.await.unwrap();
    assert!(
        matches!(&result, Err(ImportError::Manifest(m)) if m.contains("ware.jsonl")),
        "{result:?}"
    );
    assert_eq!(count(db.pool(), "content.ware").await, 0);
    assert_eq!(count(db.pool(), "content.import_meta").await, 0);
}

#[tokio::test]
async fn a_partitioned_table_that_refers_is_named_once() {
    let (db, mut fixture) = item_db(&[(1, 10), (2, 20)]).await;
    exec(
        db.pool(),
        "CREATE TABLE game.bag (kind integer NOT NULL, item_id integer,          CONSTRAINT bag_item_fkey FOREIGN KEY (item_id) REFERENCES content.ware (id) ON DELETE CASCADE)          PARTITION BY LIST (kind);          CREATE TABLE game.bag_a PARTITION OF game.bag FOR VALUES IN (1);          CREATE TABLE game.bag_b PARTITION OF game.bag FOR VALUES IN (2)",
    )
    .await;
    run_import(db.pool(), &fixture.options()).await.unwrap();
    exec(db.pool(), "INSERT INTO game.bag VALUES (1, 2), (2, 2)").await;
    fixture.file("ware.jsonl", simple_rows(&[(1, 10)]));
    let result = run_import(db.pool(), &fixture.options()).await;
    assert!(
        matches!(&result, Err(ImportError::BlockedDelete { keys, referenced_by, .. })
            if *keys == ["2"] && *referenced_by == ["game.bag (bag_item_fkey)"]),
        "{result:?}"
    );
    assert_eq!(count(db.pool(), "game.bag").await, 2);
}

#[tokio::test]
async fn a_unique_value_can_move_from_a_removed_row_to_a_new_one() {
    let (db, mut fixture) = item_db(&[(1, 10), (2, 20)]).await;
    exec(db.pool(), "ALTER TABLE content.ware ADD UNIQUE (val)").await;
    run_import(db.pool(), &fixture.options()).await.unwrap();
    fixture.file("ware.jsonl", simple_rows(&[(1, 10), (3, 20)]));
    run_import(db.pool(), &fixture.options()).await.unwrap();
    assert_eq!(items(db.pool()).await, ["1=10", "3=20"]);
}

// --- tables the import does not own --------------------------------------------------------------------

#[tokio::test]
async fn server_owned_and_schema_only_tables_are_untouched() {
    let (db, mut fixture) = item_db(&[(1, 10)]).await;
    for (table, kind) in [("rate", "server_owned"), ("plan", "schema_only")] {
        fixture.mapping(table, &format!("target = \"content.{table}\"\nkind = \"{kind}\"\nstatus = \"guessed\"\nbasis = \"test\"\norigin = \"none\"\n\n[[column]]\ntarget = \"id\"\nty = \"integer\"\n"));
        exec(db.pool(), &format!("CREATE TABLE content.{table} (id integer PRIMARY KEY); INSERT INTO content.{table} VALUES (42)")).await;
    }
    let versions = "SELECT 'rate' || id || xmin::text FROM content.rate UNION ALL SELECT 'plan' || id || xmin::text FROM content.plan";
    let before = texts(db.pool(), versions).await;
    let report = run_import(db.pool(), &fixture.options()).await.unwrap();
    assert_eq!(report.tables.len(), 1);
    assert_eq!(texts(db.pool(), versions).await, before);
    assert_eq!(before.len(), 2);
    assert_eq!(count(db.pool(), "content.import_meta").await, 1);
}

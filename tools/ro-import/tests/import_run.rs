//! A whole import run: schema check, order of linked tables, builds, partial failure, locking, integrity.
//! Every test has its own database (`RO_TEST_DB_URL` is mandatory).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]

mod common;

use std::fs;

use common::{
    BUILD, Fixture, count, exec, simple_mapping, simple_rows, simple_table, texts,
    wait_until_blocked,
};
use ro_db::PgPool;
use ro_db::test_support::TestDb;
use ro_import::{IMPORT_LOCK_KEY, ImportError, LaterTable, SchemaProblem, run_import, run_report};

const NEXT_BUILD: &str = "2027-01-15";

async fn rows_of(pool: &PgPool, table: &str) -> Vec<String> {
    texts(
        pool,
        &format!(
            "SELECT id || '=' || coalesce(val::text, 'null') FROM content.{table} ORDER BY id"
        ),
    )
    .await
}

async fn build_info(pool: &PgPool) -> Vec<String> {
    texts(pool, "SELECT client_build FROM content.build_info").await
}

async fn meta(pool: &PgPool) -> Vec<String> {
    texts(pool, "SELECT table_name || ' ' || client_build || ' ' || row_count FROM content.import_meta ORDER BY table_name").await
}

/// Tables of the given names with one row `(1, 10)` each, in both builds; the second has `(1, 11)`.
async fn several(tables: &[&str]) -> (TestDb, Fixture) {
    let db = TestDb::pooled().await;
    let mut fixture = Fixture::new();
    for table in tables {
        exec(db.pool(), &simple_table(table)).await;
        fixture
            .mapping(table, &simple_mapping(table))
            .file(&format!("{table}.jsonl"), simple_rows(&[(1, 10)]))
            .file_of(
                NEXT_BUILD,
                &format!("{table}.jsonl"),
                simple_rows(&[(1, 11)]),
            );
    }
    (db, fixture)
}

/// `val` of `child` refers to `parent`.
async fn link(pool: &PgPool, child: &str, parent: &str, action: &str) {
    exec(pool, &format!("ALTER TABLE content.{child} ADD CONSTRAINT {child}_val_fkey FOREIGN KEY (val) REFERENCES content.{parent} (id) {action}")).await;
}

// --- nothing to do is not success ------------------------------------------------------------------------

#[tokio::test]
async fn zero_mappings_are_an_error_and_change_nothing() {
    let db = TestDb::pooled().await;
    let mut fixture = Fixture::new();
    fixture.file("ware.jsonl", simple_rows(&[(1, 1)]));
    let result = run_import(db.pool(), &fixture.options()).await;
    assert!(
        matches!(result, Err(ImportError::NoImportedMappings(_))),
        "{result:?}"
    );
    // only files that are no mappings, or mappings of other kinds
    fixture.mapping("_example", "not even TOML");
    fixture.mapping("plan", "target = \"content.plan\"\nkind = \"schema_only\"\nstatus = \"guessed\"\nbasis = \"b\"\norigin = \"none\"\n\n[[column]]\ntarget = \"id\"\nty = \"integer\"\n");
    let result = run_import(db.pool(), &fixture.options()).await;
    assert!(
        matches!(result, Err(ImportError::NoImportedMappings(_))),
        "{result:?}"
    );
    assert!(build_info(db.pool()).await.is_empty());
}

// --- the table must be the one the mapping describes ---------------------------------------------------------

#[tokio::test]
async fn a_table_that_differs_from_its_mapping_fails_before_any_change() {
    use SchemaProblem as P;
    let s = |t: &str| t.to_owned();
    let cases: Vec<(&str, Vec<SchemaProblem>)> = vec![
        ("", vec![P::MissingTable]),
        (
            "CREATE VIEW content.z AS SELECT 1 AS id, 1 AS val",
            vec![P::MissingTable],
        ),
        (
            "CREATE TABLE content.z (id integer PRIMARY KEY)",
            vec![P::MissingColumn(s("val"))],
        ),
        (
            "CREATE TABLE content.z (id integer PRIMARY KEY, val integer, extra text NOT NULL)",
            vec![P::UnmappedRequiredColumn(s("extra"))],
        ),
        (
            "CREATE TABLE content.z (id bigint PRIMARY KEY, val varchar(5))",
            vec![
                P::TypeDiffers {
                    column: s("id"),
                    database: s("bigint"),
                    mapping: "integer",
                },
                P::TypeDiffers {
                    column: s("val"),
                    database: s("character varying(5)"),
                    mapping: "integer",
                },
            ],
        ),
        (
            "CREATE TABLE content.z (id integer PRIMARY KEY, val integer NOT NULL)",
            vec![P::NullableDiffers {
                column: s("val"),
                database: false,
                mapping: true,
            }],
        ),
        (
            "CREATE TABLE content.z (id integer NOT NULL, val integer)",
            vec![P::PrimaryKeyDiffers {
                database: vec![],
                mapping: vec![s("id")],
            }],
        ),
        (
            "CREATE TABLE content.z (id integer, val integer, extra integer DEFAULT 1, PRIMARY KEY (id, extra))",
            vec![P::PrimaryKeyDiffers {
                database: vec![s("id"), s("extra")],
                mapping: vec![s("id")],
            }],
        ),
        (
            "CREATE TABLE content.z (id integer PRIMARY KEY, val integer GENERATED ALWAYS AS (id * 2) STORED)",
            vec![P::GeneratedColumn(s("val"))],
        ),
        (
            "CREATE TABLE content.z (id integer GENERATED ALWAYS AS IDENTITY PRIMARY KEY, val integer)",
            vec![P::GeneratedColumn(s("id"))],
        ),
        (
            "CREATE TABLE content.z (id integer PRIMARY KEY, val integer UNIQUE); CREATE TABLE game.g (v integer CONSTRAINT g_v_fkey REFERENCES content.z (val) ON UPDATE CASCADE)",
            vec![P::ForeignKeyNotOnKey(s("game.g (g_v_fkey)"))],
        ),
        // a non-key column only, even with NO ACTION: one update could re-point the reference
        // (val 10 -> 11 and 9 -> 10 in one statement passes the end-of-statement check)
        (
            "CREATE TABLE content.z (id integer PRIMARY KEY, val integer UNIQUE); CREATE TABLE game.g (v integer CONSTRAINT g_v_fkey REFERENCES content.z (val))",
            vec![P::ForeignKeyNotOnKey(s("game.g (g_v_fkey)"))],
        ),
        // the key and more from another imported table: both sides change within one build
        (
            "CREATE TABLE content.z (id integer PRIMARY KEY, val integer, UNIQUE (id, val)); CREATE TABLE content.zc (i integer, v integer, CONSTRAINT zc_iv_fkey FOREIGN KEY (i, v) REFERENCES content.z (id, val))",
            vec![P::ForeignKeyNotOnKey(s("content.zc (zc_iv_fkey)"))],
        ),
        // the key and more, but an update would change the other table
        (
            "CREATE TABLE content.z (id integer PRIMARY KEY, val integer, UNIQUE (id, val)); CREATE TABLE game.g (i integer, v integer, CONSTRAINT g_iv_fkey FOREIGN KEY (i, v) REFERENCES content.z (id, val) ON UPDATE CASCADE)",
            vec![P::ForeignKeyNotOnKey(s("game.g (g_iv_fkey)"))],
        ),
    ];
    for (ddl, expected) in cases {
        let (db, mut fixture) = several(&["a"]).await;
        exec(db.pool(), ddl).await;
        fixture
            .mapping("z", &simple_mapping("z"))
            .file("z.jsonl", simple_rows(&[(1, 2)]));
        match run_import(db.pool(), &fixture.options()).await {
            Err(ImportError::Schema { table, problems }) => {
                assert_eq!(table, "content.z", "{ddl}");
                assert_eq!(problems, expected, "{ddl}");
            }
            other => panic!("{ddl}: {other:?}"),
        }
        // table `a` comes first and is fine, and still nothing was written
        assert_eq!(count(db.pool(), "content.a").await, 0, "{ddl}");
        assert!(meta(db.pool()).await.is_empty());
    }
}

#[tokio::test]
async fn extra_columns_that_need_no_value_are_accepted() {
    let (db, fixture) = several(&["a"]).await;
    exec(db.pool(), "ALTER TABLE content.a ADD note text, ADD created timestamptz NOT NULL DEFAULT now(), ADD seq integer GENERATED ALWAYS AS IDENTITY").await;
    run_import(db.pool(), &fixture.options()).await.unwrap();
    assert_eq!(rows_of(db.pool(), "a").await, ["1=10"]);
}

#[tokio::test]
async fn the_order_of_a_composite_key_is_the_order_of_the_primary_key() {
    let db = TestDb::pooled().await;
    exec(
        db.pool(),
        "CREATE TABLE content.a (id integer, val integer, PRIMARY KEY (val, id))",
    )
    .await;
    let mut fixture = Fixture::new();
    let mapping = simple_mapping("a").replace("nullable = true", "");
    fixture.file("a.jsonl", simple_rows(&[(1, 2)]));
    fixture.mapping("a", &mapping.replace("[\"id\"]", "[\"id\", \"val\"]"));
    let result = run_import(db.pool(), &fixture.options()).await;
    assert!(
        matches!(&result, Err(ImportError::Schema { problems, .. }) if matches!(problems.as_slice(), [SchemaProblem::PrimaryKeyDiffers { .. }])),
        "{result:?}"
    );
    fixture.mapping("a", &mapping.replace("[\"id\"]", "[\"val\", \"id\"]"));
    run_import(db.pool(), &fixture.options()).await.unwrap();
}

#[tokio::test]
async fn no_table_may_refer_to_a_line_number() {
    let (db, mut fixture) = several(&["a"]).await;
    fixture
        .mapping("a", &simple_mapping("a").replace("\"Id\"", "\"$line\""))
        .file("a.jsonl", "{\"Val\":5}\n");
    run_import(db.pool(), &fixture.options()).await.unwrap();
    exec(
        db.pool(),
        "CREATE TABLE game.g (v integer CONSTRAINT g_v_fkey REFERENCES content.a (id))",
    )
    .await;
    let result = run_import(db.pool(), &fixture.options()).await;
    assert!(
        matches!(&result, Err(ImportError::Schema { problems, .. }) if *problems == [SchemaProblem::LineColumnReferenced("game.g (g_v_fkey)".to_owned())]),
        "{result:?}"
    );
}

// --- linked tables -----------------------------------------------------------------------------------------------

#[tokio::test]
async fn linked_tables_are_imported_parents_first() {
    // alphabetical order would be wrong: a -> b -> c
    let (db, fixture) = several(&["a", "b", "c", "d"]).await;
    link(db.pool(), "a", "b", "").await;
    link(db.pool(), "b", "c", "").await;
    let mut fixture = fixture;
    fixture
        .file("a.jsonl", simple_rows(&[(1, 2)]))
        .file("b.jsonl", simple_rows(&[(2, 3)]))
        .file("c.jsonl", simple_rows(&[(3, 0)]));
    let report = run_import(db.pool(), &fixture.options()).await.unwrap();
    let order: Vec<&str> = report.tables.iter().map(|t| t.table.as_str()).collect();
    assert_eq!(order, ["content.c", "content.b", "content.a", "content.d"]);
}

#[tokio::test]
async fn a_cycle_of_foreign_keys_is_an_error() {
    let (db, fixture) = several(&["a", "b", "c", "d"]).await;
    link(db.pool(), "a", "b", "").await;
    link(db.pool(), "b", "c", "").await;
    link(db.pool(), "c", "a", "").await;
    match run_import(db.pool(), &fixture.options()).await {
        Err(ImportError::DependencyCycle(tables)) => {
            assert_eq!(tables, ["content.a", "content.b", "content.c"]);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(count(db.pool(), "content.d").await, 0);
}

#[tokio::test]
async fn a_table_may_refer_to_itself() {
    for action in ["", "ON DELETE RESTRICT", "ON DELETE CASCADE"] {
        let (db, mut fixture) = several(&["a"]).await;
        link(db.pool(), "a", "a", action).await;
        fixture.file("a.jsonl", simple_rows(&[(1, 2), (2, 3), (3, 1), (4, 4)]));
        run_import(db.pool(), &fixture.options()).await.unwrap();
        // the ring 1-2-3 leaves as a whole, 4 turns to the new row 5
        fixture.file("a.jsonl", simple_rows(&[(4, 5), (5, 4)]));
        run_import(db.pool(), &fixture.options()).await.unwrap();
        assert_eq!(rows_of(db.pool(), "a").await, ["4=5", "5=4"], "{action}");
        // a row that stays refers to one that leaves: the source itself is broken
        fixture.file("a.jsonl", simple_rows(&[(4, 5)]));
        let result = run_import(db.pool(), &fixture.options()).await;
        assert!(
            matches!(&result, Err(ImportError::BlockedDelete { keys, .. }) if *keys == ["5"]),
            "{action}: {result:?}"
        );
        assert_eq!(rows_of(db.pool(), "a").await, ["4=5", "5=4"], "{action}");
    }
}

#[tokio::test]
async fn a_new_build_can_remove_replace_and_redirect_linked_rows_together() {
    for action in [
        "",
        "ON DELETE RESTRICT",
        "ON DELETE CASCADE",
        "ON DELETE SET NULL",
    ] {
        let (db, mut fixture) = several(&["ware", "shop"]).await;
        link(db.pool(), "shop", "ware", action).await;
        fixture
            .file("ware.jsonl", simple_rows(&[(1, 0), (2, 0), (3, 0)]))
            .file("shop.jsonl", simple_rows(&[(10, 1), (20, 2), (30, 3)]))
            // ware 2 leaves with its shop row, shop row 30 turns from ware 3 (leaves) to ware 4 (new)
            .file_of(NEXT_BUILD, "ware.jsonl", simple_rows(&[(1, 0), (4, 0)]))
            .file_of(NEXT_BUILD, "shop.jsonl", simple_rows(&[(10, 1), (30, 4)]));
        run_import(db.pool(), &fixture.options()).await.unwrap();
        let report = run_import(db.pool(), &fixture.options_of(NEXT_BUILD))
            .await
            .unwrap_or_else(|e| panic!("{action}: {e}"));
        assert_eq!(rows_of(db.pool(), "ware").await, ["1=0", "4=0"], "{action}");
        assert_eq!(
            rows_of(db.pool(), "shop").await,
            ["10=1", "30=4"],
            "{action}"
        );
        let deleted: Vec<u64> = report.tables.iter().map(|t| t.deleted).collect();
        assert_eq!(deleted, [2, 1], "{action}");
        assert_eq!(build_info(db.pool()).await, [NEXT_BUILD]);
    }
}

/// A foreign key may name the key and further columns (`game.character` -> `content.class_start`,
/// `class_start.md` decision 6) when an update of them fails: a changed referenced value then stops the
/// import, and nothing is written.
#[tokio::test]
async fn a_foreign_key_on_the_key_and_more_columns_stops_an_import_that_changes_them() {
    for action in ["", "ON UPDATE RESTRICT"] {
        let (db, fixture) = several(&["z"]).await;
        exec(
            db.pool(),
            &format!("ALTER TABLE content.z ADD CONSTRAINT z_id_val_key UNIQUE (id, val); CREATE TABLE game.g (i integer, v integer, CONSTRAINT g_iv_fkey FOREIGN KEY (i, v) REFERENCES content.z (id, val) {action})"),
        )
        .await;
        run_import(db.pool(), &fixture.options()).await.unwrap();
        exec(db.pool(), "INSERT INTO game.g VALUES (1, 10)").await;
        match run_import(db.pool(), &fixture.options_of(NEXT_BUILD)).await {
            // NO ACTION (SQLSTATE 23503) and RESTRICT (23001) are named the same way
            Err(error) => {
                let text = error.to_string();
                let ImportError::ReferencedValueChanged {
                    table,
                    referencing,
                    constraint,
                    detail,
                } = error
                else {
                    panic!("{action}: {error:?}");
                };
                assert_eq!(table, "content.z", "{action}");
                assert_eq!(referencing, "game.g", "{action}");
                assert_eq!(constraint, "g_iv_fkey", "{action}");
                assert!(detail.contains("(1, 10)"), "{action}: {detail}");
                assert!(
                    text.contains("the new build changes a key combination that game.g still uses"),
                    "{text}"
                );
            }
            other => panic!("{action}: {other:?}"),
        }
        assert_eq!(rows_of(db.pool(), "z").await, ["1=10"], "{action}");
        assert_eq!(build_info(db.pool()).await, [BUILD], "{action}");
        // without the reference the same import goes through
        exec(db.pool(), "DELETE FROM game.g").await;
        run_import(db.pool(), &fixture.options_of(NEXT_BUILD))
            .await
            .unwrap();
        assert_eq!(rows_of(db.pool(), "z").await, ["1=11"], "{action}");
    }
}

#[tokio::test]
async fn a_source_row_that_refers_to_a_missing_row_is_named() {
    let (db, mut fixture) = several(&["ware", "shop"]).await;
    link(db.pool(), "shop", "ware", "").await;
    fixture.file("shop.jsonl", simple_rows(&[(10, 77)]));
    match run_import(db.pool(), &fixture.options()).await {
        Err(ImportError::MissingReference {
            table,
            constraint,
            detail,
        }) => {
            assert_eq!(table, "content.shop");
            assert_eq!(constraint, "shop_val_fkey");
            assert!(detail.contains("77"), "{detail}");
        }
        other => panic!("{other:?}"),
    }
    // linked tables succeed or fail together
    assert_eq!(count(db.pool(), "content.ware").await, 0);
}

// --- builds and partial failure -----------------------------------------------------------------------------------------

#[tokio::test]
async fn another_build_over_an_existing_one_replaces_rows_and_identity() {
    let (db, fixture) = several(&["a", "b"]).await;
    run_import(db.pool(), &fixture.options()).await.unwrap();
    assert_eq!(build_info(db.pool()).await, [BUILD]);
    let report = run_import(db.pool(), &fixture.options_of(NEXT_BUILD))
        .await
        .unwrap();
    assert!(report.build_info_updated);
    assert_eq!(rows_of(db.pool(), "a").await, ["1=11"]);
    assert_eq!(
        meta(db.pool()).await,
        ["content.a 2027-01-15 1", "content.b 2027-01-15 1"]
    );
    assert_eq!(build_info(db.pool()).await, [NEXT_BUILD]);
}

#[tokio::test]
async fn a_failure_in_the_third_of_five_tables_keeps_the_first_two_and_the_old_identity() {
    let (db, mut fixture) = several(&["a", "b", "c", "d", "e"]).await;
    run_import(db.pool(), &fixture.options()).await.unwrap();
    fixture.file_of(NEXT_BUILD, "c.jsonl", "{\"Id\":1,\"Val\":\"x\"}\n");
    let e = run_import(db.pool(), &fixture.options_of(NEXT_BUILD))
        .await
        .unwrap_err();
    assert!(
        matches!(e, ImportError::Row { ref file, .. } if file == "c.jsonl"),
        "{e:?}"
    );
    // tables before the failure are committed and say so, the failed one and the rest are untouched
    for (table, row) in [
        ("a", "1=11"),
        ("b", "1=11"),
        ("c", "1=10"),
        ("d", "1=10"),
        ("e", "1=10"),
    ] {
        assert_eq!(rows_of(db.pool(), table).await, [row], "{table}");
    }
    assert_eq!(
        meta(db.pool()).await,
        [
            "content.a 2027-01-15 1",
            "content.b 2027-01-15 1",
            "content.c 2026-12-04 1",
            "content.d 2026-12-04 1",
            "content.e 2026-12-04 1"
        ]
    );
    assert_eq!(build_info(db.pool()).await, [BUILD]);

    // the same command finishes the work after the source is repaired
    fixture.file_of(NEXT_BUILD, "c.jsonl", simple_rows(&[(1, 11)]));
    let report = run_import(db.pool(), &fixture.options_of(NEXT_BUILD))
        .await
        .unwrap();
    let updated: Vec<u64> = report.tables.iter().map(|t| t.updated).collect();
    assert_eq!(updated, [0, 0, 1, 1, 1]);
    assert_eq!(build_info(db.pool()).await, [NEXT_BUILD]);
}

#[tokio::test]
async fn a_failure_within_linked_tables_undoes_all_of_them() {
    let (db, mut fixture) = several(&["a", "b", "c"]).await;
    // b -> c, so the group is c, b; a is on its own and comes first
    link(db.pool(), "b", "c", "").await;
    fixture.file("b.jsonl", simple_rows(&[(1, 1)])).file_of(
        NEXT_BUILD,
        "b.jsonl",
        "{\"Id\":1,\"Val\":\"x\"}\n",
    );
    run_import(db.pool(), &fixture.options()).await.unwrap();
    run_import(db.pool(), &fixture.options_of(NEXT_BUILD))
        .await
        .unwrap_err();
    assert_eq!(rows_of(db.pool(), "a").await, ["1=11"]);
    assert_eq!(rows_of(db.pool(), "c").await, ["1=10"]);
    assert_eq!(
        meta(db.pool()).await,
        [
            "content.a 2027-01-15 1",
            "content.b 2026-12-04 1",
            "content.c 2026-12-04 1"
        ]
    );
}

/// `first_build` (K265): the snapshot of an earlier build has no rows for a table whose sources come with a
/// later client build, so a complete import of it empties the table and records 0 rows (the server then
/// finds the table imported for that build); from its first build on it is synchronized as usual.
#[tokio::test]
async fn a_table_of_a_later_build_is_empty_in_an_earlier_one() {
    let db = TestDb::pooled().await;
    let mut fixture = Fixture::new();
    for table in ["a", "b"] {
        exec(db.pool(), &simple_table(table)).await;
    }
    let later = simple_mapping("b").replace(
        "key = [\"id\"]",
        &format!("key = [\"id\"]\nfirst_build = \"{NEXT_BUILD}\""),
    );
    fixture
        .mapping("a", &simple_mapping("a"))
        .mapping("b", &later)
        .file("a.jsonl", simple_rows(&[(1, 10)]))
        .file_of(NEXT_BUILD, "a.jsonl", simple_rows(&[(1, 11)]))
        .file_of(NEXT_BUILD, "b.jsonl", simple_rows(&[(1, 11)]));
    exec(db.pool(), "INSERT INTO content.b (id, val) VALUES (5, 50)").await;

    let report = run_import(db.pool(), &fixture.options()).await.unwrap();
    assert!(report.build_info_updated);
    let b = report
        .tables
        .iter()
        .find(|t| t.table == "content.b")
        .unwrap();
    assert_eq!((report.tables.len(), b.db_rows, b.deleted), (2, 0, 1));
    assert_eq!(rows_of(db.pool(), "a").await, ["1=10"]);
    assert!(rows_of(db.pool(), "b").await.is_empty());
    assert_eq!(
        meta(db.pool()).await,
        [
            format!("content.a {BUILD} 1"),
            format!("content.b {BUILD} 0")
        ]
    );
    // the report compares a and expects b empty, imported for this build
    let parity = run_report(db.pool(), &fixture.options()).await.unwrap();
    assert!(parity.is_parity(), "{parity}");
    assert_eq!(parity.tables.len(), 1);
    assert_eq!(
        parity.later_builds,
        [LaterTable {
            table: "content.b".to_owned(),
            first_build: NEXT_BUILD.to_owned(),
            db_rows: 0,
            imported_build: Some(BUILD.to_owned()),
        }]
    );
    exec(db.pool(), "INSERT INTO content.b (id, val) VALUES (6, 60)").await;
    assert!(
        !run_report(db.pool(), &fixture.options())
            .await
            .unwrap()
            .is_parity()
    );

    let mut options = fixture.options();
    options.only = Some("b".to_owned());
    let result = run_import(db.pool(), &options).await;
    assert!(
        matches!(&result, Err(ImportError::NotInBuild { table, first_build, .. }) if table == "content.b" && first_build == NEXT_BUILD),
        "{result:?}"
    );

    run_import(db.pool(), &fixture.options_of(NEXT_BUILD))
        .await
        .unwrap();
    assert_eq!(rows_of(db.pool(), "b").await, ["1=11"]);
    assert_eq!(build_info(db.pool()).await, [NEXT_BUILD]);
}

#[tokio::test]
async fn only_imports_one_table_and_never_claims_the_build() {
    let (db, fixture) = several(&["a", "b"]).await;
    for name in ["b", "content.b"] {
        let mut options = fixture.options();
        options.only = Some(name.to_owned());
        let report = run_import(db.pool(), &options).await.unwrap();
        assert_eq!(report.tables.len(), 1);
        assert!(!report.build_info_updated);
    }
    assert_eq!(meta(db.pool()).await, ["content.b 2026-12-04 1"]);
    assert_eq!(count(db.pool(), "content.a").await, 0);
    assert!(build_info(db.pool()).await.is_empty());

    let mut options = fixture.options();
    for unknown in ["nope", "game.b", "build_info"] {
        options.only = Some(unknown.to_owned());
        let result = run_import(db.pool(), &options).await;
        assert!(
            matches!(&result, Err(ImportError::UnknownTable(t)) if t == unknown),
            "{result:?}"
        );
    }

    // also when it is the only table there is: the run did not claim to be complete
    fs::remove_file(fixture.mapping_dir().join("a.toml")).unwrap();
    options.only = Some("b".to_owned());
    run_import(db.pool(), &options).await.unwrap();
    assert!(build_info(db.pool()).await.is_empty());
}

#[tokio::test]
async fn only_a_parent_is_blocked_by_rows_of_its_children() {
    let (db, mut fixture) = several(&["ware", "shop"]).await;
    link(db.pool(), "shop", "ware", "ON DELETE CASCADE").await;
    fixture.file("shop.jsonl", simple_rows(&[(10, 1)]));
    run_import(db.pool(), &fixture.options()).await.unwrap();
    fixture.file("ware.jsonl", simple_rows(&[(2, 0)]));
    let mut options = fixture.options();
    options.only = Some("ware".to_owned());
    match run_import(db.pool(), &options).await {
        Err(ImportError::BlockedDelete { referenced_by, .. }) => {
            assert_eq!(referenced_by, ["content.shop (shop_val_fkey)"]);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(count(db.pool(), "content.shop").await, 1);
}

// --- integrity ------------------------------------------------------------------------------------------------------------

#[tokio::test]
async fn a_changed_or_foreign_snapshot_is_refused_before_any_change() {
    let (db, fixture) = several(&["a", "b"]).await;
    let snapshot = fixture.builds_dir().join(BUILD);
    let refused = async |what: &str| {
        let result = run_import(db.pool(), &fixture.options()).await;
        assert!(
            matches!(&result, Err(ImportError::Manifest(m)) if m.contains(what)),
            "{what}: {result:?}"
        );
        // `a` comes first and is fine
        assert_eq!(count(db.pool(), "content.a").await, 0, "{what}");
    };

    let original = fs::read(snapshot.join("b.jsonl")).unwrap();
    fs::write(snapshot.join("b.jsonl"), simple_rows(&[(1, 12)])).unwrap();
    refused("b.jsonl").await;
    fs::write(snapshot.join("b.jsonl"), original).unwrap();

    fs::write(snapshot.join("c.jsonl"), "{}\n").unwrap();
    refused("c.jsonl").await;
    fs::remove_file(snapshot.join("c.jsonl")).unwrap();

    let manifest = fs::read_to_string(snapshot.join("manifest.toml")).unwrap();
    fs::write(
        snapshot.join("manifest.toml"),
        manifest.replace(BUILD, NEXT_BUILD),
    )
    .unwrap();
    refused(NEXT_BUILD).await;
    fs::write(snapshot.join("manifest.toml"), manifest).unwrap();

    run_import(db.pool(), &fixture.options()).await.unwrap();
}

// --- two imports at the same time --------------------------------------------------------------------------------------------

#[tokio::test]
async fn an_import_waits_for_another_one() {
    let (db, fixture) = several(&["a"]).await;
    let mut other = db.pool().acquire().await.unwrap();
    sqlx::query("SELECT pg_advisory_lock($1)")
        .bind(IMPORT_LOCK_KEY)
        .execute(&mut *other)
        .await
        .unwrap();
    let (pool, options) = (db.pool().clone(), fixture.options());
    let import = tokio::spawn(async move { run_import(&pool, &options).await });
    wait_until_blocked(db.pool()).await;
    assert!(!import.is_finished());
    assert_eq!(count(db.pool(), "content.a").await, 0);
    sqlx::query("SELECT pg_advisory_unlock($1)")
        .bind(IMPORT_LOCK_KEY)
        .execute(&mut *other)
        .await
        .unwrap();
    import.await.unwrap().unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn imports_of_two_builds_at_the_same_time_do_not_mix() {
    let (db, fixture) = several(&["a", "b", "c"]).await;
    let mut tasks = Vec::new();
    for i in 0..6 {
        let pool = db.pool().clone();
        let options = fixture.options_of(if i % 2 == 0 { BUILD } else { NEXT_BUILD });
        tasks.push(tokio::spawn(
            async move { run_import(&pool, &options).await },
        ));
    }
    for task in tasks {
        task.await.unwrap().unwrap();
    }
    let value = if build_info(db.pool()).await == [BUILD] {
        "1=10"
    } else {
        "1=11"
    };
    for table in ["a", "b", "c"] {
        assert_eq!(rows_of(db.pool(), table).await, [value]);
    }
    let builds = texts(
        db.pool(),
        "SELECT DISTINCT client_build FROM content.import_meta",
    )
    .await;
    assert_eq!(builds, build_info(db.pool()).await);
}

#[tokio::test]
async fn the_lock_is_free_after_a_failed_import() {
    let (db, mut fixture) = several(&["a"]).await;
    fixture.file("a.jsonl", "");
    run_import(db.pool(), &fixture.options()).await.unwrap_err();
    let free: bool = sqlx::query_scalar("SELECT pg_try_advisory_lock($1)")
        .bind(IMPORT_LOCK_KEY)
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert!(free);
}

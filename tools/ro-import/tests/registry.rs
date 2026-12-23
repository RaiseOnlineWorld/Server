//! Registry tables and `id_map` columns in a whole import run (`_format.md` sections 1 and 5).
//! Every test has its own database (`RO_TEST_DB_URL` is mandatory).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]

mod common;

use common::{Fixture, count, exec, texts};
use ro_db::PgPool;
use ro_db::test_support::TestDb;
use ro_import::registry::{BoxFuture, RegistryStep, RegistrySteps, StepContext};
use ro_import::{ImportError, run_import, run_report};

const THING_MAP: &str = r#"target = "content.thing_map"
kind = "registry"
status = "verified"
basis = "test"
origin = "none"

[[column]]
target = "thing_id"
ty = "integer"

[[column]]
target = "thing_path"
ty = "text"
"#;

const THING: &str = r#"target = "content.thing"
kind = "imported"
status = "verified"
basis = "test"
key = ["thing_id"]

[[source]]
file = "thing.jsonl"
table = "THING"

[[column]]
target = "thing_id"
source = "Path"
ty = "integer"
id_map = "content.thing_map"

[[column]]
target = "previous_thing_id"
source = "Previous"
ty = "integer"
nullable = true
id_map = "content.thing_map"
"#;

const SCHEMA: &str = "
CREATE TABLE content.thing_map (thing_id integer PRIMARY KEY, thing_path text NOT NULL UNIQUE);
CREATE TABLE content.thing (
    thing_id integer PRIMARY KEY REFERENCES content.thing_map ON DELETE RESTRICT,
    previous_thing_id integer REFERENCES content.thing_map ON DELETE RESTRICT
);";

const ROWS: &str = "{\"Path\":\"/Game/B.B\",\"Previous\":\"/Game/A.A\"}\n{\"Path\":\"/Game/A.A\",\"Previous\":null}\n";

/// Numbers the paths of the test the way a registry step would; never deletes.
fn fill_thing_map(context: StepContext<'_>) -> BoxFuture<'_, Result<(), ImportError>> {
    Box::pin(async move {
        sqlx::query(
            "INSERT INTO content.thing_map VALUES (1, '/Game/A.A'), (2, '/Game/B.B') ON CONFLICT DO NOTHING",
        )
        .execute(&mut *context.conn)
        .await?;
        Ok(())
    })
}

/// Writes a row and fails: nothing of it may stay.
fn failing_step(context: StepContext<'_>) -> BoxFuture<'_, Result<(), ImportError>> {
    Box::pin(async move {
        sqlx::query("INSERT INTO content.thing_map VALUES (1, '/Game/A.A')")
            .execute(&mut *context.conn)
            .await?;
        Err(ImportError::Internal("the test step fails".to_owned()))
    })
}

fn step(run: ro_import::registry::StepFn) -> RegistrySteps {
    RegistrySteps::default().with(RegistryStep {
        table: "content.thing_map",
        id_column: "thing_id",
        lookup_column: "thing_path",
        inputs: &[],
        run,
    })
}

async fn thing_db() -> (TestDb, Fixture) {
    let db = TestDb::pooled().await;
    exec(db.pool(), SCHEMA).await;
    let mut fixture = Fixture::new();
    fixture
        .mapping("thing_map", THING_MAP)
        .mapping("thing", THING)
        .file("thing.jsonl", ROWS);
    (db, fixture)
}

async fn things(pool: &PgPool) -> Vec<String> {
    texts(
        pool,
        "SELECT thing_id || ' ' || coalesce(previous_thing_id::text, 'null') FROM content.thing ORDER BY thing_id",
    )
    .await
}

#[tokio::test]
async fn the_step_runs_first_and_id_map_stores_the_registry_id() {
    let (db, fixture) = thing_db().await;
    // a registry row no source uses: the import never deletes from a registry
    exec(
        db.pool(),
        "INSERT INTO content.thing_map VALUES (9, '/Game/Gone.Gone')",
    )
    .await;
    let mut options = fixture.options();
    options.registries = step(fill_thing_map);

    let report = run_import(db.pool(), &options).await.unwrap();
    let tables: Vec<&str> = report.tables.iter().map(|t| t.table.as_str()).collect();
    assert_eq!(tables, ["content.thing"]);
    assert_eq!(things(db.pool()).await, ["1 null", "2 1"]);
    assert_eq!(count(db.pool(), "content.thing_map").await, 3);

    // again: nothing changes, the registry keeps all its rows
    let again = run_import(db.pool(), &options).await.unwrap();
    assert_eq!(
        (
            again.tables[0].inserted,
            again.tables[0].updated,
            again.tables[0].deleted
        ),
        (0, 0, 0)
    );
    assert_eq!(count(db.pool(), "content.thing_map").await, 3);
    // the report resolves the same way and never runs the step
    let parity = run_report(db.pool(), &options).await.unwrap();
    assert!(parity.is_parity(), "{parity}");
}

#[tokio::test]
async fn a_failing_step_stops_the_import_and_keeps_nothing() {
    let (db, fixture) = thing_db().await;
    let mut options = fixture.options();
    options.registries = step(failing_step);
    match run_import(db.pool(), &options).await {
        Err(ImportError::Internal(msg)) => assert_eq!(msg, "the test step fails"),
        other => panic!("{other:?}"),
    }
    assert_eq!(count(db.pool(), "content.thing_map").await, 0);
    assert_eq!(count(db.pool(), "content.thing").await, 0);
}

#[tokio::test]
async fn a_value_the_registry_does_not_have_is_a_row_error() {
    let (db, fixture) = thing_db().await;
    let mut options = fixture.options();
    options.registries = step(fill_thing_map);
    let mut fixture = fixture;
    fixture.file(
        "thing.jsonl",
        "{\"Path\":\"/Game/C.C\",\"Previous\":null}\n",
    );
    match run_import(db.pool(), &options).await {
        Err(ImportError::Row { path, msg, .. }) => {
            assert_eq!(path, "Path");
            assert!(
                msg.contains("/Game/C.C") && msg.contains("content.thing_map"),
                "{msg}"
            );
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(count(db.pool(), "content.thing").await, 0);
}

#[tokio::test]
async fn a_registry_without_a_step_or_with_wrong_columns_is_refused_before_any_change() {
    let (db, fixture) = thing_db().await;

    let mut options = fixture.options();
    options.registries = RegistrySteps::default();
    match run_import(db.pool(), &options).await {
        Err(ImportError::Registry { table, problem }) => {
            assert_eq!(table, "content.thing_map");
            assert!(problem.contains("no registry step"), "{problem}");
        }
        other => panic!("{other:?}"),
    }

    // the step names a column the mapping does not have
    options.registries = RegistrySteps::default().with(RegistryStep {
        table: "content.thing_map",
        id_column: "thing_id",
        lookup_column: "asset_path",
        inputs: &[],
        run: fill_thing_map,
    });
    match run_import(db.pool(), &options).await {
        Err(ImportError::Registry { problem, .. }) => {
            assert!(problem.contains("asset_path"), "{problem}");
        }
        other => panic!("{other:?}"),
    }

    // the real lookup column is no text
    exec(
        db.pool(),
        "ALTER TABLE content.thing_map ALTER COLUMN thing_path TYPE integer USING 0",
    )
    .await;
    options.registries = step(fill_thing_map);
    match run_import(db.pool(), &options).await {
        Err(ImportError::Registry { problem, .. }) => {
            assert!(
                problem.contains("thing_path") && problem.contains("text"),
                "{problem}"
            );
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(count(db.pool(), "content.thing_map").await, 0);
    assert_eq!(count(db.pool(), "content.thing").await, 0);
}

/// Writes the paths of its input files and the repository root into the registry, after the ids.
fn record_inputs(context: StepContext<'_>) -> BoxFuture<'_, Result<(), ImportError>> {
    Box::pin(async move {
        let files: Vec<&str> = context.files.iter().map(|f| f.path.as_str()).collect();
        sqlx::query(
            "INSERT INTO content.thing_map VALUES (1, '/Game/A.A'), (2, '/Game/B.B'), (3, $1), (4, $2)",
        )
        .bind(files.join(","))
        .bind(context.repository_root.to_string_lossy().into_owned())
        .execute(&mut *context.conn)
        .await?;
        Ok(())
    })
}

#[tokio::test]
async fn a_step_gets_its_verified_input_files_and_the_repository() {
    let (db, mut fixture) = thing_db().await;
    let mut options = fixture.options();
    options.registries = RegistrySteps::default().with(RegistryStep {
        table: "content.thing_map",
        id_column: "thing_id",
        lookup_column: "thing_path",
        inputs: &["registry/input_*.jsonl"],
        run: record_inputs,
    });

    // a declared input that the snapshot does not have stops the import before any change
    match run_import(db.pool(), &options).await {
        Err(ImportError::Manifest(msg)) => assert!(msg.contains("registry/input_*.jsonl"), "{msg}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(count(db.pool(), "content.thing_map").await, 0);

    fixture
        .file(
            "registry/input_b.jsonl",
            "{}
",
        )
        .file(
            "registry/input_a.jsonl",
            "{}
",
        );
    run_import(db.pool(), &options).await.unwrap();
    assert_eq!(
        texts(
            db.pool(),
            "SELECT thing_path FROM content.thing_map WHERE thing_id > 2 ORDER BY thing_id"
        )
        .await,
        [
            "registry/input_a.jsonl,registry/input_b.jsonl".to_owned(),
            options.repository_root.to_string_lossy().into_owned()
        ]
    );
}

//! The parity report and the command line with its exit codes: 0 parity, 1 difference, 2 error.
//! Tests with a database need `RO_TEST_DB_URL`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]

mod common;

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use common::{
    BUILD, Fixture, count, exec, simple_mapping, simple_rows, simple_table, snap_mini, texts,
};
use ro_db::test_support::TestDb;
use ro_import::extract::{ExtractContext, Extractor, ExtractorRegistry};
use ro_import::{
    ImportError, OrphanSettings, ParityReport, PendingReference, RangeOutliers,
    ReferenceViolations, SchemaProblem, run_import, run_report,
};

const NEXT_BUILD: &str = "2027-01-15";

async fn imported(rows: &[(i32, i32)]) -> (TestDb, Fixture) {
    let db = TestDb::pooled().await;
    exec(db.pool(), &simple_table("ware")).await;
    let mut fixture = Fixture::new();
    fixture
        .mapping("ware", &simple_mapping("ware"))
        .file("ware.jsonl", simple_rows(rows));
    run_import(db.pool(), &fixture.options()).await.unwrap();
    (db, fixture)
}

async fn report(db: &TestDb, fixture: &Fixture) -> ParityReport {
    run_report(db.pool(), &fixture.options()).await.unwrap()
}

#[tokio::test]
async fn after_an_import_the_report_shows_parity_and_writes_nothing() {
    let (db, fixture) = imported(&[(1, 10), (2, 20)]).await;
    let state = "SELECT xmin::text || id FROM content.ware UNION ALL SELECT xmin::text || table_name FROM content.import_meta UNION ALL SELECT xmin::text || client_build FROM content.build_info";
    let before = texts(db.pool(), state).await;
    let r = report(&db, &fixture).await;
    assert!(r.is_parity());
    let t = &r.tables[0];
    assert_eq!((t.source_rows, t.db_rows, t.diff), (2, 2, 0));
    assert_eq!(t.imported_build.as_deref(), Some(BUILD));
    assert_eq!(texts(db.pool(), state).await, before);
    assert_eq!(before.len(), 4);
}

#[tokio::test]
async fn missing_extra_and_changed_rows_are_counted_separately() {
    let (db, fixture) = imported(&[(1, 10), (2, 20), (3, 30), (4, 40)]).await;
    exec(db.pool(), "DELETE FROM content.ware WHERE id = 1; INSERT INTO content.ware VALUES (8, 8), (9, 9); UPDATE content.ware SET val = NULL WHERE id IN (2, 3)").await;
    let r = report(&db, &fixture).await;
    assert!(!r.is_parity());
    let t = &r.tables[0];
    assert_eq!((t.source_rows, t.db_rows, t.diff), (4, 5, -1));
    assert_eq!((t.missing, t.extra, t.changed), (1, 2, 2));
}

#[tokio::test]
async fn changed_content_with_equal_counts_is_a_difference() {
    let (db, fixture) = imported(&[(1, 10)]).await;
    exec(db.pool(), "UPDATE content.ware SET val = 11").await;
    let r = report(&db, &fixture).await;
    assert_eq!((r.tables[0].diff, r.tables[0].changed), (0, 1));
    assert!(!r.is_parity());
}

#[tokio::test]
async fn content_of_another_or_a_mixed_build_is_a_difference() {
    let (db, mut fixture) = imported(&[(1, 10)]).await;
    // the same rows in the next build, which was never imported
    fixture.file_of(NEXT_BUILD, "ware.jsonl", simple_rows(&[(1, 10)]));
    let next = fixture.options_of(NEXT_BUILD);
    let r = run_report(db.pool(), &next).await.unwrap();
    assert_eq!(r.tables[0].diff, 0);
    assert!(!r.is_parity());
    // one table alone does not make the build complete
    let mut only = next.clone();
    only.only = Some("ware".to_owned());
    run_import(db.pool(), &only).await.unwrap();
    let r = run_report(db.pool(), &next).await.unwrap();
    assert_eq!(r.tables[0].imported_build.as_deref(), Some(NEXT_BUILD));
    assert_eq!(r.recorded_build.as_deref(), Some(BUILD));
    assert!(!r.is_parity());
    // but the table alone is right
    assert!(run_report(db.pool(), &only).await.unwrap().is_parity());
}

#[tokio::test]
async fn a_table_that_lost_its_mapping_is_a_difference() {
    let (db, mut fixture) = imported(&[(1, 10)]).await;
    exec(db.pool(), &simple_table("thing")).await;
    fs::remove_file(fixture.mapping_dir().join("ware.toml")).unwrap();
    fixture
        .mapping("thing", &simple_mapping("thing"))
        .file("thing.jsonl", simple_rows(&[(1, 1)]));
    run_import(db.pool(), &fixture.options()).await.unwrap();
    let r = report(&db, &fixture).await;
    assert_eq!(r.without_mapping, ["content.ware"]);
    assert!(!r.is_parity());
}

// --- companion server-setting tables (K52) ---------------------------------------------------------------

/// A `server_owned` companion of `content.<parent>` (`_format.md` 1): the key of the parent and one
/// nullable setting.
fn setting_mapping(parent: &str, key: &[&str]) -> String {
    let mut text = format!(
        "target = \"content.{parent}_server_setting\"\nkind = \"server_owned\"\nstatus = \"guessed\"\nbasis = \"b\"\norigin = \"none\"\n"
    );
    for k in key {
        text.push_str(&format!(
            "\n[[column]]\ntarget = \"{k}\"\nty = \"integer\"\n"
        ));
    }
    text + "\n[[column]]\ntarget = \"extra\"\nty = \"integer\"\nnullable = true\n"
}

#[tokio::test]
async fn setting_rows_whose_imported_row_is_gone_are_listed_and_kept() {
    let (db, mut fixture) = imported(&[(1, 10), (2, 20)]).await;
    exec(
        db.pool(),
        "CREATE TABLE content.ware_server_setting (id integer PRIMARY KEY, extra integer);
         INSERT INTO content.ware_server_setting VALUES (2, 5), (9, NULL), (7, 1)",
    )
    .await;
    fixture.mapping("ware_server_setting", &setting_mapping("ware", &["id"]));
    let r = report(&db, &fixture).await;
    // operator data is no difference of the content
    assert!(r.is_parity());
    assert_eq!(
        r.orphan_settings,
        [OrphanSettings {
            table: "content.ware_server_setting".to_owned(),
            parent: "content.ware".to_owned(),
            keys: vec!["7".to_owned(), "9".to_owned()],
        }]
    );
    let text = r.to_string();
    assert!(
        text.contains("content.ware_server_setting (row of content.ware gone): 7; 9"),
        "{text}"
    );
    assert_eq!(count(db.pool(), "content.ware_server_setting").await, 3);
    // a report of another table does not look at it
    exec(db.pool(), &simple_table("thing")).await;
    fixture
        .mapping("thing", &simple_mapping("thing"))
        .file("thing.jsonl", simple_rows(&[(1, 1)]));
    let mut only = fixture.options();
    only.only = Some("thing".to_owned());
    run_import(db.pool(), &only).await.unwrap();
    assert!(
        run_report(db.pool(), &only)
            .await
            .unwrap()
            .orphan_settings
            .is_empty()
    );
}

#[tokio::test]
async fn orphans_of_a_composite_key_name_every_key_column() {
    let db = TestDb::pooled().await;
    exec(
        db.pool(),
        "CREATE TABLE content.pair (a integer, b integer, val integer, PRIMARY KEY (a, b));
         CREATE TABLE content.pair_server_setting (a integer, b integer, extra integer, PRIMARY KEY (a, b));
         INSERT INTO content.pair_server_setting VALUES (1, 2, NULL), (1, 3, NULL)",
    )
    .await;
    let mapping = simple_mapping("pair")
        .replace("key = [\"id\"]", "key = [\"a\", \"b\"]")
        .replace(
            "target = \"id\"\nsource = \"Id\"",
            "target = \"a\"\nsource = \"A\"\nty = \"integer\"\n\n[[column]]\ntarget = \"b\"\nsource = \"B\"",
        );
    let mut fixture = Fixture::new();
    fixture
        .mapping("pair", &mapping)
        .mapping("pair_server_setting", &setting_mapping("pair", &["a", "b"]))
        .file("pair.jsonl", "{\"A\":1,\"B\":2,\"Val\":0}\n");
    run_import(db.pool(), &fixture.options()).await.unwrap();
    let r = report(&db, &fixture).await;
    assert_eq!(r.orphan_settings.len(), 1);
    assert_eq!(r.orphan_settings[0].keys, ["1, 3"]);
}

#[tokio::test]
async fn a_missing_companion_table_is_a_schema_error() {
    let (db, mut fixture) = imported(&[(1, 10)]).await;
    fixture.mapping("ware_server_setting", &setting_mapping("ware", &["id"]));
    let result = run_report(db.pool(), &fixture.options()).await;
    assert!(
        matches!(
            &result,
            Err(ImportError::Schema { table, problems })
                if table == "content.ware_server_setting" && problems == &[SchemaProblem::MissingTable]
        ),
        "{result:?}"
    );
    // a companion without the key column of its parent
    exec(
        db.pool(),
        "CREATE TABLE content.ware_server_setting (other integer PRIMARY KEY, extra integer)",
    )
    .await;
    let result = run_report(db.pool(), &fixture.options()).await;
    assert!(
        matches!(
            &result,
            Err(ImportError::Schema { problems, .. })
                if problems == &[SchemaProblem::MissingColumn("id".to_owned())]
        ),
        "{result:?}"
    );
}

#[tokio::test]
async fn a_companion_key_of_another_type_is_a_schema_error() {
    let (db, mut fixture) = imported(&[(1, 10)]).await;
    exec(
        db.pool(),
        "CREATE TABLE content.ware_server_setting (id bigint PRIMARY KEY, extra integer)",
    )
    .await;
    fixture.mapping("ware_server_setting", &setting_mapping("ware", &["id"]));
    let result = run_report(db.pool(), &fixture.options()).await;
    assert!(
        matches!(
            &result,
            Err(ImportError::Schema { table, problems })
                if table == "content.ware_server_setting"
                    && problems == &[SchemaProblem::KeyTypeDiffers {
                        column: "id".to_owned(),
                        database: "bigint".to_owned(),
                        parent: "integer".to_owned(),
                    }]
        ),
        "{result:?}"
    );
}

// --- checked references (`_format.md` section 5a) -------------------------------------------------------

/// `simple_mapping("ware")` with reference blocks.
fn ware_referring(references: &[&str]) -> String {
    let mut text = simple_mapping("ware");
    for reference in references {
        text.push_str(&format!(
            "\n[[reference]]\nkind = \"checked\"\n{reference}\n"
        ));
    }
    text
}

fn violations(
    table: &str,
    reference: &str,
    count: i64,
    expected: Option<i64>,
    values: &[&str],
) -> ReferenceViolations {
    ReferenceViolations {
        table: table.to_owned(),
        reference: reference.to_owned(),
        violations: count,
        expected,
        values: values.iter().map(|v| (*v).to_owned()).collect(),
    }
}

#[tokio::test]
async fn violated_references_are_listed_and_change_neither_data_nor_parity() {
    let (db, mut fixture) = imported(&[(1, 10), (2, 20), (3, 30), (4, 0), (5, 30)]).await;
    exec(
        db.pool(),
        "CREATE TABLE content.goods (id integer PRIMARY KEY); INSERT INTO content.goods VALUES (10)",
    )
    .await;
    fixture.mapping(
        "ware",
        &ware_referring(&[
            "from = \"val\"\nto = \"content.goods(id)\"\nnone_value = 0\nexpected_violations = 3",
        ]),
    );
    let state = "SELECT xmin::text || id FROM content.goods UNION ALL SELECT xmin::text || id FROM content.ware";
    let before = texts(db.pool(), state).await;
    let r = report(&db, &fixture).await;
    assert!(r.is_parity());
    assert_eq!(
        r.references,
        [violations(
            "content.ware",
            "val -> content.goods(id), none = 0",
            3,
            Some(3),
            &["20", "30"]
        )]
    );
    assert!(r.references[0].matches_expectation());
    let text = r.to_string();
    assert!(
        text.contains("checked references violated:\n  content.ware: val -> content.goods(id), none = 0: 3 row(s), expected 3: 20, 30\n"),
        "{text}"
    );
    assert_eq!(texts(db.pool(), state).await, before);

    // a count that differs from the documented one is flagged, still without a difference
    fixture.mapping(
        "ware",
        &ware_referring(&[
            "from = \"val\"\nto = \"content.goods(id)\"\nnone_value = 0\nexpected_violations = 2",
        ]),
    );
    let r = report(&db, &fixture).await;
    assert!(r.is_parity());
    assert!(!r.references[0].matches_expectation());
    let text = r.to_string();
    assert!(
        text.contains("content.ware: val -> content.goods(id), none = 0: 3 row(s), expected 2  MISMATCH: 20, 30"),
        "{text}"
    );

    // a reference that holds is counted but not listed; an expectation of violations that are gone is
    exec(db.pool(), "INSERT INTO content.goods VALUES (20), (30)").await;
    let r = report(&db, &fixture).await;
    assert_eq!(
        r.references,
        [violations(
            "content.ware",
            "val -> content.goods(id), none = 0",
            0,
            Some(2),
            &[]
        )]
    );
    assert!(
        r.to_string().contains(
            "content.ware: val -> content.goods(id), none = 0: 0 row(s), expected 2  MISMATCH"
        ),
        "{r}"
    );
    fixture.mapping(
        "ware",
        &ware_referring(&["from = \"val\"\nto = \"content.goods(id)\"\nnone_value = 0"]),
    );
    let r = report(&db, &fixture).await;
    assert_eq!(r.references[0].violations, 0);
    assert!(!r.to_string().contains("checked references"), "{r}");
}

#[tokio::test]
async fn conditions_several_targets_and_composite_columns() {
    let (db, mut fixture) = imported(&[(1, 10), (2, 20), (3, 30), (4, 40)]).await;
    exec(
        db.pool(),
        "CREATE TABLE content.goods (id integer PRIMARY KEY); INSERT INTO content.goods VALUES (10);
         CREATE TABLE content.goods_extra (id bigint PRIMARY KEY); INSERT INTO content.goods_extra VALUES (20);
         CREATE TABLE content.pair (a smallint, b integer, PRIMARY KEY (a, b)); INSERT INTO content.pair VALUES (1, 10), (3, 31)",
    )
    .await;
    fixture.mapping(
        "ware",
        &ware_referring(&[
            "from = \"val\"\nto = [\"content.goods(id)\", \"content.goods_extra(id)\"]",
            "from = \"val\"\nto = [\"content.goods(id)\", \"content.goods_extra(id)\"]\nwhen = { column = \"id\", equals = 3 }\nexpected_violations = 1",
            "from = [\"id\", \"val\"]\nto = \"content.pair(a, b)\"\nexpected_violations = 3",
        ]),
    );
    let r = report(&db, &fixture).await;
    assert_eq!(
        r.references,
        [
            violations(
                "content.ware",
                "val -> content.goods(id) | content.goods_extra(id)",
                2,
                None,
                &["30", "40"]
            ),
            violations(
                "content.ware",
                "val -> content.goods(id) | content.goods_extra(id) when id = 3",
                1,
                Some(1),
                &["30"]
            ),
            violations(
                "content.ware",
                "(id, val) -> content.pair(a, b)",
                3,
                Some(3),
                &["2, 20", "3, 30", "4, 40"]
            ),
        ]
    );
}

#[tokio::test]
async fn a_reference_to_a_table_that_does_not_exist_yet_is_pending() {
    let (db, mut fixture) = imported(&[(1, 10)]).await;
    exec(
        db.pool(),
        "CREATE TABLE content.goods (id integer PRIMARY KEY)",
    )
    .await;
    fixture.mapping(
        "ware",
        &ware_referring(&[
            "from = \"val\"\nto = \"content.later(id)\"",
            "from = \"val\"\nto = [\"content.goods(id)\", \"content.later(id)\", \"game.later_too(id)\"]",
        ]),
    );
    let r = report(&db, &fixture).await;
    assert!(r.is_parity());
    assert!(r.references.is_empty(), "{r:?}");
    assert_eq!(
        r.pending_references,
        [
            PendingReference {
                table: "content.ware".to_owned(),
                reference: "val -> content.later(id)".to_owned(),
                missing: vec!["content.later".to_owned()],
            },
            PendingReference {
                table: "content.ware".to_owned(),
                reference: "val -> content.goods(id) | content.later(id) | game.later_too(id)"
                    .to_owned(),
                missing: vec!["content.later".to_owned(), "game.later_too".to_owned()],
            },
        ]
    );
    let text = r.to_string();
    assert!(
        text.contains("checked references pending (a table does not exist yet):\n  content.ware: val -> content.later(id): content.later missing\n"),
        "{text}"
    );
}

#[tokio::test]
async fn missing_columns_and_other_types_of_existing_tables_are_schema_errors() {
    let (db, mut fixture) = imported(&[(1, 10)]).await;
    exec(
        db.pool(),
        "CREATE TABLE content.goods (id text PRIMARY KEY); CREATE TABLE content.plan (ware_id integer)",
    )
    .await;
    let cases: [(&str, &str, SchemaProblem); 2] = [
        (
            "from = \"val\"
to = \"content.goods(code)\"",
            "content.goods",
            SchemaProblem::MissingColumn("code".to_owned()),
        ),
        (
            "from = \"val\"
to = \"content.goods(id)\"",
            "content.ware",
            SchemaProblem::ReferenceTypeDiffers {
                column: "val".to_owned(),
                database: "integer".to_owned(),
                target: "content.goods.id".to_owned(),
                target_type: "text".to_owned(),
            },
        ),
    ];
    for (reference, table, problem) in cases {
        fixture.mapping("ware", &ware_referring(&[reference]));
        let result = run_report(db.pool(), &fixture.options()).await;
        assert!(
            matches!(
                &result,
                Err(ImportError::Schema { table: t, problems })
                    if t == table && problems == std::slice::from_ref(&problem)
            ),
            "{reference}: {result:?}"
        );
    }
    // the table of a mapping that is not imported lacks the condition column
    fixture.mapping("ware", &simple_mapping("ware")).mapping(
        "plan",
        "target = \"content.plan\"
kind = \"schema_only\"
status = \"guessed\"
basis = \"b\"
origin = \"none\"

[[column]]
target = \"ware_id\"
ty = \"integer\"

[[column]]
target = \"kind\"
ty = \"integer\"

[[reference]]
from = \"ware_id\"
to = \"content.ware(id)\"
kind = \"checked\"
when = { column = \"kind\", equals = 1 }
",
    );
    let result = run_report(db.pool(), &fixture.options()).await;
    assert!(
        matches!(
            &result,
            Err(ImportError::Schema { table, problems })
                if table == "content.plan" && problems == &[SchemaProblem::MissingColumn("kind".to_owned())]
        ),
        "{result:?}"
    );
}

#[tokio::test]
async fn references_of_other_kinds_are_checked_by_a_complete_report_only() {
    let (db, mut fixture) = imported(&[(1, 10)]).await;
    let plan = "target = \"content.plan\"\nkind = \"schema_only\"\nstatus = \"guessed\"\nbasis = \"b\"\norigin = \"none\"\n\n[[column]]\ntarget = \"ware_id\"\nty = \"integer\"\n\n[[reference]]\nfrom = \"ware_id\"\nto = \"content.ware(id)\"\nkind = \"checked\"\n";
    fixture.mapping("plan", plan);
    // its own table does not exist yet either
    let r = report(&db, &fixture).await;
    assert_eq!(
        r.pending_references,
        [PendingReference {
            table: "content.plan".to_owned(),
            reference: "ware_id -> content.ware(id)".to_owned(),
            missing: vec!["content.plan".to_owned()],
        }]
    );
    exec(
        db.pool(),
        "CREATE TABLE content.plan (ware_id integer); INSERT INTO content.plan VALUES (1), (99), (NULL)",
    )
    .await;
    let r = report(&db, &fixture).await;
    assert_eq!(
        r.references,
        [violations(
            "content.plan",
            "ware_id -> content.ware(id)",
            1,
            None,
            &["99"]
        )]
    );
    let mut only = fixture.options();
    only.only = Some("ware".to_owned());
    let r = run_report(db.pool(), &only).await.unwrap();
    assert!(r.references.is_empty() && r.pending_references.is_empty());
}

#[tokio::test]
async fn long_lists_of_keys_and_values_are_cut() {
    let rows: Vec<(i32, i32)> = (1..=25).map(|i| (i, 100 + i)).collect();
    let (db, mut fixture) = imported(&rows).await;
    exec(
        db.pool(),
        "CREATE TABLE content.goods (id integer PRIMARY KEY);
         CREATE TABLE content.ware_server_setting (id integer PRIMARY KEY, extra integer);
         INSERT INTO content.ware_server_setting SELECT 1000 + n, NULL FROM generate_series(1, 23) AS n",
    )
    .await;
    fixture
        .mapping(
            "ware",
            &ware_referring(&["from = \"val\"\nto = \"content.goods(id)\""]),
        )
        .mapping("ware_server_setting", &setting_mapping("ware", &["id"]));
    let r = report(&db, &fixture).await;
    // the report itself keeps everything
    assert_eq!(r.references[0].values.len(), 25);
    assert_eq!(r.orphan_settings[0].keys.len(), 23);
    let text = r.to_string();
    let values: Vec<String> = (101..=120).map(|v| v.to_string()).collect();
    assert!(
        text.contains(&format!("25 row(s): {} and 5 more\n", values.join(", "))),
        "{text}"
    );
    let keys: Vec<String> = (1001..=1020).map(|v| v.to_string()).collect();
    assert!(
        text.contains(&format!("gone): {} and 3 more\n", keys.join("; "))),
        "{text}"
    );
}

fn one_row(ctx: &mut ExtractContext<'_>) -> Result<(), ImportError> {
    ctx.drop_path("Look", "client-only appearance");
    for file in ctx.files() {
        ctx.for_each_line(&file, &mut |ctx, row| {
            let fields = vec![
                ("Id", row.field("Id")?.scalar()?),
                ("Val", row.field("Val")?.scalar()?),
            ];
            ctx.emit(row.place(), fields)
        })?;
    }
    Ok(())
}

#[tokio::test]
async fn the_report_lists_collapsed_rows_null_columns_dropped_paths_and_schema_only_tables() {
    let db = TestDb::pooled().await;
    exec(
        db.pool(),
        "CREATE TABLE content.ware (id integer PRIMARY KEY, val integer, max_hp integer)",
    )
    .await;
    let mapping = simple_mapping("ware")
        .replace(
            "key = [\"id\"]",
            "key = [\"id\"]\nduplicates = \"collapse_identical\"",
        )
        .replace(
            "table = \"X\"",
            "table = \"X\"\nextractor = \"test_one_row\"",
        )
        + "\n[[column]]\ntarget = \"max_hp\"\nnull_reason = \"observed later\"\nnullable = true\nty = \"integer\"\n";
    let row = "{\"Id\":1,\"Val\":2,\"Look\":{\"Mesh\":\"m\"}}\n";
    let mut fixture = Fixture::new();
    fixture
        .mapping("ware", &mapping)
        .mapping("plan", "target = \"content.plan\"\nkind = \"schema_only\"\nstatus = \"guessed\"\nbasis = \"b\"\norigin = \"none\"\n\n[[column]]\ntarget = \"id\"\nty = \"integer\"\n")
        .file("ware.jsonl", row.repeat(3));
    let mut options = fixture.options();
    options.registry = ExtractorRegistry::builtin().with(Extractor {
        name: "test_one_row",
        params: &[],
        run: one_row,
    });
    run_import(db.pool(), &options).await.unwrap();
    let r = run_report(db.pool(), &options).await.unwrap();
    assert!(r.is_parity());
    assert_eq!(
        (r.tables[0].source_rows, r.tables[0].collapsed_rows),
        (1, 2)
    );
    assert_eq!(r.schema_only, ["content.plan"]);
    let text = r.to_string();
    for expected in [
        "content.ware",
        "content.plan",
        "max_hp",
        "observed later",
        "test_one_row",
        "Look",
        "client-only appearance",
    ] {
        assert!(text.contains(expected), "{expected} is missing in:\n{text}");
    }
}

// --- command line ---------------------------------------------------------------------------------------

struct Cli {
    dir: tempfile::TempDir,
}

impl Cli {
    /// Runs in an empty directory, so no `.env` of the repository is found.
    fn new() -> Self {
        Self {
            dir: tempfile::tempdir().unwrap(),
        }
    }

    fn run(&self, args: &[&str], db_url: Option<&str>) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ro-import"));
        command
            .args(args)
            .current_dir(self.dir.path())
            .env_remove("RO_DB_URL");
        if let Some(url) = db_url {
            command.env("RO_DB_URL", url);
        }
        command.output().unwrap()
    }
}

fn code(output: &Output) -> i32 {
    output.status.code().unwrap()
}

fn all_text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn path(p: &Path) -> &str {
    p.to_str().unwrap()
}

#[tokio::test]
async fn the_command_line_imports_and_reports_with_exit_codes() {
    let (options, schema) = snap_mini();
    let db = TestDb::pooled().await;
    exec(db.pool(), &schema).await;
    let cli = Cli::new();
    let common = |command: &'static str| {
        vec![
            command,
            "--build",
            BUILD,
            "--builds-dir",
            path(&options.builds_dir),
            "--mapping-dir",
            path(&options.mapping_dir),
        ]
    };
    // before the import: a difference
    let before = cli.run(&common("report"), Some(db.url()));
    assert_eq!(code(&before), 1, "{}", all_text(&before));

    // the URL as an argument
    let mut with_db = common("import");
    with_db.extend(["--db", db.url()]);
    let import = cli.run(&with_db, None);
    assert_eq!(code(&import), 0, "{}", all_text(&import));
    assert_eq!(count(db.pool(), "content.rank_row").await, 3);

    // the URL from a .env file
    fs::write(
        cli.dir.path().join(".env"),
        format!("RO_DB_URL={}\n", db.url()),
    )
    .unwrap();
    let parity = cli.run(&common("report"), None);
    assert_eq!(code(&parity), 0, "{}", all_text(&parity));
    assert!(all_text(&parity).contains("content.zone_perk"));

    let mut only = common("import");
    only.extend(["--only", "nope"]);
    let failed = cli.run(&only, Some(db.url()));
    assert_eq!(code(&failed), 2, "{}", all_text(&failed));

    for output in [before, import, parity, failed] {
        let text = all_text(&output);
        assert!(!text.contains("postgres://") && !text.contains(db.url()));
    }
}

#[test]
fn the_command_line_never_prints_the_database_url() {
    let (options, _) = snap_mini();
    let cli = Cli::new();
    let args = [
        "import",
        "--build",
        BUILD,
        "--builds-dir",
        path(&options.builds_dir),
        "--mapping-dir",
        path(&options.mapping_dir),
    ];
    // nothing listens on port 1
    for url in [
        "postgres://someone:hunter2@127.0.0.1:1/db",
        "not a url hunter2",
    ] {
        let mut with_db = args.to_vec();
        with_db.extend(["--db", url]);
        for output in [cli.run(&args, Some(url)), cli.run(&with_db, None)] {
            assert_eq!(code(&output), 2);
            assert!(
                !all_text(&output).contains("hunter2"),
                "{}",
                all_text(&output)
            );
        }
    }
    let help = cli.run(&["import", "--help"], Some("postgres://u:hunter2@h/d"));
    assert!(!all_text(&help).contains("hunter2"));

    fs::write(cli.dir.path().join(".env"), "RO_DB_URL='hunter2 unclosed\n").unwrap();
    let malformed = cli.run(&args, None);
    assert_eq!(code(&malformed), 2);
    assert!(!all_text(&malformed).contains("hunter2"));
}

#[test]
fn errors_exit_with_two() {
    let (options, _) = snap_mini();
    let cli = Cli::new();
    let no_url = cli.run(&["report", "--build", BUILD], None);
    assert_eq!(code(&no_url), 2);
    assert!(all_text(&no_url).contains("RO_DB_URL"));
    assert_eq!(code(&cli.run(&["report"], None)), 2);

    let empty = tempfile::tempdir().unwrap();
    let nothing = cli.run(
        &["snapshot", "--from", path(empty.path()), "--build", BUILD],
        None,
    );
    assert_eq!(code(&nothing), 2);
    assert!(options.builds_dir.exists());
}

#[test]
fn the_command_line_takes_a_snapshot() {
    let cli = Cli::new();
    let root = cli.dir.path().join("pipeline");
    for file in [
        "data/worldmap/worldmap-pois.jsonl",
        "data/worldmap/worldmap-maps.json",
        "data/database/monster-info.jsonl",
        "data/database/pak_mmo_datatables.jsonl",
        "data/quests/pak_quest_assets.jsonl",
        "data/assets/pak_data_assets.jsonl",
        "data/levels/level-actors.jsonl",
        "data/levels/DefaultGame.ini",
    ] {
        let file = root.join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, "{}\n").unwrap();
    }
    // one ro-ramtables dump with every listed table and the client's schema
    let dump = cli.dir.path().join("ram-tables").join("dump");
    fs::create_dir_all(&dump).unwrap();
    fs::write(
        dump.join("inventory.json"),
        format!("{{\"build\": \"{BUILD}\"}}"),
    )
    .unwrap();
    fs::write(dump.join("client_schema.sql"), "CREATE TABLE A (Id INT);\n").unwrap();
    let mut tables = vec![
        "LEVEL_UP",
        "COEFFICIENT",
        "DMCharacterData",
        "PREMIUM_ITEM",
        "PREMIUM_ITEM_EXP",
        "SELLINGITEM",
        "QUEST_MANAGER",
        "ITEMBASE",
        "ITEMEXT_0",
        "SET_ITEM",
        "SET_ITEMEXTRA",
        "CHANGE_ITEM",
        "ITEM_RUNEGEARSCORE",
        "MAGIC",
        "MAGIC_TRIGGER",
        "MAGIC_TYPE18",
        "BONUS_CLAMPLIMIT",
        "BONUS_MAXLIMIT",
        "CLASS_REDUCE",
        "RANK_REWARDS",
        "RATE_INFO_EXCHANGE",
        "RATE_INFO_EXCHANGE_POOL",
        "RATE_INFO_MONSTER",
        "RATE_INFO_MONSTER_POOL",
        "SPESIFIC_TITLE_BONUS",
        "GATHERING_BONUS",
        "GATHERING_TOOLS",
        "MMOCraftInfoLevel_ExpLevel",
    ];
    let magic_types =
        ["1", "2", "3", "4", "5", "6", "7", "8", "9"].map(|n| format!("MAGIC_TYPE{n}"));
    tables.extend(magic_types.iter().map(String::as_str));
    for table in &tables {
        fs::write(dump.join(format!("{table}.jsonl")), "{}\n").unwrap();
    }
    // the cross-check against the game database export needs one table both hold, with a column in common
    fs::write(dump.join("ITEMBASE.jsonl"), "{\"Num\":1}\n").unwrap();
    // one ro-gamedb export (K265) with the listed GATHERING_TOOLBONUS and the shared ITEMBASE
    let game_db = cli.dir.path().join("game-db");
    fs::create_dir_all(&game_db).unwrap();
    fs::write(
        game_db.join("inventory.json"),
        format!(
            "{{\"tool\": \"ro-gamedb\", \"build\": \"{BUILD}\", \"tables\": [{{\"name\": \"ITEMBASE\", \"file\": \"ITEMBASE.jsonl\"}}, {{\"name\": \"GATHERING_TOOLBONUS\", \"file\": \"GATHERING_TOOLBONUS.jsonl\"}}]}}"
        ),
    )
    .unwrap();
    fs::write(game_db.join("ITEMBASE.jsonl"), "{\"Num\":1}\n").unwrap();
    fs::write(game_db.join("GATHERING_TOOLBONUS.jsonl"), "{\"Id\":1}\n").unwrap();
    let ram = format!("ramtables={}", path(&cli.dir.path().join("ram-tables")));
    let uexport = format!("uexport={}", path(&root));
    let gamedb = format!("gamedb={}", path(&game_db));
    // a directory without its origin is refused: there is no default origin any more
    let output = cli.run(&["snapshot", "--from", path(&root), "--build", BUILD], None);
    assert_eq!(code(&output), 2);
    assert!(all_text(&output).contains("expected <origin>=<directory>"));
    for flag in [None, Some("--overwrite")] {
        let mut args = vec![
            "snapshot", "--from", &gamedb, "--from", &ram, "--from", &uexport, "--build", BUILD,
        ];
        args.extend(flag);
        let output = cli.run(&args, None);
        assert_eq!(code(&output), 0, "{}", all_text(&output));
        assert!(
            all_text(&output).contains(&format!("{} files", 8 + 1 + 1 + tables.len())),
            "{}",
            all_text(&output)
        );
    }
    let manifest = cli
        .dir
        .path()
        .join("data/builds")
        .join(BUILD)
        .join("manifest.toml");
    assert!(manifest.is_file());
}

// --- declared ranges (`_format.md` section 5b) ------------------------------------------------------------

/// `simple_mapping("ware")` with range blocks.
fn ware_ranged(ranges: &[&str]) -> String {
    let mut text = simple_mapping("ware");
    for range in ranges {
        text.push_str(&format!(
            "
[[range]]
{range}
"
        ));
    }
    text
}

fn outliers(range: &str, count: i64, expected: Option<i64>, entries: &[&str]) -> RangeOutliers {
    RangeOutliers {
        table: "content.ware".to_owned(),
        range: range.to_owned(),
        outliers: count,
        expected,
        entries: entries.iter().map(|e| (*e).to_owned()).collect(),
    }
}

#[tokio::test]
async fn outliers_are_listed_and_change_neither_data_nor_parity() {
    let (db, mut fixture) = imported(&[(1, 10), (2, 20), (3, 30), (4, 0), (5, 40), (6, 25)]).await;
    fixture.mapping(
        "ware",
        &ware_ranged(&["column = \"val\"
min = 0
max = 25
expected_outliers = 2"]),
    );
    let state = "SELECT xmin::text || id FROM content.ware";
    let before = texts(db.pool(), state).await;
    let r = report(&db, &fixture).await;
    assert!(r.is_parity());
    // the bounds are inclusive: 0 and 25 are inside
    assert_eq!(
        r.outliers,
        [outliers(
            "val in [0, 25]",
            2,
            Some(2),
            &["3 = 30", "5 = 40"]
        )]
    );
    assert!(r.outliers[0].matches_expectation() && r.pending_outliers.is_empty());
    let text = r.to_string();
    assert!(
        text.contains(
            "outliers (values outside a declared range):
  content.ware: val in [0, 25]: 2 row(s), expected 2: 3 = 30; 5 = 40
"
        ),
        "{text}"
    );
    assert_eq!(texts(db.pool(), state).await, before);

    // a count that differs from the documented one is flagged, still without a difference
    fixture.mapping(
        "ware",
        &ware_ranged(&["column = \"val\"
min = 0
max = 25
expected_outliers = 3"]),
    );
    let r = report(&db, &fixture).await;
    assert!(r.is_parity());
    assert!(!r.outliers[0].matches_expectation());
    assert!(
        r.to_string()
            .contains("val in [0, 25]: 2 row(s), expected 3  MISMATCH: 3 = 30; 5 = 40"),
        "{r}"
    );

    // `when` narrows the rows; a range without outliers is counted but not listed
    fixture.mapping(
        "ware",
        &ware_ranged(&[
            "column = \"val\"
min = 0
max = 25
when = { column = \"id\", equals = 5 }",
            "column = \"val\"
min = 0
max = 100",
        ]),
    );
    let r = report(&db, &fixture).await;
    assert_eq!(
        r.outliers,
        [
            outliers("val in [0, 25] when id = 5", 1, None, &["5 = 40"]),
            outliers("val in [0, 100]", 0, None, &[]),
        ]
    );
    let text = r.to_string();
    assert!(!text.contains("[0, 100]"), "{text}");

    // an expectation of outliers that are gone is flagged too
    fixture.mapping(
        "ware",
        &ware_ranged(&["column = \"val\"
min = 0
max = 100
expected_outliers = 1"]),
    );
    let r = report(&db, &fixture).await;
    assert!(
        r.to_string().contains(
            "content.ware: val in [0, 100]: 0 row(s), expected 1  MISMATCH
"
        ),
        "{r}"
    );
}

#[tokio::test]
async fn a_range_of_a_missing_column_or_table_is_a_schema_error_or_pending() {
    let (db, mut fixture) = imported(&[(1, 10)]).await;
    let plan = "target = \"content.plan\"
kind = \"schema_only\"
status = \"guessed\"
basis = \"b\"
origin = \"none\"

[[column]]
target = \"rate\"
ty = \"real\"

[[range]]
column = \"rate\"
min = 0
max = 1
";
    fixture.mapping("plan", plan);
    let r = report(&db, &fixture).await;
    assert!(r.outliers.is_empty());
    assert_eq!(
        r.pending_outliers,
        [PendingReference {
            table: "content.plan".to_owned(),
            reference: "rate in [0, 1]".to_owned(),
            missing: vec!["content.plan".to_owned()],
        }]
    );
    assert!(
        r.to_string().contains(
            "outlier ranges pending (a table does not exist yet):
  content.plan: rate in [0, 1]: content.plan missing
"
        ),
        "{r}"
    );
    // real values are compared in the type of the column: 0.9 is inside [0, 0.9], 70 and 1.5 are not
    exec(
        db.pool(),
        "CREATE TABLE content.plan (rate real); INSERT INTO content.plan VALUES (0.9), (70), (1.5), (NULL), (0)",
    )
    .await;
    fixture.mapping("plan", &plan.replace("max = 1", "max = 0.9"));
    let r = report(&db, &fixture).await;
    assert_eq!(
        r.outliers,
        [RangeOutliers {
            table: "content.plan".to_owned(),
            range: "rate in [0, 0.9]".to_owned(),
            outliers: 2,
            expected: None,
            entries: vec!["1.5".to_owned(), "70".to_owned()],
        }]
    );
    // only the compared table with `--only`
    let mut only = fixture.options();
    only.only = Some("ware".to_owned());
    let r = run_report(db.pool(), &only).await.unwrap();
    assert!(r.outliers.is_empty() && r.pending_outliers.is_empty());

    // a column that is not in the table stops the report
    exec(
        db.pool(),
        "DROP TABLE content.plan; CREATE TABLE content.plan (other real)",
    )
    .await;
    let result = run_report(db.pool(), &fixture.options()).await;
    assert!(
        matches!(
            &result,
            Err(ImportError::Schema { table, problems })
                if table == "content.plan" && problems == &[SchemaProblem::MissingColumn("rate".to_owned())]
        ),
        "{result:?}"
    );
}

#[tokio::test]
async fn long_lists_of_outliers_are_cut() {
    let rows: Vec<(i32, i32)> = (1..=25).map(|i| (i, 100 + i)).collect();
    let (db, mut fixture) = imported(&rows).await;
    fixture.mapping(
        "ware",
        &ware_ranged(&["column = \"val\"
min = 0
max = 100"]),
    );
    let r = report(&db, &fixture).await;
    // the report itself keeps everything
    assert_eq!(r.outliers[0].outliers, 25);
    assert_eq!(r.outliers[0].entries.len(), 25);
    let text = r.to_string();
    assert!(text.contains("25 row(s): 1 = 101; 2 = 102;"), "{text}");
    assert!(
        text.contains(
            "20 = 120 and 5 more
"
        ),
        "{text}"
    );
}

/// `migrate` applies every pending migration to the database `--db` names and nothing else (the scratch database of
/// the mutation runner, P9-550). It has no default: without `--db` it refuses, even with `RO_DB_URL` set, so it never
/// migrates the development database by accident.
#[tokio::test]
async fn migrate_applies_the_migrations_to_the_named_database_only() {
    let db = TestDb::pooled_empty().await;
    assert_eq!(
        ro_db::schema_versions_match(db.pool()).await.unwrap(),
        ro_db::SchemaStatus::Behind,
        "vacuum guard: the database starts empty"
    );
    let cli = Cli::new();
    let refused = cli.run(&["migrate"], Some(db.url()));
    assert_eq!(code(&refused), 2, "{}", all_text(&refused));
    assert_eq!(
        ro_db::schema_versions_match(db.pool()).await.unwrap(),
        ro_db::SchemaStatus::Behind,
        "RO_DB_URL alone migrates nothing"
    );
    let applied = cli.run(&["migrate", "--db", db.url()], None);
    assert_eq!(code(&applied), 0, "{}", all_text(&applied));
    assert_eq!(
        ro_db::schema_versions_match(db.pool()).await.unwrap(),
        ro_db::SchemaStatus::UpToDate
    );
}

//! Boot flow tests. They need `RO_TEST_DB_URL` (a missing variable fails the test, R-TEST-2);
//! each test gets its own database through `ro_db::test_support`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

mod common;

use ro_content::ContentError;
use ro_db::test_support::TestDb;
use ro_protocol::CLIENT_BUILD;
use ro_server::boot::{BootError, Running, boot, content_source};
use ro_server::config::{Config, Mode};
use ro_server::shutdown::StopCause;

/// The files a configuration names (kept alive for the test).
struct Setup<'a> {
    db: &'a TestDb,
    mode: Mode,
    build: &'static str,
    certs: common::Certs,
    logs: tempfile::TempDir,
}

fn setup<'a>(db: &'a TestDb, mode: Mode, build: &'static str) -> Setup<'a> {
    Setup {
        db,
        mode,
        build,
        certs: common::certs(),
        logs: tempfile::tempdir().unwrap(),
    }
}

impl Setup<'_> {
    fn cfg(&self) -> Config {
        common::config(
            self.db,
            self.mode,
            self.build,
            self.logs.path(),
            &self.certs,
        )
    }

    /// Boots with the in-memory content (the test databases hold no imported content).
    async fn boot_given(&self) -> Result<Running, BootError> {
        common::boot_retrying(self.db, || self.cfg()).await
    }
}

async fn insert_build(db: &TestDb, build: &str) {
    sqlx::query("INSERT INTO content.build_info (id, client_build) VALUES (1, $1)")
        .bind(build)
        .execute(db.pool())
        .await
        .unwrap();
}

/// `/health` of the admin API, with the production test token (a development test server needs none).
async fn health_status(r: &Running) -> u16 {
    reqwest::Client::new()
        .get(format!("http://{}/health", r.admin_addr()))
        .bearer_auth(common::ADMIN_TOKEN)
        .send()
        .await
        .unwrap()
        .status()
        .as_u16()
}

#[tokio::test]
async fn build_mismatch_refuses_boot() {
    let mut db = TestDb::pooled_empty().await;
    let s = setup(&db, Mode::Development, "2099-01-01");
    let e = s.boot_given().await.err().unwrap();
    // The development boot's migration is over: the heavy slot goes back (G-Q-52).
    db.release_heavy_slot().await;
    assert_eq!(CLIENT_BUILD, "2026-12-23", "vacuum guard: catalog build");
    assert!(
        matches!(e, BootError::BuildMismatch { ref config, ref catalog, .. }
            if config == "2099-01-01" && catalog == "2026-12-23"),
        "{e:?}"
    );
}

#[tokio::test]
async fn db_build_differing_from_config_refuses_boot() {
    let db = TestDb::pooled().await;
    insert_build(&db, "2025-01-01").await;
    let s = setup(&db, Mode::Development, CLIENT_BUILD);
    let e = s.boot_given().await.err().unwrap();
    assert!(
        matches!(e, BootError::BuildMismatch { db: Some(ref d), .. } if d == "2025-01-01"),
        "{e:?}"
    );
}

#[tokio::test]
async fn dev_boot_migrates_then_needs_the_game_server_row() {
    // K116: an empty database is migrated, then the boot stops before any listener binds because
    // the configured server_id has no game.game_server row; the message says what to do.
    let mut db = TestDb::pooled_empty().await;
    let s = setup(&db, Mode::Development, CLIENT_BUILD);
    let e = s.boot_given().await.err().unwrap();
    // The boot's migration is over: the heavy slot goes back (G-Q-52).
    db.release_heavy_slot().await;
    let text = e.to_string();
    assert!(matches!(e, BootError::GameServer(_)), "{e:?}");
    assert!(text.contains("server_id 1"), "{text}");
    assert!(text.contains("game.game_server"), "{text}");
    assert!(text.contains("ro-import import"), "{text}");
    let tables: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM information_schema.tables
         WHERE (table_schema, table_name) IN (('content', 'build_info'), ('game', 'game_server'))",
    )
    .fetch_one(db.pool())
    .await
    .unwrap();
    assert_eq!(tables, 2, "dev boot migrated");
}

#[tokio::test]
async fn invalid_game_server_rows_refuse_boot_naming_the_row() {
    let db = TestDb::pooled().await;
    common::seed_network(&db, Mode::Development).await;
    let mut zone = common::zone_row(&db).await;
    zone.advertised_ip = "0.0.0.0".parse().unwrap();
    common::change_rows(&db, ro_db::GameServerChange::ZoneEndpoint(zone)).await;
    let s = setup(&db, Mode::Development, CLIENT_BUILD);
    let e = s.boot_given().await.err().unwrap();
    let text = e.to_string();
    assert!(matches!(e, BootError::GameServer(_)), "{e:?}");
    assert!(
        text.contains("game server 1: zone endpoint 1: advertised_ip 0.0.0.0 is unspecified"),
        "{text}"
    );
}

#[tokio::test]
async fn dev_boot_serves_health_and_its_log() {
    let db = TestDb::pooled().await;
    common::seed_network(&db, Mode::Development).await;
    let s = setup(&db, Mode::Development, CLIENT_BUILD);
    let r = s.boot_given().await.unwrap();
    assert_eq!(health_status(&r).await, 200);
    // The log ring of this process is served on loopback (K95, R-LOG-5).
    let tail: serde_json::Value = reqwest::get(format!("http://{}/logs/tail?n=50", r.admin_addr()))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(tail["enabled"], true, "{tail}");
    let lines = tail["lines"].as_array().unwrap();
    assert!(
        lines
            .iter()
            .any(|l| l.as_str().unwrap().contains("] boot: boot complete")),
        "{tail}"
    );
    // Without it the recorder keeps every sample nobody reads.
    let upkeep = common::ring_lines("metrics upkeep started");
    assert_eq!(upkeep.len(), 1, "{upkeep:?}");
    r.shutdown(StopCause::Requested).await;
}

#[tokio::test]
async fn dev_boot_without_imported_content_fails() {
    // Production code loads the content from the database; nothing is imported here.
    let db = TestDb::pooled().await;
    common::seed_network(&db, Mode::Development).await;
    let s = setup(&db, Mode::Development, CLIENT_BUILD);
    let e = boot(s.cfg()).await.err().unwrap();
    assert!(
        matches!(e, BootError::Content(ContentError::NotImported)),
        "{e:?}"
    );
}

#[tokio::test]
async fn prod_boot_with_behind_schema_fails() {
    let mut db = TestDb::pooled_empty().await;
    // A production boot only reads the schema: this test builds none and needs no heavy slot.
    db.release_heavy_slot().await;
    let s = setup(&db, Mode::Production, CLIENT_BUILD);
    let e = s.boot_given().await.err().unwrap();
    assert!(matches!(e, BootError::SchemaBehind(_)), "{e:?}");
}

#[tokio::test]
async fn prod_boot_without_build_info_row_fails() {
    let db = TestDb::pooled().await;
    let s = setup(&db, Mode::Production, CLIENT_BUILD);
    let e = s.boot_given().await.err().unwrap();
    assert!(
        matches!(e, BootError::BuildMismatch { db: None, .. }),
        "{e:?}"
    );
}

#[tokio::test]
async fn prod_boot_with_matching_build_serves_health() {
    let db = TestDb::pooled().await;
    insert_build(&db, CLIENT_BUILD).await;
    common::seed_network(&db, Mode::Production).await;
    let s = setup(&db, Mode::Production, CLIENT_BUILD);
    let r = s.boot_given().await.unwrap();
    assert_eq!(health_status(&r).await, 200);
    r.shutdown(StopCause::Requested).await;
}

/// K397 (4), P9-607: production does not start without the admin token, and its admin API asks a loopback
/// caller for it.
#[tokio::test]
async fn prod_boot_needs_the_admin_token_and_asks_it_from_loopback() {
    let db = TestDb::pooled().await;
    insert_build(&db, CLIENT_BUILD).await;
    common::seed_network(&db, Mode::Production).await;
    let s = setup(&db, Mode::Production, CLIENT_BUILD);
    let tokenless = common::boot_retrying(&db, || {
        let mut cfg = s.cfg();
        cfg.admin.token = None;
        cfg
    })
    .await;
    let error = tokenless.err().map(|e| e.to_string()).unwrap_or_default();
    assert!(error.contains("RO_ADMIN_TOKEN"), "{error}");
    let r = s.boot_given().await.unwrap();
    let bare = reqwest::get(format!("http://{}/health", r.admin_addr()))
        .await
        .unwrap()
        .status()
        .as_u16();
    assert_eq!(bare, 401, "no token from loopback");
    assert_eq!(health_status(&r).await, 200, "vacuum guard: with the token");
    r.shutdown(StopCause::Requested).await;
}

/// Records an import of every table but `without` from the catalog's build.
async fn insert_imports(db: &TestDb, without: &[&str]) {
    let tables: Vec<&str> = ro_db::IMPORTED_TABLES
        .iter()
        .copied()
        .filter(|table| !without.contains(table))
        .collect();
    assert!(tables.len() > 100, "vacuum guard");
    sqlx::query("INSERT INTO content.import_meta SELECT unnest($1::text[]), $2, 1, $3, now()")
        .bind(tables)
        .bind(CLIENT_BUILD)
        .bind(content_source())
        .execute(db.pool())
        .await
        .unwrap();
}

/// A migration that makes an import incomplete deletes the table's row of `content.import_meta`.
#[tokio::test]
async fn prod_boot_with_an_incomplete_import_names_the_tables_and_the_command() {
    let db = TestDb::pooled().await;
    insert_build(&db, CLIENT_BUILD).await;
    insert_imports(&db, &["content.map_anvil", "content.costume_rune"]).await;
    common::seed_network(&db, Mode::Production).await;
    let s = setup(&db, Mode::Production, CLIENT_BUILD);
    let e = boot(s.cfg()).await.err().unwrap();
    let text = e.to_string();
    assert!(
        matches!(e, BootError::StaleImport { ref tables, .. }
            if *tables == ["content.costume_rune", "content.map_anvil"]),
        "{e:?}"
    );
    assert!(
        text.contains("ro-import import --build 2026-12-23"),
        "{text}"
    );
    assert!(
        text.contains("content.costume_rune, content.map_anvil"),
        "{text}"
    );
    // The table may hold a correct import that a migration outdated.
    assert!(text.contains("or a migration asks for a new one"), "{text}");
}

#[tokio::test]
async fn dev_boot_with_an_incomplete_import_warns_and_goes_on() {
    let db = TestDb::pooled().await;
    insert_build(&db, CLIENT_BUILD).await;
    insert_imports(&db, &["content.fishing_rod"]).await;
    common::seed_network(&db, Mode::Development).await;
    let s = setup(&db, Mode::Development, CLIENT_BUILD);
    let e = boot(s.cfg()).await.err();
    assert!(
        !matches!(e, Some(BootError::StaleImport { .. })),
        "development goes on: {e:?}"
    );
    let warned = common::ring_lines("content.fishing_rod");
    assert_eq!(warned.len(), 1, "{warned:?}");
    assert!(warned[0].contains("[warn]"), "{warned:?}");
    assert!(warned[0].contains("ro-import import"), "{warned:?}");
}

#[tokio::test]
async fn run_until_shuts_down_when_the_future_completes() {
    let db = TestDb::pooled().await;
    common::seed_network(&db, Mode::Development).await;
    let s = setup(&db, Mode::Development, CLIENT_BUILD);
    let r = s.boot_given().await.unwrap();
    let addr = r.admin_addr();
    let pool = r.pool().clone();
    assert_eq!(health_status(&r).await, 200);
    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    let run = tokio::spawn(r.run_until(async {
        let _ = rx.await;
    }));
    tokio::task::yield_now().await;
    assert!(!run.is_finished(), "must keep running until told to stop");
    assert!(!pool.is_closed());
    tx.send(()).unwrap();
    assert_eq!(run.await.unwrap().cause, StopCause::Requested);
    assert!(pool.is_closed(), "pool closed");
    assert!(
        tokio::net::TcpStream::connect(addr).await.is_err(),
        "admin port no longer accepts connections"
    );
}

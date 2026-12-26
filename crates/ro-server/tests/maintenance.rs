//! The closed server of a deployment and the one-shot commands of the binary (Phase 8 Tasks 5 and 7).
//! They need `RO_TEST_DB_URL` (a missing variable fails the test, R-TEST-2).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

mod common;

use std::net::SocketAddr;
use std::path::Path;
use std::time::Duration;

use ro_db::test_support::TestDb;
use ro_db::{
    BASELINE_VERSION, RoleNames, SchemaStatus, apply_archived_chain, schema_versions_match,
};
use ro_protocol::{CLIENT_BUILD, facts};
use ro_server::boot::{BootError, ContentSource, Running, boot_with};
use ro_server::config::{Config, Mode};
use ro_server::maintenance::{CHECK_COMMAND, OPEN_COMMAND, STATE_COMMAND};
use ro_server::operations::{migrate_pool, schema_status};
use ro_server::shutdown::StopCause;
use serde_json::Value;
use tokio::net::TcpStream;
use tokio::task::JoinHandle;

/// A free loopback port for the admin API: the closed server's address must be known beforehand.
fn free_admin() -> SocketAddr {
    let probe = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    probe.local_addr().unwrap()
}

fn closed_config(db: &TestDb, logs: &Path, certs: &common::Certs, admin: SocketAddr) -> Config {
    let mut cfg = common::config(db, Mode::Development, CLIENT_BUILD, logs, certs);
    cfg.maintenance = true;
    cfg.admin.bind = admin;
    cfg
}

/// `POST /cmd/<name>`: status and body; `None` while nothing answers there.
async fn command(admin: SocketAddr, name: &str) -> Option<(u16, Value)> {
    let answer = reqwest::Client::new()
        .post(format!("http://{admin}/cmd/{name}"))
        .json(&serde_json::json!({ "args": [] }))
        .send()
        .await
        .ok()?;
    let status = answer.status().as_u16();
    Some((status, answer.json().await.ok()?))
}

/// Asks for the state until it is `wanted`, at most [`common::WAIT`].
async fn wait_for_state(admin: SocketAddr, wanted: &str) -> Value {
    tokio::time::timeout(common::WAIT, async {
        loop {
            if let Some((200, body)) = command(admin, STATE_COMMAND).await
                && body["state"] == wanted
            {
                return body;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("the server did not become {wanted}"))
}

fn start(cfg: Config) -> JoinHandle<Result<Running, BootError>> {
    tokio::spawn(boot_with(
        cfg,
        ContentSource::Given(Box::new(common::content())),
    ))
}

/// The zone endpoint's TCP address of the test rows.
async fn zone_tcp(db: &TestDb) -> SocketAddr {
    let udp = common::zone_row(db).await.udp_port;
    let tcp = u16::try_from(i64::from(udp) + facts::TCP_PORT_OFFSET).unwrap();
    SocketAddr::from(([127, 0, 0, 1], tcp))
}

#[tokio::test]
async fn maintenance_opens_no_public_listener() {
    let db = TestDb::pooled().await;
    common::seed(&db).await;
    common::seed_network(&db, Mode::Development).await;
    let (certs, logs, admin) = (common::certs(), tempfile::tempdir().unwrap(), free_admin());
    let zone = zone_tcp(&db).await;
    let boot = start(closed_config(&db, logs.path(), &certs, admin));

    let closed = wait_for_state(admin, "closed").await;
    assert_eq!(closed["pid"], std::process::id());
    assert_eq!(closed["client_build"], CLIENT_BUILD);
    assert!(TcpStream::connect(zone).await.is_err(), "the zone port");
    assert!(
        common::ring_lines("every listener bound").is_empty(),
        "a listener was bound"
    );
    assert!(!boot.is_finished(), "the boot waits");

    // The check before the opening: no character yet, then one.
    let (status, body) = command(admin, CHECK_COMMAND).await.unwrap();
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["character_saved_and_taken_back"], Value::Null);
    let (_, character) = common::account_with_character(&db, "closed").await;
    let (status, body) = command(admin, CHECK_COMMAND).await.unwrap();
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["character_saved_and_taken_back"], character.0);

    let (status, body) = command(admin, OPEN_COMMAND).await.unwrap();
    assert_eq!((status, &body["state"]), (200, &Value::from("opening")));
    let running = boot.await.unwrap().unwrap();
    wait_for_state(admin, "open").await;
    TcpStream::connect(zone).await.unwrap();
    // Asked again it changes nothing.
    let (status, body) = command(admin, OPEN_COMMAND).await.unwrap();
    assert_eq!((status, &body["state"]), (200, &Value::from("open")));
    running.shutdown(StopCause::Requested).await;
}

/// A port somebody else holds is found while there is still a way back.
#[tokio::test]
async fn the_self_check_finds_a_taken_port() {
    let db = TestDb::pooled().await;
    common::seed_network(&db, Mode::Development).await;
    let (certs, logs, admin) = (common::certs(), tempfile::tempdir().unwrap(), free_admin());
    let zone = zone_tcp(&db).await;
    let boot = start(closed_config(&db, logs.path(), &certs, admin));
    wait_for_state(admin, "closed").await;
    let taken = std::net::TcpListener::bind(zone).unwrap();
    let (status, body) = command(admin, CHECK_COMMAND).await.unwrap();
    assert_eq!(status, 422, "{body}");
    let text = body["error"].as_str().unwrap();
    assert!(
        text.contains("zone endpoint 1") && text.contains(&zone.port().to_string()),
        "{text}"
    );
    drop(taken);
    boot.abort();
}

#[tokio::test]
async fn an_ordinary_start_is_open() {
    let db = TestDb::pooled().await;
    common::seed_network(&db, Mode::Development).await;
    let (certs, logs) = (common::certs(), tempfile::tempdir().unwrap());
    let running = common::boot_retrying(&db, || {
        common::config(&db, Mode::Development, CLIENT_BUILD, logs.path(), &certs)
    })
    .await
    .unwrap();
    let (status, body) = command(running.admin_addr(), STATE_COMMAND).await.unwrap();
    assert_eq!((status, &body["state"]), (200, &Value::from("open")));
    // The check belongs to the closed state: the running game holds the ports itself.
    assert_eq!(
        command(running.admin_addr(), CHECK_COMMAND)
            .await
            .unwrap()
            .0,
        404
    );
    running.shutdown(StopCause::Requested).await;
}

#[tokio::test]
async fn the_migrate_command_brings_an_older_schema_up_to_date() {
    let mut db = TestDb::pooled_empty().await;
    apply_archived_chain(db.pool()).await.unwrap();
    assert_eq!(
        schema_versions_match(db.pool()).await.unwrap(),
        SchemaStatus::Behind,
        "vacuum guard: later migrations are pending"
    );
    // Roles of this name exist on no cluster: development goes on without the rights.
    let nobody = RoleNames {
        owner: "ro_no_such_owner".to_owned(),
        server: "ro_no_such_server".to_owned(),
        backup: "ro_no_such_backup".to_owned(),
    };
    let lines = migrate_pool(db.pool(), Mode::Development, &nobody)
        .await
        .unwrap();
    assert_eq!(lines[0], "schema: behind -> up-to-date");
    assert!(lines[1].starts_with("rights: not given"), "{lines:?}");
    // The schema is built: the second run migrates nothing, so the heavy slot goes back (G-Q-52).
    db.release_heavy_slot().await;
    // Production does not: the server would run with the wrong rights.
    let error = migrate_pool(db.pool(), Mode::Production, &nobody)
        .await
        .unwrap_err()
        .to_string();
    assert!(error.contains("ro_no_such_server"), "{error}");
}

#[tokio::test]
async fn schema_status_tells_whether_a_release_carries_a_migration() {
    let db = TestDb::pooled().await;
    let (certs, logs) = (common::certs(), tempfile::tempdir().unwrap());
    let cfg = common::config(&db, Mode::Development, CLIENT_BUILD, logs.path(), &certs);
    assert_eq!(schema_status(&cfg).await.unwrap(), "up-to-date");
    let dropped = sqlx::query("DELETE FROM game._sqlx_migrations WHERE version > $1")
        .bind(BASELINE_VERSION)
        .execute(db.pool())
        .await
        .unwrap();
    assert!(dropped.rows_affected() > 0, "vacuum guard");
    assert_eq!(schema_status(&cfg).await.unwrap(), "behind");
    sqlx::query(
        "INSERT INTO game._sqlx_migrations (version, description, success, checksum, execution_time)
         VALUES (999999, 'newer', true, '\\x00', 0)",
    )
    .execute(db.pool())
    .await
    .unwrap();
    assert_eq!(schema_status(&cfg).await.unwrap(), "ahead");
}

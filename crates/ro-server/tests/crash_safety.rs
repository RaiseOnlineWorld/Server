//! The booted server and its database when one of them fails (Phase 8 Task 11, K234 (3), spec 11.4;
//! `docs/phase-8/crash-safety.md`): a long outage, an outage that a shutdown meets, a killed process.
//!
//! The server reaches its test database through [`Line`], a TCP relay of this process that can be cut
//! and mended, so the outage is a real one for the driver and no other test's database is touched. Needs
//! `RO_TEST_DB_URL` (a missing variable fails the test, R-TEST-2).
//!
//! Time: real sockets, so real time. The seconds of K234 are configured down to one and three; the tests
//! assert what happened and in which order, never how long it took. The exact minutes are proven in
//! `ro_server::outage`, the exact bound of a loss in `ro-game`'s `persist/outage.rs`, on paused time.
//! Every step in between, item by item, is `ro-game`'s `anti_dupe/crash.rs`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

mod common;

use std::collections::HashMap;
use std::net::SocketAddr;
use std::num::NonZeroU64;
use std::time::Duration;

use common::{ZoneClient, account_with_character, certs, config, seed, seed_network};
use ro_db::AccountRow;
use ro_db::test_support::TestDb;
use ro_game::world::SessionAccount;
use ro_login::{GatewayError, WorldGateway};
use ro_protocol::CLIENT_BUILD;
use ro_server::boot::Running;
use ro_server::config::{Mode, Secret};
use ro_server::outage::{OutageConfig, OutagePhase};
use ro_server::shutdown::StopCause;
use ro_server::wiring::LoginGateway;
use ro_util::CharacterId;
use serde_json::{Value, json};
use sqlx::Row as _;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;

// ---------------------------------------------------------------- the line to the database

/// A TCP relay to the test database: while it is cut, open connections break and new ones are closed.
struct Line {
    addr: SocketAddr,
    up: watch::Sender<bool>,
}

impl Line {
    /// A relay to `upstream` (`host:port`).
    async fn to(upstream: String) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (up, state) = watch::channel(true);
        tokio::spawn(async move {
            while let Ok((client, _)) = listener.accept().await {
                if !*state.borrow() {
                    continue; // dropped: the connection is closed
                }
                let Ok(server) = TcpStream::connect(&upstream).await else {
                    continue;
                };
                let (client_in, client_out) = client.into_split();
                let (server_in, server_out) = server.into_split();
                tokio::spawn(relay(client_in, server_out, state.clone()));
                tokio::spawn(relay(server_in, client_out, state.clone()));
            }
        });
        Self { addr, up }
    }

    fn cut(&self) {
        self.up.send_replace(false);
    }

    fn mend(&self) {
        self.up.send_replace(true);
    }
}

/// Copies one direction until it ends or the line is cut.
async fn relay(mut from: OwnedReadHalf, mut to: OwnedWriteHalf, mut up: watch::Receiver<bool>) {
    let copy = async {
        let mut buf = vec![0u8; 16 * 1024];
        while let Ok(n) = from.read(&mut buf).await {
            if n == 0 || to.write_all(&buf[..n]).await.is_err() {
                return;
            }
        }
    };
    let cut = async {
        let _ = up.wait_for(|up| !*up).await;
    };
    tokio::select! {
        () = copy => {}
        () = cut => {}
    }
}

/// `scheme://login@host:port/database` as (what stands before the host, `host:port`, the rest).
fn parts(url: &str) -> (&str, String, &str) {
    let host_at = url
        .rfind('@')
        .map_or_else(|| url.find("://").unwrap() + 3, |at| at + 1);
    let (login, tail) = url.split_at(host_at);
    let end = tail.find(['/', '?']).unwrap_or(tail.len());
    let (host, rest) = tail.split_at(end);
    let host = if host.contains(':') {
        host.to_owned()
    } else {
        format!("{host}:5432")
    };
    (login, host, rest)
}

#[test]
fn the_relay_takes_the_place_of_the_host_alone() {
    assert_eq!(
        parts("postgres://u:p@db.test:5433/x?sslmode=disable"),
        (
            "postgres://u:p@",
            "db.test:5433".to_owned(),
            "/x?sslmode=disable"
        )
    );
    assert_eq!(
        parts("postgres://db.test/x"),
        ("postgres://", "db.test:5432".to_owned(), "/x")
    );
}

// ---------------------------------------------------------------- the server

/// A booted server and what keeps its files alive.
struct Server {
    running: Running,
    _certs: common::Certs,
    _logs: tempfile::TempDir,
}

/// Boots a server that saves every second and reaches the database at `url`; the rows are seeded.
async fn start(db: &TestDb, url: &str, outage: OutageConfig) -> Server {
    let certs = certs();
    let logs = tempfile::tempdir().unwrap();
    let running = common::boot_retrying(db, || {
        let mut cfg = config(db, Mode::Development, CLIENT_BUILD, logs.path(), &certs);
        cfg.db.url = Secret::new(url);
        cfg.persistence.save_interval_s = NonZeroU64::MIN;
        cfg.outage = Some(outage);
        cfg
    })
    .await
    .unwrap();
    Server {
        running,
        _certs: certs,
        _logs: logs,
    }
}

/// [`start`] behind a [`Line`] of its own.
async fn start_behind_a_line(db: &TestDb, outage: OutageConfig) -> (Server, Line) {
    seed(db).await;
    seed_network(db, Mode::Development).await;
    let (login, host, rest) = parts(db.url());
    let line = Line::to(host).await;
    let url = format!("{login}{}{rest}", line.addr);
    (start(db, &url, outage).await, line)
}

fn outage(no_login: u64, move_out: u64) -> OutageConfig {
    OutageConfig {
        no_login_after_s: NonZeroU64::new(no_login).unwrap(),
        move_out_after_s: NonZeroU64::new(move_out).unwrap(),
    }
}

/// The character enters the game as its client does.
async fn enter(server: &Server, account: &AccountRow, character: CharacterId) -> ZoneClient {
    let world = server.running.world();
    let key = world
        .open_session(SessionAccount::from(account))
        .await
        .unwrap();
    world.select(account.id, &key, character).await.unwrap();
    let mut client = ZoneClient::connect(server.running.addrs().zone[0].tcp).await;
    client.login(account, character, key.as_str()).await;
    client
}

/// Waits until the outage rule stands at `phase`.
async fn phase(server: &Server, phase: OutagePhase) {
    let mut outage = server.running.outage();
    tokio::time::timeout(common::WAIT, outage.wait_for(|now| *now == phase))
        .await
        .unwrap_or_else(|_| panic!("the outage never came to {phase:?}"))
        .unwrap();
}

/// What the database holds of a character, read past the line: its play time and whether its last save
/// was a final one.
async fn stored(db: &TestDb, character: CharacterId) -> (i32, bool) {
    let row = sqlx::query(
        "SELECT game_total_seconds, logged_out_at IS NOT NULL AS out
         FROM game.character WHERE character_id = $1",
    )
    .bind(character.0)
    .fetch_one(db.pool())
    .await
    .unwrap();
    (row.get("game_total_seconds"), row.get("out"))
}

/// Waits until `done` holds for what the database stores of the character.
async fn stored_until(
    db: &TestDb,
    character: CharacterId,
    done: impl Fn((i32, bool)) -> bool,
) -> (i32, bool) {
    tokio::time::timeout(common::WAIT, async {
        loop {
            let now = stored(db, character).await;
            if done(now) {
                return now;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("the save arrives")
}

// ---------------------------------------------------------------- the tests

/// K234 (3): the database is gone for longer. The logins close, then every player is moved out; the
/// server stays up, writes the final saves when the database is back and lets the players in again.
#[tokio::test]
async fn a_long_outage_stops_logins_and_then_sends_players_out() {
    let db = TestDb::pooled().await;
    let (server, line) = start_behind_a_line(&db, outage(1, 4)).await;
    let (account, character) = account_with_character(&db, "Ali").await;
    let mut client = enter(&server, &account, character).await;
    let gateway = LoginGateway::new(server.running.world().clone(), HashMap::new())
        .closed_by(server.running.outage());
    gateway
        .open_session(&account)
        .await
        .expect("vacuum guard: open before the outage");
    // A new session does not end the player's stay (World drops it at a selection).
    stored_until(&db, character, |(played, _)| played > 0).await;

    line.cut();
    phase(&server, OutagePhase::LoginsClosed).await;
    assert_eq!(
        gateway.open_session(&account).await,
        Err(GatewayError::Unavailable)
    );
    phase(&server, OutagePhase::MovedOut).await;
    // The server ends the connection.
    while client.recv().await.is_some() {}
    let (_, out) = stored(&db, character).await;
    assert!(!out, "vacuum guard: the final save waits");
    assert_eq!(server.running.latch().requested(), None, "the server stays");

    line.mend();
    phase(&server, OutagePhase::Open).await;
    stored_until(&db, character, |(_, out)| out).await;
    gateway.open_session(&account).await.unwrap();
    let _client = enter(&server, &account, character).await;
    let report = server.running.shutdown(StopCause::Requested).await;
    assert_eq!(report.unsaved_characters, Some(0));
}

/// An outage that ends in time moves nobody out, and the saves of the outage are written.
#[tokio::test]
async fn a_short_outage_leaves_the_players_in_the_game() {
    let db = TestDb::pooled().await;
    let (server, line) = start_behind_a_line(&db, outage(1, 600)).await;
    let (account, character) = account_with_character(&db, "Ali").await;
    let _client = enter(&server, &account, character).await;
    let (before, _) = stored_until(&db, character, |(played, _)| played > 0).await;
    line.cut();
    phase(&server, OutagePhase::LoginsClosed).await;
    line.mend();
    phase(&server, OutagePhase::Open).await;
    let (_, out) = stored_until(&db, character, |(played, _)| played > before).await;
    assert!(!out, "still in the game");
    let players = server.running.world().players().await.unwrap();
    assert_eq!(players.len(), 1);
    server.running.shutdown(StopCause::Requested).await;
}

/// A shutdown in the middle of an outage waits for the database until the drain deadline: the final save
/// is written when it comes back in time.
#[tokio::test]
async fn a_shutdown_in_an_outage_saves_when_the_database_returns_in_time() {
    let db = TestDb::pooled().await;
    let (server, line) = start_behind_a_line(&db, outage(60, 300)).await;
    let (account, character) = account_with_character(&db, "Ali").await;
    let _client = enter(&server, &account, character).await;
    stored_until(&db, character, |(played, _)| played > 0).await;
    line.cut();
    let shutdown = server.running.shutdown(StopCause::Terminate);
    let mend = async {
        // The instances stop first (a tick), then the queue drains.
        tokio::time::sleep(Duration::from_secs(2)).await;
        let (_, out) = stored(&db, character).await;
        assert!(!out, "vacuum guard: the final save waits");
        line.mend();
    };
    let (report, ()) = tokio::join!(shutdown, mend);
    assert_eq!(report.unsaved_characters, Some(0), "{report:?}");
    assert!(stored(&db, character).await.1, "the final save is stored");
}

/// The process is killed: no shutdown, no final save. The database holds the last periodic save, and a
/// new server starts from it.
#[test]
fn a_killed_server_starts_again_from_the_last_save() {
    let runtime = || {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap()
    };
    let outside = runtime();
    let (db, account, character) = outside.block_on(async {
        let db = TestDb::pooled().await;
        seed(&db).await;
        seed_network(&db, Mode::Development).await;
        let (account, character) = account_with_character(&db, "Ali").await;
        (db, account, character)
    });
    let url = db.url().to_owned();

    // The first process: everything it runs lives on a runtime of its own.
    let process = runtime();
    let (server, client) = process.block_on(async {
        let server = start(&db, &url, OutageConfig::default()).await;
        let client = enter(&server, &account, character).await;
        (server, client)
    });
    let (saved, _) = outside.block_on(stored_until(&db, character, |(played, _)| played >= 2));
    // The kill: every task ends where it stands.
    process.shutdown_timeout(common::WAIT);
    drop((server, client));
    let (left, out) = outside.block_on(stored(&db, character));
    assert!(!out, "vacuum guard: a killed server makes no final save");
    assert!(
        left >= saved,
        "a committed save stays: {left} after {saved}"
    );

    // The second process.
    outside.block_on(async {
        let server = start(&db, &url, OutageConfig::default()).await;
        let _client = enter(&server, &account, character).await;
        let (played, _) = stored_until(&db, character, |(played, _)| played > left).await;
        assert!(played > left, "it plays on from the stored state");
        let report = server.running.shutdown(StopCause::Requested).await;
        assert_eq!(report.unsaved_characters, Some(0));
        assert!(stored(&db, character).await.1);
        drop(db);
    });
}

/// The GM's two commands about held-back characters are there; the hold itself is proven in `ro-game`
/// (`save/crash.rs`, `world.rs`).
#[tokio::test]
async fn the_held_back_characters_can_be_listed_and_released() {
    let db = TestDb::pooled().await;
    seed(&db).await;
    seed_network(&db, Mode::Development).await;
    let server = start(&db, db.url(), OutageConfig::default()).await;
    let call = async |command: &str, args: Value| -> Value {
        reqwest::Client::new()
            .post(format!(
                "http://{}/cmd/{command}",
                server.running.admin_addr()
            ))
            .json(&json!({ "args": args }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap()
    };
    assert_eq!(
        call("held_characters", json!([])).await,
        json!({ "held": [] })
    );
    assert_eq!(
        call("release_character", json!(["7"])).await,
        json!({ "released": false })
    );
    server.running.shutdown(StopCause::Requested).await;
}

//! The Phase 1 wiring (plan Task 34): the boot order, the ports, World behind the login API, the
//! side services and the admin API, and the one shutdown path with its persistence drain (K94 P8,
//! P9, spec 11.4).
//!
//! Each test boots the whole server against its own database (`TestDb::pooled`, K100) with content
//! built in memory and every listener on loopback. Needs `RO_TEST_DB_URL` (a missing variable
//! fails the test, R-TEST-2).
//!
//! Time: the server runs on real sockets and a real database, so these tests cannot run on paused
//! tokio time (its auto-advance would fire every network timeout while a socket waits). The drain
//! deadline is configured at its minimum, 1 s; the tests assert what the shutdown did, never how
//! long it took (the persistence writer's own deadline tests run on paused time, ro-game).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

#[path = "wiring/account_panel.rs"]
mod account_panel;
#[path = "wiring/account_panel_2fa.rs"]
mod account_panel_2fa;
mod common;
#[path = "wiring/web_shop.rs"]
mod web_shop;

use std::collections::HashMap;
use std::sync::Arc;

use common::{DORION, ENDPOINT, ZoneClient, account_with_character, certs, config, content, seed};
use ro_db::test_support::TestDb;
use ro_db::{GameServerChange, ListenerService, PgCharacterRepo, PgGameServerRepo};
use ro_game::world::SessionAccount;
use ro_login::{WorldGateway, ZoneTicket};
use ro_protocol::CLIENT_BUILD;
use ro_server::boot::{BootError, BootStep, ContentSource, Running, boot_with};
use ro_server::config::Mode;
use ro_server::shutdown::StopCause;
use ro_server::tasks::GameTask;
use ro_server::wiring::{LoginGateway, SessionDirectory};
use ro_social::ActorDirectory;
use ro_util::credential::SessionKey;
use serde_json::{Value, json};

/// A booted server and what keeps its files alive.
struct Server {
    running: Running,
    _certs: common::Certs,
    _logs: tempfile::TempDir,
}

async fn start(db: &TestDb) -> Server {
    start_with(db, |_| {}).await
}

/// [`start`] with a change to the configuration.
async fn start_with(db: &TestDb, change: impl Fn(&mut ro_server::config::Config)) -> Server {
    seed(db).await;
    common::seed_network(db, Mode::Development).await;
    let certs = certs();
    let logs = tempfile::tempdir().unwrap();
    let running = common::boot_retrying(db, || {
        let mut cfg = config(db, Mode::Development, CLIENT_BUILD, logs.path(), &certs);
        change(&mut cfg);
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

/// Opens a session and selects the character through World, then logs in at the zone endpoint
/// as the client does; returns the client once the instance has taken the player.
async fn join(
    server: &Server,
    db: &TestDb,
    login: &str,
) -> (
    ro_db::AccountRow,
    ro_util::CharacterId,
    SessionKey,
    ZoneClient,
) {
    let (account, character) = account_with_character(db, login).await;
    let (key, client) = enter(server, &account, character).await;
    (account, character, key, client)
}

/// [`join`] for a character that exists.
async fn enter(
    server: &Server,
    account: &ro_db::AccountRow,
    character: ro_util::CharacterId,
) -> (SessionKey, ZoneClient) {
    let world = server.running.world();
    let key = world
        .open_session(SessionAccount::from(account))
        .await
        .unwrap();
    world.select(account.id, &key, character).await.unwrap();
    let zone = server.running.addrs().zone[0];
    let mut client = ZoneClient::connect(zone.tcp).await;
    client.login(account, character, key.as_str()).await;
    (key, client)
}

fn admin_url(server: &Server, path: &str) -> String {
    format!("http://{}{path}", server.running.admin_addr())
}

#[tokio::test]
async fn boot_starts_login_after_world_and_endpoints() {
    let db = TestDb::pooled().await;
    let server = start(&db).await;
    assert_eq!(
        server.running.boot_steps(),
        [
            BootStep::GameServer,
            BootStep::Content,
            BootStep::QuestScripts,
            BootStep::Persistence,
            BootStep::World,
            BootStep::Listeners,
            BootStep::Admin,
            BootStep::Instances,
            BootStep::ZoneEndpoints,
            BootStep::SideServices,
            BootStep::Login,
        ]
    );
    // The boot lines in the same order (K95).
    let lines = common::ring_lines("] boot: ");
    let at = |part: &str| {
        lines
            .iter()
            .position(|l| l.contains(part))
            .unwrap_or_else(|| panic!("no boot line {part:?}: {lines:#?}"))
    };
    assert!(at("game server loaded") < at("content loaded"));
    assert!(at("world started") < at("instances running"));
    assert!(at("instances running") < at("zone endpoints serving"));
    assert!(at("zone endpoints serving") < at("side services serving"));
    assert!(at("side services serving") < at("login API serving"));
    assert!(common::ring_lines("instance Dorion 1 running").len() == 1);

    // World knows the Dorion instance as channel 1 of its endpoint; the login API answers.
    let overview = server.running.world().overview().await.unwrap();
    assert_eq!(overview.instances.len(), 1);
    assert_eq!(overview.instances[0].zone_id, DORION.0);
    assert_eq!(overview.instances[0].endpoint_id, ENDPOINT.0);
    assert_eq!(overview.instances[0].channel, 1);
    let dev = server.running.addrs().login_dev.unwrap();
    let check = reqwest::get(format!("http://{dev}/check")).await.unwrap();
    assert_eq!(check.status(), 200);
    let report = server.running.shutdown(StopCause::Requested).await;
    assert_eq!(report.instances, 1);
}

#[tokio::test]
async fn port_in_use_names_the_service() {
    let db = TestDb::pooled().await;
    seed(&db).await;
    common::seed_network(&db, Mode::Development).await;
    let certs = certs();
    let logs = tempfile::tempdir().unwrap();
    let cfg = config(&db, Mode::Development, CLIENT_BUILD, logs.path(), &certs);
    let zone = common::zone_row(&db).await;
    let zone_tcp = std::net::SocketAddr::new(
        zone.listen_ip,
        u16::try_from(i64::from(zone.udp_port) + ro_protocol::facts::TCP_PORT_OFFSET).unwrap(),
    );
    // Another server (the Node prototype, K38) holds the login port of the login_tls row.
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port();
    let repo = PgGameServerRepo::new(db.pool().clone());
    let network = repo.network(common::SERVER_ID).await.unwrap().unwrap();
    let mut login = network
        .listeners
        .iter()
        .find(|l| l.service == ListenerService::LoginTls)
        .unwrap()
        .clone();
    login.port = port;
    common::change_rows(&db, GameServerChange::Listener(login)).await;
    let error = boot_with(cfg, ContentSource::Given(Box::new(content())))
        .await
        .err()
        .expect("the boot must fail");
    assert!(
        matches!(&error, BootError::Listen { service, addr, .. } if service == "login API" && addr.port() == port),
        "{error:?}"
    );
    let text = error.to_string();
    assert!(text.contains("login API"), "{text}");
    assert!(text.contains(&port.to_string()), "{text}");
    assert!(text.contains("EADDRINUSE"), "{text}");
    // Nothing of the failed boot keeps a socket: the zone endpoint's port is free again.
    let mut free = false;
    for _ in 0..50 {
        if std::net::TcpListener::bind(zone_tcp).is_ok() {
            free = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert!(free, "zone tcp port {zone_tcp} still bound");
}

#[tokio::test]
async fn admin_sessions_lists_the_joined_player() {
    let db = TestDb::pooled().await;
    let server = start(&db).await;
    let (account, character, _key, _client) = join(&server, &db, "Ali").await;

    let sessions: Value = reqwest::get(admin_url(&server, "/sessions"))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let list = sessions.as_array().unwrap();
    assert_eq!(list.len(), 1, "{sessions}");
    assert_eq!(list[0]["account_id"], json!(account.id.0));
    assert_eq!(list[0]["login_name"], json!("Ali"));
    assert_eq!(list[0]["session_live"], json!(true));
    assert_eq!(list[0]["character_id"], json!(character.0));
    assert_eq!(list[0]["instance_id"], json!(1));

    let instances: Value = reqwest::get(admin_url(&server, "/world/instances"))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(instances.as_array().unwrap().len(), 1, "{instances}");
    assert_eq!(instances[0]["zone_id"], json!(DORION.0));
    assert_eq!(instances[0]["channel"], json!(1));
    assert_eq!(instances[0]["players"], json!(1));
    server.running.shutdown(StopCause::Requested).await;
}

/// The exposition after a login and a joined player names nobody. The labels themselves are checked in
/// `ro-server::monitoring`; this is the proof on a running server.
#[tokio::test]
async fn metrics_hold_no_personal_data() {
    let db = TestDb::pooled().await;
    let server = start(&db).await;
    let (_account, _character, key, _client) = join(&server, &db, "Zeliha").await;
    let text = reqwest::get(admin_url(&server, "/metrics"))
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    // Vacuum guard: the player is in the numbers.
    assert!(
        text.lines()
            .any(|l| l.starts_with("ro_zone_tcp_logins_total")
                && l.contains("accepted")
                && !l.ends_with(" 0")),
        "{text}"
    );
    assert!(text.contains("ro_db_pool_connections"), "{text}");
    for private in ["Zeliha", "127.0.0.1", key.as_str()] {
        assert!(!text.contains(private), "/metrics holds {private:?}");
    }
    server.running.shutdown(StopCause::Requested).await;
}

#[tokio::test]
async fn admin_game_server_commands_write_the_rows_for_the_next_start() {
    let db = TestDb::pooled().await;
    let server = start(&db).await;
    let client = reqwest::Client::new();
    let command = |name: &str, args: Value| {
        client
            .post(admin_url(&server, &format!("/cmd/{name}")))
            .json(&json!({ "args": args }))
            .send()
    };

    // The view: the rows as stored, with the derived TCP port.
    let view: Value = reqwest::get(admin_url(&server, "/game-servers"))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(view.as_array().unwrap().len(), 1, "{view}");
    assert_eq!(view[0]["game_server_id"], json!(1));
    assert_eq!(view[0]["state"], json!("open"));
    let listeners = view[0]["listeners"].as_array().unwrap();
    assert_eq!(listeners.len(), 6, "{view}");
    let endpoint = &view[0]["zone_endpoints"][0];
    let udp = endpoint["udp_port"].as_i64().unwrap();
    assert_eq!(
        endpoint["tcp_port"].as_i64().unwrap(),
        udp + ro_protocol::facts::TCP_PORT_OFFSET
    );
    assert_eq!(
        endpoint["channels"],
        json!([{ "zone_id": DORION.0, "channel": 1 }])
    );

    // The LAN setup of the user (2026-12-10): bind every interface, advertise the LAN address.
    let answer = command(
        "game-server-zone-endpoint",
        json!(["1", "1", "listen_ip=0.0.0.0", "advertised_ip=192.168.1.103"]),
    )
    .await
    .unwrap();
    assert_eq!(answer.status(), 200);
    let answer: Value = answer.json().await.unwrap();
    assert_eq!(answer["applies"], json!("at the next start"), "{answer}");
    assert_eq!(
        answer["zone_endpoint"]["advertised_ip"],
        json!("192.168.1.103")
    );
    let row = common::zone_row(&db).await;
    assert_eq!(row.listen_ip.to_string(), "0.0.0.0");
    assert_eq!(row.advertised_ip.to_string(), "192.168.1.103");
    assert_eq!(i64::from(row.udp_port), udp, "not named, not changed");
    // Nothing is rebound: the running server still announces loopback.
    assert!(server.running.addrs().zone[0].announced.ip().is_loopback());
    assert_eq!(
        common::ring_lines("game server data changed").len(),
        1,
        "the audit line"
    );

    // The boot's rules guard every change; a refused change writes nothing.
    let refused = command(
        "game-server-zone-endpoint",
        json!(["1", "1", "advertised_ip=0.0.0.0"]),
    )
    .await
    .unwrap();
    assert_eq!(refused.status(), 422);
    let text = refused.text().await.unwrap();
    assert!(
        text.contains("advertised_ip 0.0.0.0 is unspecified"),
        "{text}"
    );
    assert_eq!(
        common::zone_row(&db).await.advertised_ip.to_string(),
        "192.168.1.103"
    );
    let chat = listeners
        .iter()
        .find(|l| l["service"] == json!("chat_auction"))
        .unwrap();
    let chat_id = chat["listener_id"].as_i64().unwrap().to_string();
    let refused = command(
        "game-server-listener",
        json!([chat_id, "advertised_host=192.168.1.103"]),
    )
    .await
    .unwrap();
    assert_eq!(refused.status(), 422);
    assert!(refused.text().await.unwrap().contains("advertised_host"));
    let moved = command(
        "game-server-listener",
        json!([chat_id, "listen_ip=0.0.0.0", "port=9443"]),
    )
    .await
    .unwrap();
    assert_eq!(moved.status(), 200);
    let moved: Value = moved.json().await.unwrap();
    assert_eq!(moved["listener"]["port"], json!(9443));
    assert_eq!(moved["listener"]["listen_ip"], json!("0.0.0.0"));
    assert_eq!(moved["applies"], json!("at the next start"));

    // The LAN public address of the pre-login ticket (Task 42) is a server column now.
    let lan = command("game-server-lan-public-ip", json!(["1", "203.0.113.6"]))
        .await
        .unwrap();
    assert_eq!(lan.status(), 200);
    let lan: Value = lan.json().await.unwrap();
    assert_eq!(lan["lan_public_ip"], json!("203.0.113.6"));
    assert_eq!(lan["applies"], json!("at the next start"));
    assert_eq!(
        command("game-server-lan-public-ip", json!(["1", "127.0.0.1"]))
            .await
            .unwrap()
            .status(),
        422,
        "loopback names no public address"
    );
    let view: Value = reqwest::get(admin_url(&server, "/game-servers"))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(view[0]["lan_public_ip"], json!("203.0.113.6"));
    // K374: NULL, the server's own number, until SQL sets it (no admin command changes it).
    assert_eq!(view[0]["crafting_recipe_list"], Value::Null);

    // Another server's rows are checked with its own process's rules: not from here.
    sqlx::raw_sql(
        "INSERT INTO game.game_server (game_server_id, name, shard_name) VALUES (2, 'Other', 'Other');
         INSERT INTO game.game_server_listener (game_server_id, service, listen_ip, port, tls)
         VALUES (2, 'clan', '127.0.0.1', 0, true);
         INSERT INTO game.game_server_zone_endpoint
             (game_server_id, endpoint_id, listen_ip, advertised_ip, udp_port, max_connections)
         VALUES (2, 1, '127.0.0.1', '127.0.0.1', 7000, 10)",
    )
    .execute(db.pool())
    .await
    .unwrap();
    let other_listener: i64 = sqlx::query_scalar(
        "SELECT listener_id FROM game.game_server_listener WHERE game_server_id = 2",
    )
    .fetch_one(db.pool())
    .await
    .unwrap();
    for (name, args) in [
        (
            "game-server-listener",
            json!([other_listener.to_string(), "port=9999"]),
        ),
        (
            "game-server-zone-endpoint",
            json!(["2", "1", "udp_port=7100"]),
        ),
        ("game-server-lan-public-ip", json!(["2", "203.0.113.6"])),
    ] {
        let refused = command(name, args).await.unwrap();
        assert_eq!(refused.status(), 422, "{name}");
        let text = refused.text().await.unwrap();
        assert!(
            text.contains("not the one this process runs"),
            "{name}: {text}"
        );
    }

    // Name and state.
    let renamed = command("game-server-name", json!(["1", "Rizeonline LAN"]))
        .await
        .unwrap();
    assert_eq!(renamed.status(), 200);
    let closed = command("game-server-state", json!(["1", "closed"]))
        .await
        .unwrap();
    assert_eq!(closed.status(), 200);
    assert_eq!(
        command("game-server-state", json!(["1", "shut"]))
            .await
            .unwrap()
            .status(),
        422
    );
    assert_eq!(
        command("game-server-name", json!(["3", "x"]))
            .await
            .unwrap()
            .status(),
        422,
        "no such server"
    );
    let stored = PgGameServerRepo::new(db.pool().clone())
        .servers()
        .await
        .unwrap();
    assert_eq!(stored[0].name, "Rizeonline LAN");
    assert_eq!(stored[0].state, ro_db::GameServerState::Closed);
    assert_eq!(
        common::ring_lines("game server data changed").len(),
        5,
        "one audit line per change"
    );
    server.running.shutdown(StopCause::Requested).await;
}

#[tokio::test]
async fn the_login_gateway_and_the_clan_directory_reach_world() {
    let db = TestDb::pooled().await;
    let server = start(&db).await;
    let (account, character) = account_with_character(&db, "Kaan").await;
    let zone = server.running.addrs().zone[0];
    let gateway = LoginGateway::new(
        server.running.world().clone(),
        HashMap::from([(ENDPOINT, zone.announced)]),
    );
    let key = gateway.open_session(&account).await.unwrap();
    assert_eq!(gateway.session(&key).await.unwrap(), account.id);
    // The ticket names the announced endpoint, the zone and channel 1 ("Dorion 1").
    let ticket = gateway.select(account.id, &key, character).await.unwrap();
    assert_eq!(
        ticket,
        ZoneTicket {
            zone_ip: zone.announced.ip(),
            zone_port: zone.udp.port(),
            zone: DORION,
            channel: 1,
            wire_zone: DORION,
        }
    );
    // The clan socket's directory resolves the selected character from the session key.
    let directory = SessionDirectory::new(
        server.running.world().clone(),
        Arc::new(PgCharacterRepo::new(db.pool().clone())),
    );
    let clan = directory
        .session_character(&ro_social::SessionKey::new(key.as_str().to_owned()))
        .await
        .expect("the session selected a character");
    assert_eq!((clan.id, clan.user_id), (character.0, account.id.0));
    assert_eq!(clan.name, "Kaan_hero");
    // P9-594: the auction socket's check asks the session alone.
    let plays = directory
        .session_plays(&ro_social::SessionKey::new(key.as_str().to_owned()), None)
        .await;
    assert_eq!(plays, Some(character.0));
    // After logout neither knows the key.
    gateway.logout(&key).await.unwrap();
    assert!(gateway.session(&key).await.is_err());
    assert_eq!(
        directory
            .session_plays(&ro_social::SessionKey::new(key.as_str().to_owned()), None)
            .await,
        None
    );
    assert!(
        directory
            .session_character(&ro_social::SessionKey::new(key.as_str().to_owned()))
            .await
            .is_none()
    );
    server.running.shutdown(StopCause::Requested).await;
}

/// r2-gm-auth-1 (K414 (4)): the login gateway has World hold the session of a login that waits for its 2FA code. No
/// check takes its key and the account's live session stays, until the gateway releases it; then it replaces the
/// live one, as a login does.
#[tokio::test]
async fn the_login_gateway_holds_a_2fa_session_until_it_is_released() {
    let db = TestDb::pooled().await;
    let server = start(&db).await;
    let (account, _) = account_with_character(&db, "Defne").await;
    let gateway = LoginGateway::new(server.running.world().clone(), HashMap::new());
    let live = gateway.open_session(&account).await.unwrap();
    let from = std::net::IpAddr::from([198, 51, 100, 7]);
    let held = gateway.hold_session_from(&account, from).await.unwrap();
    assert_eq!(
        gateway.session(&held).await,
        Err(ro_login::GatewayError::SessionRejected)
    );
    assert_eq!(
        gateway.session(&live).await.unwrap(),
        account.id,
        "the live session stays"
    );
    gateway.release_session(&held, Some(from)).await.unwrap();
    assert_eq!(gateway.session(&held).await.unwrap(), account.id);
    assert_eq!(
        gateway.session(&live).await,
        Err(ro_login::GatewayError::SessionRejected)
    );
    server.running.shutdown(StopCause::Requested).await;
}

/// Phase 6 Task 19: the one way of a punishment on a booted server. The caller is verified from the row of its
/// account at every call; a ban of a player that is online ends its connection and its session, and its next
/// login is refused until the ban is lifted.
#[tokio::test]
async fn a_player_cannot_punish_and_a_gm_bans_one_that_is_online() {
    let db = TestDb::pooled().await;
    let server = start(&db).await;
    let (account, character, key, mut client) = join(&server, &db, "Ali").await;
    let (gm, _) = account_with_character(&db, "Judge").await;
    let http = reqwest::Client::new();
    let command = async |name: &str, line: &str| {
        let args: Vec<&str> = line.split_whitespace().collect();
        let answer = http
            .post(admin_url(&server, &format!("/cmd/{name}")))
            .json(&json!({ "args": args }))
            .send()
            .await
            .unwrap();
        (
            answer.status().is_success(),
            answer.json::<Value>().await.unwrap(),
        )
    };
    let count = async || -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM game.character_punishment")
            .fetch_one(db.pool())
            .await
            .unwrap()
    };
    let rank = async |authority: i32| {
        sqlx::query("UPDATE game.account SET authority = $2 WHERE account_id = $1")
            .bind(gm.id.0)
            .bind(authority)
            .execute(db.pool())
            .await
            .unwrap();
    };
    let ban = format!("Judge account {} 1 60", account.id.0);
    // A player, a limited GM and a name nobody has.
    for authority in [1, 250] {
        rank(authority).await;
        assert!(!command("punish", &ban).await.0, "{authority}");
    }
    let nobody = ban.replace("Judge", "Nobody");
    assert!(!command("punish", &nobody).await.0);
    assert_eq!(count().await, 0);
    assert!(server.running.world().session_account(&key).await.is_ok());

    rank(0).await;
    let (is_done, answer) = command("punish", &ban).await;
    assert!(is_done, "{answer}");
    assert_eq!(answer["account_id"], json!(account.id.0));
    assert_eq!(count().await, 1);
    // The zone connection ends: everything on its way is read first.
    let closed = async { while client.recv().await.is_some() {} };
    tokio::time::timeout(std::time::Duration::from_secs(10), closed)
        .await
        .expect("the banned player is disconnected");
    let world = server.running.world();
    assert!(world.session_account(&key).await.is_err());
    let open = || world.open_session(SessionAccount::from(&account));
    assert!(matches!(
        open().await,
        Err(ro_game::world::WorldError::Punished)
    ));

    // A GM that is none any more lifts nothing.
    let pardon = format!("Judge {}", answer["punishment_id"]);
    rank(1).await;
    assert!(!command("pardon", &pardon).await.0);
    rank(0).await;
    assert!(command("pardon", &pardon).await.0);
    let key = open().await.unwrap();
    world.select(account.id, &key, character).await.unwrap();
    // Every order is in the audit log, the refused ones too.
    let about = |line: &&String| line.contains(&format!("gm_account_id={} ", gm.id.0));
    let given = common::ring_lines("punishment changed");
    assert_eq!(given.iter().filter(about).count(), 2);
    let refused = common::ring_lines("punishment not changed");
    assert_eq!(refused.iter().filter(about).count(), 3);
    server.running.shutdown(StopCause::Requested).await;
}

/// K413 (3), review auth-web-3: the admin route `event_ban` answers the events left as stored. A second, smaller ban
/// leaves the larger one standing, and the answer names that one, not the number the GM typed.
#[tokio::test]
async fn an_event_ban_answers_the_events_left_that_stand() {
    let db = TestDb::pooled().await;
    let server = start(&db).await;
    let (_, character) = account_with_character(&db, "Ali").await;
    let (gm, _) = account_with_character(&db, "Judge").await;
    sqlx::query("UPDATE game.account SET authority = 0 WHERE account_id = $1")
        .bind(gm.id.0)
        .execute(db.pool())
        .await
        .unwrap();
    let http = reqwest::Client::new();
    let ban = async |events: u8| {
        let line = format!("Judge {} {events} sabotaged the war", character.0);
        let args: Vec<&str> = line.split_whitespace().collect();
        let answer = http
            .post(admin_url(&server, "/cmd/event_ban"))
            .json(&json!({ "args": args }))
            .send()
            .await
            .unwrap();
        assert!(answer.status().is_success(), "{events}");
        answer.json::<Value>().await.unwrap()
    };
    let first = ban(5).await;
    assert_eq!(first["character_id"], json!(character.0));
    assert_eq!(first["events_left"], json!(5));
    let second = ban(3).await;
    assert_eq!(second["character_id"], json!(character.0));
    assert_eq!(second["events_left"], json!(5), "the larger ban stands");
    let left: i16 = sqlx::query_scalar(
        "SELECT events_left FROM game.character_event_ban_by_count WHERE character_id = $1",
    )
    .bind(character.0)
    .fetch_one(db.pool())
    .await
    .unwrap();
    assert_eq!(left, 5);
    server.running.shutdown(StopCause::Requested).await;
}

#[tokio::test]
async fn shutdown_drains_persistence_before_exit() {
    let db = TestDb::pooled().await;
    let server = start(&db).await;
    let (_account, character, _key, mut client) = join(&server, &db, "Ali").await;
    let report = server.running.shutdown(StopCause::CtrlC).await;
    assert_eq!(report.cause, StopCause::CtrlC);
    assert_eq!((report.instances_stopped, report.instances), (1, 1));
    assert_eq!(report.unsaved_characters, Some(0));
    // The player's final save is committed: the character has a logout time now.
    let saved: bool = sqlx::query_scalar(
        "SELECT logged_out_at IS NOT NULL FROM game.character WHERE character_id = $1",
    )
    .bind(character.0)
    .fetch_one(db.pool())
    .await
    .unwrap();
    assert!(saved, "final save committed");
    // The instance closed the connection.
    while client.recv().await.is_some() {}
    // The steps in the documented order, the drain before the end (K94 P9, spec 11.4).
    let lines = common::ring_lines("] shutdown: ");
    let at = |part: &str| {
        lines
            .iter()
            .position(|l| l.contains(part))
            .unwrap_or_else(|| panic!("no shutdown line {part:?}: {lines:#?}"))
    };
    assert!(at("shutdown requested") < at("stopping login"));
    assert!(at("stopping login") < at("stopping the instances"));
    assert!(at("stopping the instances") < at("draining the persistence queue"));
    assert!(at("draining the persistence queue") < at("persistence drained"));
    assert!(at("persistence drained") < at("world stopped"));
    assert!(at("world stopped") < at("stopping the admin API"));
    assert!(at("stopping the admin API") < at("shutdown complete"));
}

#[tokio::test]
async fn shutdown_with_the_database_down_ends_at_the_deadline_and_logs_unsaved_characters() {
    let db = TestDb::pooled().await;
    // The deadline is what ends this drain: its minimum keeps the test short.
    let server = start_with(&db, |cfg| {
        cfg.persistence.drain_deadline_s = std::num::NonZeroU64::MIN;
    })
    .await;
    let (_account, character, _key, _client) = join(&server, &db, "Ali").await;
    // The database goes away: every save fails as unreachable and is retried (spec 11.4).
    server.running.pool().close().await;
    server.running.writer_pool().close().await;
    let report = server.running.shutdown(StopCause::Terminate).await;
    assert_eq!(report.instances_stopped, 1);
    assert_eq!(report.unsaved_characters, Some(1), "{report:?}");
    // The character is named at `error` (id and job kind, never values).
    let unsaved = common::ring_lines(&format!("character_id={}", character.0));
    assert!(
        unsaved
            .iter()
            .any(|l| l.contains("[error]") && l.contains("final_save")),
        "{unsaved:#?}"
    );
    assert_eq!(common::ring_lines("shutdown: shutdown complete").len(), 1);
}

#[tokio::test]
async fn second_signal_does_not_rerun_shutdown() {
    let db = TestDb::pooled().await;
    let server = start(&db).await;
    let latch = server.running.latch().clone();
    let run = tokio::spawn(server.running.run());
    assert!(
        latch.request(StopCause::CtrlC),
        "the first signal starts it"
    );
    assert!(
        !latch.request(StopCause::CtrlC),
        "a second Ctrl+C changes nothing"
    );
    assert!(!latch.request(StopCause::Terminate));
    let report = run.await.unwrap();
    assert_eq!(report.cause, StopCause::CtrlC);
    assert!(!latch.request(StopCause::ConsoleClose));
    assert_eq!(common::ring_lines("shutdown: shutdown requested").len(), 1);
    assert_eq!(common::ring_lines("shutdown: shutdown complete").len(), 1);
    assert_eq!(
        common::ring_lines("the shutdown is already running").len(),
        3,
        "every later request is logged"
    );
}

#[tokio::test]
async fn admin_shutdown_uses_the_same_path() {
    let db = TestDb::pooled().await;
    let server = start(&db).await;
    let url = admin_url(&server, "/cmd/shutdown");
    let latch = server.running.latch().clone();
    let run = tokio::spawn(server.running.run());
    let answer: Value = reqwest::Client::new()
        .post(&url)
        .json(&json!({ "args": [] }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(answer, json!({ "shutdown": "started" }));
    let report = run.await.unwrap();
    assert_eq!(report.cause, StopCause::AdminCommand);
    assert_eq!(latch.requested(), Some(StopCause::AdminCommand));
    // The same steps as a signal's shutdown, once.
    let requested = common::ring_lines("shutdown: shutdown requested");
    assert_eq!(requested.len(), 1, "{requested:#?}");
    assert!(requested[0].contains("admin_command"), "{requested:#?}");
    assert_eq!(common::ring_lines("shutdown: persistence drained").len(), 1);
    assert_eq!(common::ring_lines("shutdown: shutdown complete").len(), 1);
}

#[tokio::test]
async fn shutdown_completes_while_a_database_connection_is_held() {
    // Closing a pool waits for every connection; one held by a query against a database that
    // stopped answering would hold it for ever. The close is bounded (POOL_CLOSE_LIMIT).
    let db = TestDb::pooled().await;
    let server = start(&db).await;
    let pool = server.running.pool().clone();
    let held = pool.acquire().await.unwrap();
    let report = tokio::time::timeout(
        ro_server::shutdown::POOL_CLOSE_LIMIT + common::WAIT,
        server.running.shutdown(StopCause::Requested),
    )
    .await
    .expect("the shutdown ends although a connection is held");
    assert_eq!(report.unsaved_characters, Some(0));
    assert_eq!(
        common::ring_lines("database pool did not close in time").len(),
        1
    );
    assert_eq!(common::ring_lines("shutdown: shutdown complete").len(), 1);
    drop(held);
}

/// Area review I-1: a task the server cannot run without ends by itself; the server logs it, saves
/// what can be saved and stops with an error.
#[tokio::test]
async fn the_end_of_a_needed_task_starts_the_shutdown() {
    for (task, saved) in [
        (GameTask::World, true),
        (GameTask::Login, true),
        (GameTask::SideServices, true),
        (GameTask::ZoneEndpoint, true),
        // Without its writer nothing can be saved any more.
        (GameTask::PersistenceWriter, false),
    ] {
        let db = TestDb::pooled().await;
        let server = start(&db).await;
        let (_account, character, _key, _client) = join(&server, &db, "Ali").await;
        let latch = server.running.latch().clone();
        server.running.abort_task(task);
        let report = tokio::time::timeout(common::WAIT, server.running.run())
            .await
            .unwrap_or_else(|_| panic!("the server runs on without {task:?}"));
        assert_eq!(report.cause, StopCause::TaskEnded(task));
        assert_eq!(latch.requested(), Some(StopCause::TaskEnded(task)));
        assert!(report.failure().is_some(), "{task:?}");
        assert_eq!(report.instances_stopped, 1, "{task:?}");
        assert_eq!(report.unsaved_characters, saved.then_some(0), "{task:?}");
        let logged_out: bool = sqlx::query_scalar(
            "SELECT logged_out_at IS NOT NULL FROM game.character WHERE character_id = $1",
        )
        .bind(character.0)
        .fetch_one(db.pool())
        .await
        .unwrap();
        assert_eq!(logged_out, saved, "{task:?}");
        let lines = common::ring_lines(&format!("task=\"{}\"", task.as_str()));
        assert!(
            lines.iter().any(|l| l.contains("[error]")),
            "{task:?}: {lines:#?}"
        );
    }
}

/// Area review I-2: the persistence writer has connections of its own, so a save does not wait behind
/// the web calls that hold every other connection.
#[tokio::test]
async fn a_save_does_not_wait_for_the_connections_of_other_callers() {
    let db = TestDb::pooled().await;
    let server = start_with(&db, |cfg| {
        cfg.persistence.drain_deadline_s = std::num::NonZeroU64::MIN;
    })
    .await;
    let (_account, _character, _key, _client) = join(&server, &db, "Ali").await;
    let pool = server.running.pool().clone();
    let mut held = Vec::new();
    for _ in 0..pool.options().get_max_connections() {
        held.push(pool.acquire().await.unwrap());
    }
    assert!(pool.try_acquire().is_none(), "vacuum guard: none is free");
    let report = server.running.shutdown(StopCause::Requested).await;
    assert_eq!(report.unsaved_characters, Some(0));
    drop(held);
}

/// Area review M-6: the shop's host is served once its folder is set, and is the login API's like any
/// other host without one.
#[tokio::test]
async fn the_web_shop_is_served_only_with_a_folder() {
    let folder = tempfile::tempdir().unwrap();
    for (dir, status) in [(None, 404), (Some(folder.path().to_owned()), 403)] {
        let db = TestDb::pooled().await;
        let server = start_with(&db, |cfg| {
            cfg.web_shop_dir = dir.clone().unwrap_or_default();
        })
        .await;
        let addr = server.running.addrs().login_dev.unwrap();
        let answer = reqwest::Client::new()
            .get(format!("http://{addr}/"))
            .header("host", "shop.riseonlineworld.com")
            .send()
            .await
            .unwrap();
        assert_eq!(answer.status(), status, "{dir:?}");
        server.running.shutdown(StopCause::Requested).await;
        // The ring is the process's: the first round alone logs the line.
        assert_eq!(common::ring_lines("the web shop is off").len(), 1);
    }
}

/// Re-review N-2: when two tasks end together, both are named, not only the one that is seen first.
#[tokio::test]
async fn every_task_that_ended_before_the_shutdown_is_logged() {
    let db = TestDb::pooled().await;
    let server = start(&db).await;
    for task in [GameTask::World, GameTask::Login, GameTask::ZoneEndpoint] {
        server.running.abort_task(task);
    }
    let report = tokio::time::timeout(common::WAIT, server.running.run())
        .await
        .unwrap();
    assert!(matches!(report.cause, StopCause::TaskEnded(_)));
    let lines = common::ring_lines("a task the server cannot run without ended by itself");
    for task in ["world", "login", "zone_endpoint"] {
        let named = format!("task=\"{task}\"");
        let count = lines.iter().filter(|l| l.contains(&named)).count();
        assert_eq!(count, 1, "{task}: {lines:#?}");
    }
    assert_eq!(lines.len(), 3, "{lines:#?}");
}

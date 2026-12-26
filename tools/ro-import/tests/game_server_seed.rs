//! The development game-server rows of `ro-import import` (decision K116): written only into an
//! empty `game.game_server`, never over an existing row. Needs `RO_TEST_DB_URL` (missing: red,
//! R-TEST-2).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use std::net::{IpAddr, Ipv4Addr};

use ro_db::test_support::TestDb;
use ro_db::{
    ChangeOutcome, EndpointZone, GameServerChange, GameServerState, ListenerService,
    PgGameServerRepo, ReplacedRows,
};
use ro_import::game_server_rows::{Written, parse_rows, write_rows};
use ro_import::seed::{
    DEVELOPMENT_SERVER_ID, DEVELOPMENT_SERVER_NAME, development_game_server, seed_game_server,
};
use ro_protocol::facts;

const LOOPBACK: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

#[test]
fn the_development_rows_carry_todays_ports_on_loopback() {
    let seed = development_game_server();
    assert_eq!(seed.server.id, 1, "K91 (8)");
    assert_eq!(seed.server.name, "Rizeonline");
    assert_eq!(seed.server.state, GameServerState::Open);
    assert_eq!(
        seed.server.lan_public_ip, None,
        "Task 42 workaround: unset by default"
    );
    assert_eq!(
        seed.server.crafting_recipe_list, None,
        "K374: the development server offers the list of its own number"
    );
    let ports = |service: ListenerService| {
        seed.listeners
            .iter()
            .filter(|l| l.service == service)
            .map(|l| i64::from(l.port))
            .collect::<Vec<_>>()
    };
    // vacuum guard: every service has its row
    assert_eq!(seed.listeners.len(), 9);
    assert_eq!(ports(ListenerService::LoginTls), [443]);
    assert_eq!(ports(ListenerService::LoginDev), [9200]);
    assert_eq!(
        ports(ListenerService::ChatAuction),
        [facts::SOCKETIO_CHAT_PORT, facts::SOCKETIO_CHAT_PORT_ALT]
    );
    assert_eq!(
        ports(ListenerService::Clan),
        [facts::SOCKETIO_CLAN_PORT, facts::SOCKETIO_CLAN_PORT_ALT]
    );
    assert_eq!(
        ports(ListenerService::ClanHttp),
        [facts::SOCKETIO_CLAN_HTTP_PORT]
    );
    assert_eq!(
        ports(ListenerService::Subevent),
        [facts::SOCKETIO_SUBEVENT_PORT]
    );
    assert_eq!(
        ports(ListenerService::GameEvents),
        [facts::SOCKETIO_GAME_EVENTS_PORT]
    );
    for listener in &seed.listeners {
        assert_eq!(listener.listen_ip, LOOPBACK, "{:?}", listener.service);
        assert_eq!(listener.advertised_host, None, "catalog hosts");
        // The plain-HTTP listener is written disabled: production refuses an enabled one, and
        // the seed must boot there too.
        assert_eq!(
            listener.enabled,
            listener.service != ListenerService::LoginDev,
            "{:?}",
            listener.service
        );
        let plain = matches!(
            listener.service,
            ListenerService::LoginDev | ListenerService::GameEvents
        );
        assert_eq!(listener.tls, !plain, "{:?}", listener.service);
    }
    // The Phase 2 zones (K113 Q6, Task 24): Dorion channels 1 and 2, Lunaskar, Protean and Death
    // Valley, and the Phase 5 zones Haddar, Hagard, Narungard, Arden Valley and Narun Tower (K219) and the closed
    // zones of Task 5b (Exile Island, Sevenfold, the dungeons and arenas; K271 (2)), one endpoint each, ZonePort =
    // the wire zone number, TCP = UDP + 20000.
    let endpoints: Vec<(i32, u16, i64, i32, u16)> = seed
        .zone_endpoints
        .iter()
        .map(|e| {
            assert_eq!(e.listen_ip, LOOPBACK, "endpoint {}", e.endpoint_id);
            assert_eq!(e.advertised_ip, LOOPBACK, "endpoint {}", e.endpoint_id);
            assert!(e.enabled);
            let [zone] = e.zones.as_slice() else {
                panic!("endpoint {} serves {:?}", e.endpoint_id, e.zones)
            };
            (
                e.endpoint_id,
                e.udp_port,
                i64::from(e.udp_port) + facts::TCP_PORT_OFFSET,
                zone.zone_id,
                zone.channel,
            )
        })
        .collect();
    assert_eq!(
        endpoints,
        [
            (1, 7000, 27_000, 7000, 1),
            (2, 7001, 27_001, 7000, 2),
            (3, 2000, 22_000, 2000, 1),
            (4, 1000, 21_000, 1000, 1),
            (5, 6000, 26_000, 6000, 1),
            (6, 3000, 23_000, 3000, 1),
            (7, 4000, 24_000, 4000, 1),
            (8, 5000, 25_000, 5000, 1),
            (9, 3500, 23_500, 3500, 1),
            (10, 19_000, 39_000, 19_000, 1),
            // Phase 5 Task 5b: Exile Island and Sevenfold, then the closed dungeons and arenas (content 0310,
            // K271 (2))
            (11, 5500, 25_500, 5500, 1),
            (12, 7500, 27_500, 7500, 1),
            (20, 2500, 22_500, 2500, 1),
            (21, 8000, 28_000, 8000, 1),
            (22, 8500, 28_500, 8500, 1),
            (23, 9000, 29_000, 9000, 1),
            (24, 15_000, 35_000, 15_000, 1),
            (25, 16_500, 36_500, 16_500, 1),
            (26, 17_000, 37_000, 17_000, 1),
            (27, 17_500, 37_500, 17_500, 1),
            (28, 10_000, 30_000, 10_000, 1),
            (29, 11_000, 31_000, 11_000, 1),
            (30, 12_000, 32_000, 12_000, 1),
            (31, 13_000, 33_000, 13_000, 1),
            (32, 18_000, 38_000, 18_000, 1),
            // K316: Dragon's Lair on its guessed level
            (33, 15_500, 35_500, 15_500, 1),
            // K349: the Snowball War, its row channel 6 as recorded
            (34, 18_501, 38_501, 18_501, 6),
        ]
    );
}

#[tokio::test]
async fn the_seed_never_overwrites_an_existing_row() {
    let db = TestDb::pooled().await;
    let repo = PgGameServerRepo::new(db.pool().clone());
    assert!(seed_game_server(db.pool()).await.unwrap(), "empty table");
    let seeded = repo.network(DEVELOPMENT_SERVER_ID).await.unwrap().unwrap();
    assert_eq!(seeded.server.name, DEVELOPMENT_SERVER_NAME);
    assert_eq!(seeded.listeners.len(), 9);
    assert_eq!(seeded.zone_endpoints.len(), 27);
    assert_eq!(
        seeded.zone_endpoints[1].zones,
        [EndpointZone {
            zone_id: 7000,
            channel: 2
        }],
        "Dorion channel 2 is stored with its channel number"
    );

    // The operator's LAN setup (user, 2026-12-10).
    let mut zone = seeded.zone_endpoints[0].clone();
    zone.listen_ip = IpAddr::V4(Ipv4Addr::UNSPECIFIED);
    zone.advertised_ip = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 103));
    for change in [
        GameServerChange::ZoneEndpoint(zone.clone()),
        GameServerChange::Name("Mine".to_owned()),
    ] {
        let outcome = repo
            .change(DEVELOPMENT_SERVER_ID, move |_| Ok::<_, String>(change))
            .await
            .unwrap();
        assert!(
            matches!(outcome, ChangeOutcome::Changed { .. }),
            "{outcome:?}"
        );
    }

    assert!(
        !seed_game_server(db.pool()).await.unwrap(),
        "a second import writes nothing"
    );
    let kept = repo.network(DEVELOPMENT_SERVER_ID).await.unwrap().unwrap();
    assert_eq!(kept.server.name, "Mine");
    assert_eq!(kept.zone_endpoints[0], zone);
    assert_eq!(kept.listeners, seeded.listeners);
    assert_eq!(repo.servers().await.unwrap().len(), 1);
}

#[tokio::test]
async fn a_rows_file_goes_into_an_empty_table_or_replaces_its_server() {
    let db = TestDb::pooled().await;
    let repo = PgGameServerRepo::new(db.pool().clone());
    let file = |udp: u16, lan: &str| {
        parse_rows(&format!(
            "[server]\nid = 1\nname = \"Rizeonline\"\nshard_name = \"Rizeonline\"\n{lan}\
             [[listener]]\nservice = \"login_tls\"\nlisten_ip = \"0.0.0.0\"\nport = 443\n\
             [[listener]]\nservice = \"clan\"\nlisten_ip = \"0.0.0.0\"\nport = 2096\n\
             [[zone_endpoint]]\nendpoint_id = 1\nlisten_ip = \"0.0.0.0\"\n\
             advertised_ip = \"192.168.1.103\"\nudp_port = {udp}\n\
             channels = [{{ zone_id = 7000, channel = 1 }}]\n"
        ))
        .unwrap()
    };
    // The seed exists: without --replace nothing is written.
    assert!(seed_game_server(db.pool()).await.unwrap());
    assert_eq!(
        write_rows(db.pool(), &file(7000, ""), false).await.unwrap(),
        Written::RowsExist
    );
    assert_eq!(
        repo.network(1).await.unwrap().unwrap().listeners.len(),
        9,
        "the seed stays"
    );
    // --replace swaps every row of server 1, the LAN public address included (Task 42), and says
    // what it deleted: the seed's rows (G-Q-65).
    let seed = development_game_server();
    let lan = "lan_public_ip = \"203.0.113.6\"\n";
    assert_eq!(
        write_rows(db.pool(), &file(7100, lan), true).await.unwrap(),
        Written::Replaced(ReplacedRows {
            servers: 1,
            listeners: 9,
            zone_endpoints: 27,
            channels: 27,
        })
    );
    // vacuum guard: those are the seed's counts (`DEVELOPMENT_ZONES`: 27 endpoints of one channel each since
    // K316 serves Dragon's Lair 15500 and K349 the Snowball War 18501)
    assert_eq!(
        (
            seed.listeners.len(),
            seed.zone_endpoints.len(),
            seed.zone_endpoints
                .iter()
                .map(|e| e.zones.len())
                .sum::<usize>()
        ),
        (9, 27, 27)
    );
    let replaced = repo.network(1).await.unwrap().unwrap();
    assert_eq!(replaced.listeners.len(), 2);
    assert_eq!(replaced.zone_endpoints.len(), 1);
    assert_eq!(replaced.zone_endpoints[0].udp_port, 7100);
    assert_eq!(
        replaced.zone_endpoints[0].advertised_ip.to_string(),
        "192.168.1.103"
    );
    assert_eq!(
        replaced
            .server
            .lan_public_ip
            .map(|ip| ip.to_string())
            .as_deref(),
        Some("203.0.113.6")
    );
    // Clearing it through a change.
    let outcome = repo
        .change(1, |_| Ok::<_, String>(GameServerChange::LanPublicIp(None)))
        .await
        .unwrap();
    assert!(
        matches!(outcome, ChangeOutcome::Changed { .. }),
        "{outcome:?}"
    );
    assert_eq!(
        repo.network(1).await.unwrap().unwrap().server.lan_public_ip,
        None
    );
}

/// The SQL block of `docs/tools/game-servers.md`, section "`zones` in an existing development database".
fn documented_sql(zones: &str) -> String {
    let doc = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/tools/game-servers.md"),
    )
    .unwrap();
    let section = doc
        .split(&format!("## {zones} in an existing development database"))
        .nth(1)
        .expect("the section");
    let block = section.split("```sql\n").nth(1).expect("its SQL block");
    block.split("```").next().unwrap().to_owned()
}

#[tokio::test]
async fn the_documented_sql_completes_an_old_seed_and_may_run_again() {
    let db = TestDb::pooled().await;
    let repo = PgGameServerRepo::new(db.pool().clone());
    // A database seeded before Task 24: server 1 with Dorion channel 1 only; the operator has
    // already added endpoint 2 by hand.
    let full = development_game_server();
    let mut old = full.clone();
    old.zone_endpoints.truncate(2);
    assert!(repo.insert_if_empty(&old).await.unwrap());
    for (zones, endpoints) in [
        ("Phase 2 zones", 5),
        ("Haddar and Hagard", 7),
        ("Narun Tower", 8),
        ("Narungard and Arden Valley", 10),
        ("Exile Island and Sevenfold", 12),
        // K316 serves Dragon's Lair 15500 too
        ("The closed zones", 26),
        // K349: the Snowball War on endpoint 34, channel 6
        ("The Snowball War", 27),
    ] {
        let sql = documented_sql(zones);
        assert!(
            sql.contains("INSERT INTO game.game_server_zone_endpoint"),
            "vacuum guard: {sql}"
        );
        for run in 0..2 {
            sqlx::raw_sql(sqlx::AssertSqlSafe(sql.clone()))
                .execute(db.pool())
                .await
                .unwrap_or_else(|e| panic!("{zones}, run {run}: {e}"));
        }
        let rows = repo.network(DEVELOPMENT_SERVER_ID).await.unwrap().unwrap();
        assert_eq!(rows.zone_endpoints.len(), endpoints, "{zones}");
    }
    let rows = repo.network(DEVELOPMENT_SERVER_ID).await.unwrap().unwrap();
    assert_eq!(rows.zone_endpoints, full.zone_endpoints);
}

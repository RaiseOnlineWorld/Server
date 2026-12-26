//! The game-server repository (decision K116, migration game 0012): seed only into an empty table,
//! load in order with the channels, change one server at a time under its row lock (no lost update,
//! no combination of changes that only together break a rule), write only the changed columns.
//! Needs `RO_TEST_DB_URL` (missing: red, R-TEST-2).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::time::Duration;

use ro_db::test_support::TestDb;
use ro_db::{
    ChangeOutcome, DbError, EndpointZone, GameServerChange, GameServerNetwork, GameServerRow,
    GameServerState, ListenerService, NewGameServer, NewListener, PgGameServerRepo,
    ZoneEndpointRow,
};

const LOOPBACK: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);
const ANY: IpAddr = IpAddr::V4(Ipv4Addr::UNSPECIFIED);

fn listener(service: ListenerService, port: u16, sort_order: i32) -> NewListener {
    NewListener {
        service,
        listen_ip: LOOPBACK,
        port,
        advertised_host: None,
        tls: !matches!(
            service,
            ListenerService::LoginDev | ListenerService::GameEvents
        ),
        enabled: true,
        sort_order,
    }
}

fn zone(zone_id: i32, channel: u16) -> EndpointZone {
    EndpointZone { zone_id, channel }
}

fn endpoint(endpoint_id: i32, udp_port: u16, zones: Vec<EndpointZone>) -> ZoneEndpointRow {
    ZoneEndpointRow {
        endpoint_id,
        listen_ip: LOOPBACK,
        advertised_ip: LOOPBACK,
        udp_port,
        max_connections: 4096,
        enabled: true,
        zones,
    }
}

fn server(id: i32, name: &str) -> NewGameServer {
    NewGameServer {
        server: GameServerRow {
            id,
            name: name.to_owned(),
            shard_name: "Shard".to_owned(),
            state: GameServerState::Open,
            sort_order: 0,
            lan_public_ip: None,
            crafting_recipe_list: None,
        },
        listeners: vec![
            // inserted out of order: the load orders by service, sort order, port
            listener(ListenerService::ChatAuction, 8444, 1),
            listener(ListenerService::ChatAuction, 8443, 0),
            listener(ListenerService::LoginTls, 443, 0),
            listener(ListenerService::GameEvents, 3492, 0),
        ],
        // Dorion channel 2 on its own endpoint (K113 Q2); endpoint 1 also serves Lunaskar 1.
        zone_endpoints: vec![
            endpoint(2, 7001, vec![zone(7000, 2)]),
            endpoint(1, 7000, vec![zone(7000, 1), zone(2000, 1)]),
        ],
    }
}

/// Applies `change` to server 1 and expects it committed.
async fn changed(repo: &PgGameServerRepo, change: GameServerChange) {
    let outcome = repo
        .change(1, |_| Ok::<_, String>(change.clone()))
        .await
        .unwrap();
    assert!(
        matches!(outcome, ChangeOutcome::Changed { .. }),
        "{outcome:?}"
    );
}

#[tokio::test]
async fn the_seed_goes_only_into_an_empty_table() {
    let db = TestDb::pooled().await;
    let repo = PgGameServerRepo::new(db.pool().clone());
    // vacuum guard: the migrations seed no server (production has no seed)
    assert!(repo.servers().await.unwrap().is_empty());
    assert!(repo.insert_if_empty(&server(1, "First")).await.unwrap());
    changed(&repo, GameServerChange::Name("Renamed".to_owned())).await;
    // a second seed, even of another id, changes nothing
    assert!(!repo.insert_if_empty(&server(1, "First")).await.unwrap());
    assert!(!repo.insert_if_empty(&server(2, "Second")).await.unwrap());
    let servers = repo.servers().await.unwrap();
    assert_eq!(servers.len(), 1);
    assert_eq!(servers[0].name, "Renamed");
    assert_eq!(repo.network(1).await.unwrap().unwrap().listeners.len(), 4);
}

#[tokio::test]
async fn a_network_loads_in_order_with_its_channels() {
    let db = TestDb::pooled().await;
    let repo = PgGameServerRepo::new(db.pool().clone());
    assert!(repo.insert_if_empty(&server(5, "Five")).await.unwrap());
    assert_eq!(repo.network(6).await.unwrap(), None);
    let network = repo.network(5).await.unwrap().unwrap();
    assert_eq!(network.server.id, 5);
    assert_eq!(network.server.shard_name, "Shard");
    assert_eq!(network.server.state, GameServerState::Open);
    let listeners: Vec<_> = network
        .listeners
        .iter()
        .map(|l| (l.service, l.port, l.tls))
        .collect();
    assert_eq!(
        listeners,
        [
            (ListenerService::ChatAuction, 8443, true),
            (ListenerService::ChatAuction, 8444, true),
            (ListenerService::GameEvents, 3492, false),
            (ListenerService::LoginTls, 443, true),
        ]
    );
    assert!(network.listeners.iter().all(|l| l.listen_ip == LOOPBACK));
    assert!(
        network
            .listeners
            .iter()
            .all(|l| l.advertised_host.is_none())
    );
    // Channels ordered by zone, then channel, with their channel numbers.
    assert_eq!(
        network.zone_endpoints,
        [
            endpoint(1, 7000, vec![zone(2000, 1), zone(7000, 1)]),
            endpoint(2, 7001, vec![zone(7000, 2)])
        ]
    );
    let all = repo.networks().await.unwrap();
    assert_eq!(all, [network]);
}

#[tokio::test]
async fn a_channel_of_a_zone_is_served_by_one_endpoint_only() {
    let db = TestDb::pooled().await;
    let repo = PgGameServerRepo::new(db.pool().clone());
    let mut twice = server(1, "One");
    twice.zone_endpoints[0].zones = vec![zone(7000, 1)];
    let error = repo.insert_if_empty(&twice).await.unwrap_err();
    assert!(
        error
            .to_string()
            .contains("game_server_endpoint_zone_channel_key"),
        "{error}"
    );
    let mut zero = server(1, "One");
    zero.zone_endpoints[0].zones = vec![zone(7000, 0)];
    let error = repo.insert_if_empty(&zero).await.unwrap_err();
    assert!(
        error
            .to_string()
            .contains("game_server_endpoint_zone_channel_check"),
        "{error}"
    );
    assert!(
        repo.servers().await.unwrap().is_empty(),
        "nothing left behind"
    );
}

#[tokio::test]
async fn a_change_writes_only_the_named_columns() {
    let db = TestDb::pooled().await;
    let repo = PgGameServerRepo::new(db.pool().clone());
    assert!(repo.insert_if_empty(&server(1, "One")).await.unwrap());
    let before = repo.network(1).await.unwrap().unwrap();

    let mut chat = before.listeners[0].clone();
    chat.listen_ip = ANY;
    chat.port = 9443;
    chat.advertised_host = Some("chat.example.test".to_owned());
    chat.tls = false; // never written
    changed(&repo, GameServerChange::Listener(chat.clone())).await;

    let mut zone_row = before.zone_endpoints[0].clone();
    zone_row.listen_ip = ANY;
    zone_row.advertised_ip = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 103));
    zone_row.udp_port = 7100;
    zone_row.max_connections = 1; // never written
    zone_row.zones = vec![]; // never written
    changed(&repo, GameServerChange::ZoneEndpoint(zone_row.clone())).await;

    changed(&repo, GameServerChange::Name("New name".to_owned())).await;
    changed(&repo, GameServerChange::State(GameServerState::Closed)).await;

    let after = repo.network(1).await.unwrap().unwrap();
    assert_eq!(after.server.name, "New name");
    assert_eq!(after.server.state, GameServerState::Closed);
    let row = after.listeners.iter().find(|l| l.id == chat.id).unwrap();
    assert_eq!(row.listen_ip, ANY);
    assert_eq!(row.port, 9443);
    assert_eq!(row.advertised_host.as_deref(), Some("chat.example.test"));
    assert!(row.tls, "tls is never written");
    assert_eq!(
        after.listeners.iter().filter(|l| **l != *row).count(),
        3,
        "the other listeners stay"
    );
    let endpoint = &after.zone_endpoints[0];
    assert_eq!(endpoint.listen_ip, ANY);
    assert_eq!(endpoint.advertised_ip.to_string(), "192.168.1.103");
    assert_eq!(endpoint.udp_port, 7100);
    assert_eq!(endpoint.max_connections, 4096);
    assert_eq!(endpoint.zones, [zone(2000, 1), zone(7000, 1)]);
    assert_eq!(after.zone_endpoints[1], before.zone_endpoints[1]);

    // An unknown server, listener or endpoint writes nothing, never a silent no-op.
    let outcome = repo
        .change(2, |_| {
            Ok::<_, String>(GameServerChange::Name("x".to_owned()))
        })
        .await
        .unwrap();
    assert_eq!(outcome, ChangeOutcome::NoServer);
    let mut missing = chat.clone();
    missing.id = i64::MAX;
    assert!(matches!(
        repo.change(1, |_| Ok::<_, String>(GameServerChange::Listener(
            missing.clone()
        )))
        .await,
        Err(DbError::NoSuchRow("listener"))
    ));
    let mut missing = zone_row.clone();
    missing.endpoint_id = 99;
    assert!(matches!(
        repo.change(1, |_| Ok::<_, String>(GameServerChange::ZoneEndpoint(
            missing.clone()
        )))
        .await,
        Err(DbError::NoSuchRow("zone endpoint"))
    ));
    // A refusal writes nothing.
    let outcome = repo
        .change(1, |_| Err::<GameServerChange, _>("no".to_owned()))
        .await
        .unwrap();
    assert_eq!(outcome, ChangeOutcome::Refused("no".to_owned()));
    assert_eq!(repo.network(1).await.unwrap().unwrap(), after);
    assert_eq!(repo.listener_server(chat.id).await.unwrap(), Some(1));
    assert_eq!(repo.listener_server(i64::MAX).await.unwrap(), None);
}

/// Change A loads the rows and then waits (holding the server's lock) until the test releases it;
/// meanwhile change B is started and must wait for A's commit, then decide on A's result.
/// Returns B's outcome and whether B was still waiting when A was released.
async fn interleaved(
    repo: &PgGameServerRepo,
    a: impl FnOnce(&GameServerNetwork) -> GameServerChange + Send + 'static,
    b: impl FnOnce(&GameServerNetwork) -> Result<GameServerChange, String> + Send + 'static,
) -> (ChangeOutcome<String>, bool) {
    let (loaded_tx, loaded_rx) = tokio::sync::oneshot::channel::<()>();
    let (go_tx, go_rx) = std::sync::mpsc::channel::<()>();
    let repo_a = repo.clone();
    let first = tokio::spawn(async move {
        repo_a
            .change(1, move |network| {
                let _ = loaded_tx.send(());
                // Blocks this worker thread while A holds the lock (a multi-thread runtime).
                go_rx.recv_timeout(Duration::from_secs(30)).unwrap();
                Ok::<_, String>(a(network))
            })
            .await
    });
    loaded_rx.await.unwrap();
    let repo_b = repo.clone();
    let second = tokio::spawn(async move { repo_b.change(1, b).await });
    tokio::time::sleep(Duration::from_millis(500)).await;
    let b_waited = !second.is_finished();
    go_tx.send(()).unwrap();
    let a_outcome = first.await.unwrap().unwrap();
    assert!(
        matches!(a_outcome, ChangeOutcome::Changed { .. }),
        "{a_outcome:?}"
    );
    (second.await.unwrap().unwrap(), b_waited)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_changes_of_one_listener_lose_nothing() {
    let db = TestDb::pooled().await;
    let repo = PgGameServerRepo::new(db.pool().clone());
    assert!(repo.insert_if_empty(&server(1, "One")).await.unwrap());
    let chat_id = repo.network(1).await.unwrap().unwrap().listeners[0].id;
    let (outcome, b_waited) = interleaved(
        &repo,
        move |network| {
            let mut row = network
                .listeners
                .iter()
                .find(|l| l.id == chat_id)
                .unwrap()
                .clone();
            row.port = 9443;
            GameServerChange::Listener(row)
        },
        move |network| {
            // B decides on A's committed port, so writing the whole row would keep it too; the
            // write is per column anyway.
            let mut row = network
                .listeners
                .iter()
                .find(|l| l.id == chat_id)
                .unwrap()
                .clone();
            assert_eq!(row.port, 9443, "B sees A's commit");
            row.advertised_host = Some("chat.example.test".to_owned());
            Ok(GameServerChange::Listener(row))
        },
    )
    .await;
    assert!(b_waited, "B waits for A's lock");
    assert!(
        matches!(outcome, ChangeOutcome::Changed { .. }),
        "{outcome:?}"
    );
    let row = repo
        .network(1)
        .await
        .unwrap()
        .unwrap()
        .listeners
        .into_iter()
        .find(|l| l.id == chat_id)
        .unwrap();
    assert_eq!(row.port, 9443, "A's change kept");
    assert_eq!(row.advertised_host.as_deref(), Some("chat.example.test"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_changes_are_checked_together() {
    let db = TestDb::pooled().await;
    let repo = PgGameServerRepo::new(db.pool().clone());
    assert!(repo.insert_if_empty(&server(1, "One")).await.unwrap());
    let network = repo.network(1).await.unwrap().unwrap();
    let (chat_id, events_id) = (network.listeners[0].id, network.listeners[2].id);
    // Each move alone is fine; both on port 9000 would clash. B checks on the rows after A.
    let (outcome, b_waited) = interleaved(
        &repo,
        move |network| {
            let mut row = network
                .listeners
                .iter()
                .find(|l| l.id == chat_id)
                .unwrap()
                .clone();
            row.port = 9000;
            GameServerChange::Listener(row)
        },
        move |network| {
            let mut row = network
                .listeners
                .iter()
                .find(|l| l.id == events_id)
                .unwrap()
                .clone();
            row.port = 9000;
            if network
                .listeners
                .iter()
                .any(|l| l.id != row.id && l.port == row.port)
            {
                return Err(format!("port {} is taken", row.port));
            }
            Ok(GameServerChange::Listener(row))
        },
    )
    .await;
    assert!(b_waited, "B waits for A's lock");
    assert_eq!(
        outcome,
        ChangeOutcome::Refused("port 9000 is taken".to_owned())
    );
    let ports: Vec<_> = repo
        .network(1)
        .await
        .unwrap()
        .unwrap()
        .listeners
        .iter()
        .filter(|l| l.port == 9000)
        .map(|l| l.id)
        .collect();
    assert_eq!(ports, [chat_id]);
}

#[tokio::test]
async fn the_table_checks_refuse_what_no_client_can_use() {
    let db = TestDb::pooled().await;
    let repo = PgGameServerRepo::new(db.pool().clone());
    // ZoneIP is an IPv4 address (catalog): an IPv6 advertised address is refused, and the failed
    // seed leaves nothing behind.
    let mut v6 = server(1, "One");
    v6.zone_endpoints[0].advertised_ip = IpAddr::V6(Ipv6Addr::LOCALHOST);
    let error = repo.insert_if_empty(&v6).await.unwrap_err();
    assert!(
        error
            .to_string()
            .contains("game_server_zone_endpoint_advertised_ip_check"),
        "{error}"
    );
    assert!(repo.servers().await.unwrap().is_empty());
    // A name longer than 64 characters, or empty, is refused by the table and writes nothing.
    assert!(repo.insert_if_empty(&server(1, "One")).await.unwrap());
    for bad in ["x".repeat(65), String::new()] {
        assert!(
            repo.change(1, |_| Ok::<_, String>(GameServerChange::Name(bad.clone())))
                .await
                .is_err()
        );
    }
    assert_eq!(repo.servers().await.unwrap()[0].name, "One");
}

/// K374 (4), P8-N4-1 (game 0561): `crafting_recipe_list` is stored and loaded with the server's row; NULL
/// stays NULL (the server's own number), a replace writes the file's value, and a number the client's
/// crafting window has no list for (above 7, below 0) is refused by the table.
#[tokio::test]
async fn the_crafting_recipe_list_round_trips_with_the_server_row() {
    /// Galantis, a list of another number than the server's.
    const GALANTIS: i16 = 4;
    let db = TestDb::pooled().await;
    let repo = PgGameServerRepo::new(db.pool().clone());
    let mut set = server(1, "One");
    set.server.crafting_recipe_list = Some(GALANTIS);
    assert!(repo.insert_if_empty(&set).await.unwrap());
    let loaded = repo.network(1).await.unwrap().unwrap();
    assert_eq!(loaded.server.crafting_recipe_list, Some(GALANTIS));
    assert_eq!(loaded.server, set.server);
    assert_eq!(
        repo.servers().await.unwrap()[0].crafting_recipe_list,
        Some(GALANTIS)
    );
    // NULL: the server's own number.
    repo.replace(&server(1, "One")).await.unwrap();
    assert_eq!(
        repo.network(1)
            .await
            .unwrap()
            .unwrap()
            .server
            .crafting_recipe_list,
        None
    );
    // The bounds 0 and 7 are stored; 8 and -1 are refused and leave the row as it was.
    for kept in [0, 7] {
        let mut row = server(1, "One");
        row.server.crafting_recipe_list = Some(kept);
        repo.replace(&row).await.unwrap();
        assert_eq!(
            repo.servers().await.unwrap()[0].crafting_recipe_list,
            Some(kept)
        );
    }
    for bad in [8, -1] {
        let mut row = server(1, "One");
        row.server.crafting_recipe_list = Some(bad);
        let error = repo.replace(&row).await.unwrap_err();
        assert!(
            error
                .to_string()
                .contains("game_server_crafting_recipe_list_check"),
            "{bad}: {error}"
        );
        assert_eq!(
            repo.servers().await.unwrap()[0].crafting_recipe_list,
            Some(7),
            "{bad}"
        );
    }
}

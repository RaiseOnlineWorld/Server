//! Side-service stubs against hostile clients (Task 27 review I-1..I-3): a forged character id, a
//! connection flood and session keys in trace logs. Loopback only, no database, no fixtures (quick).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "hardening/hostile.rs"]
mod hostile;
mod support;

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use ro_util::source_limit::Sources;
use serde_json::json;
use support::{
    ALL_HOSTS, KNOWN_CHARACTER, KNOWN_SESSION, SioClient, WAIT, capture_subscriber, start,
    start_with, test_cert, test_config, text_of, wait_for_in, wait_for_log,
};
use tokio::io::AsyncReadExt;
use tokio::net::{TcpSocket, TcpStream};

const CLAN: &str = "clan.riseonlineworld.com";
const AUCTION: &str = "auction.riseonlineworld.com";
const GAME_EVENTS: &str = "game-events.riseonlineworld.com";

fn clan_query(character_id: i64, session_key: &str) -> String {
    format!("&character_id={character_id}&session_key={session_key}")
}

#[tokio::test]
async fn a_character_id_not_owned_by_the_session_gets_no_handshake_login() {
    let server = start().await;
    let forged = KNOWN_CHARACTER + 1;
    let mut client = SioClient::connect(
        server.clan,
        CLAN,
        Some(&server.cert),
        &clan_query(forged, KNOWN_SESSION),
    )
    .await;
    client.expect_quiet().await;
    // G-P2-24: a client-caused line, a counted violation at `debug`, not a `warn`.
    let line = wait_for_log(&[
        "DEBUG",
        "service=\"clan\"",
        "kind=\"binding_mismatch\"",
        "character_id mismatch",
    ])
    .await;
    assert!(
        !support::log_text().contains("WARN ro_social::clan"),
        "the mismatch is not a warn"
    );
    // The line names no value: neither the claim nor the session's character nor the key.
    for value in [
        forged.to_string(),
        KNOWN_CHARACTER.to_string(),
        KNOWN_SESSION.to_owned(),
    ] {
        assert!(!line.contains(&value), "{value} in {line}");
    }
    // The socket stays usable; only the handshake is withheld.
    client.emit("get-server", json!({})).await;
    assert_eq!(client.next_event().await.0, "message");

    // Without a session key the claim alone gets nothing either.
    let mut no_key = SioClient::connect(
        server.clan,
        CLAN,
        Some(&server.cert),
        &format!("&character_id={KNOWN_CHARACTER}"),
    )
    .await;
    no_key.expect_quiet().await;
}

#[tokio::test]
async fn connections_over_the_cap_are_closed_and_a_freed_slot_is_reused() {
    let mut cfg = test_config();
    cfg.max_connections = 1;
    let server = start_with(cfg).await;

    let first = SioClient::connect(server.game_events, GAME_EVENTS, None, "").await;
    // The slot stays taken after the WebSocket upgrade: the next connection is closed at accept.
    let mut over = TcpStream::connect(server.game_events).await.unwrap();
    let mut byte = [0_u8; 1];
    let read = tokio::time::timeout(WAIT, over.read(&mut byte))
        .await
        .expect("the connection over the cap was neither closed nor answered");
    assert!(
        matches!(read, Ok(0) | Err(_)),
        "the connection over the cap got data: {read:?}"
    );
    wait_for_log(&["service=\"game events\"", "connection cap reached"]).await;

    // Once the first socket is gone, its slot serves a new connection.
    first.close().await;
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        if SioClient::try_connect(server.game_events, GAME_EVENTS, None, "")
            .await
            .is_some()
        {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "the freed slot was not reused"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Whether the server closes the connection at once; a taken one waits for the TLS hello.
async fn is_closed(stream: &mut TcpStream) -> bool {
    let mut byte = [0_u8; 1];
    let read = tokio::time::timeout(Duration::from_millis(200), stream.read(&mut byte)).await;
    matches!(read, Ok(Ok(0) | Err(_)))
}

/// Review I8 (Phase 8 Task 4): connections of one address that only sit there leave the places of the
/// others; the address of this test is loopback, counted here address by address.
#[tokio::test]
async fn one_source_cannot_fill_the_chat_places() {
    let mut cfg = test_config();
    cfg.max_connections = 16;
    cfg.players_per_address = 1;
    cfg.sources = Sources::counting_loopback();
    let server = start_with(cfg).await;
    let chat = server.chat_auction;
    let connect = |ip: [u8; 4]| async move {
        let socket = TcpSocket::new_v4().unwrap();
        socket.bind(SocketAddr::from((ip, 0))).unwrap();
        socket.connect(chat).await.unwrap()
    };
    let mut held = Vec::new();
    for _ in 0..ro_social::CONNECTIONS_PER_PLAYER {
        let mut stream = connect([127, 0, 0, 1]).await;
        assert!(!is_closed(&mut stream).await);
        held.push(stream);
    }
    assert!(is_closed(&mut connect([127, 0, 0, 1]).await).await);
    wait_for_log(&["service=\"chat+auction\"", "address share reached"]).await;
    let mut other = connect([127, 0, 0, 2]).await;
    assert!(!is_closed(&mut other).await, "another address is served");
    // The slot of a connection that ends is free again.
    drop(held.pop());
    tokio::time::sleep(Duration::from_millis(200)).await;
    let deadline = tokio::time::Instant::now() + WAIT;
    while is_closed(&mut connect([127, 0, 0, 1]).await).await {
        assert!(tokio::time::Instant::now() < deadline, "never freed");
    }
}

/// Phase 8 Task 4: a client that leaves the clan namespace and enters it again without end has its session
/// looked up eight times in ten seconds, not each time: the lookup goes through World's queue.
#[tokio::test]
async fn one_source_cannot_have_sessions_looked_up_without_end() {
    let mut cfg = test_config();
    cfg.players_per_address = 1;
    cfg.sources = Sources::counting_loopback();
    let server = start_with(cfg).await;
    let query = clan_query(KNOWN_CHARACTER, KNOWN_SESSION);
    let mut client = SioClient::connect(server.clan, CLAN, Some(&server.cert), &query).await;
    client.next_event().await;
    let allowed = ro_social::CONNECTIONS_PER_PLAYER * 2;
    for _ in 1..allowed {
        client.send_raw("41").await;
        client.send_raw("40").await;
        client.next_event().await;
    }
    client.send_raw("41").await;
    client.send_raw("40").await;
    client.expect_quiet().await;
    wait_for_log(&["service=\"clan\"", "too many session lookups"]).await;
}

#[tokio::test]
async fn a_zero_connection_cap_is_refused() {
    let mut cfg = test_config();
    cfg.max_connections = 0;
    let cert = test_cert(&ALL_HOSTS);
    let error = ro_social::SocialServer::bind(
        &cfg,
        &cert.tls,
        Arc::new(ro_social::NoActors),
        Arc::new(ro_social::NoChatDirectory),
    )
    .await
    .unwrap_err();
    assert!(
        matches!(
            error,
            ro_social::SocialError::ConnectionCap { max_connections: 0 }
        ),
        "{error:?}"
    );
}

/// Phase 8 Task 34: the library's `error` lines a client can cause at will are off, also with the
/// directives of a level at which the packet lines are not capped.
#[test]
fn a_client_cannot_write_error_lines_through_the_library() {
    assert_eq!(ro_social::SILENCED_TARGETS, ["socketioxide::client"]);
    let mut directives = ro_social::silenced_log_directives();
    assert_eq!(directives, ["socketioxide::client=off"]);
    directives.extend(ro_social::packet_log_directives());
    for directives in [ro_social::silenced_log_directives(), directives] {
        let (subscriber, buf) = capture_subscriber(&directives);
        tracing::subscriber::with_default(subscriber, || {
            tracing::error!(target: "socketioxide::client", "caused by a client");
            tracing::error!(target: "socketioxide::ns", "another line");
        });
        let text = text_of(&buf);
        assert!(!text.contains("caused by a client"), "{text}");
        assert!(text.contains("another line"), "vacuum guard: {text}");
    }
}

/// One pazarItems carrying `secret` through a fresh auction socket, logged by `subscriber`; returns
/// the log once ro-social's own accept line for it is written (vacuum guard).
async fn pazar_items_logged_by(directives: &[String], secret: &str) -> String {
    let (subscriber, buf) = capture_subscriber(directives);
    // The test runtime has one thread, so the server tasks spawned below log into this subscriber.
    let _guard = tracing::subscriber::set_default(subscriber);
    let server = start().await;
    let mut auction =
        SioClient::connect(server.chat_auction, AUCTION, Some(&server.cert), "").await;
    auction
        .emit(
            "pazarItems",
            json!({"character_id": "1", "session_key": secret, "hash": "h"}),
        )
        .await;
    wait_for_in(
        &buf,
        &[
            "event=\"pazarItems\"",
            "session_key:string(",
            "event accepted",
        ],
    )
    .await;
    text_of(&buf)
}

#[tokio::test]
async fn packet_log_directives_keep_session_keys_out_of_trace_logs() {
    // Without the cap the libraries do write the key at trace: the danger is real, and the check
    // below can see a leak.
    let uncapped = pazar_items_logged_by(&[], "UncappedPazarKey3Z").await;
    assert!(
        uncapped.contains("UncappedPazarKey3Z"),
        "no library logged the key at trace; the capped check below would prove nothing"
    );

    // With the directives the server applies, no line carries the key.
    let directives = ro_social::packet_log_directives();
    assert_eq!(directives.len(), ro_social::PACKET_LOGGING_TARGETS.len());
    let capped = pazar_items_logged_by(&directives, "CappedPazarKey8W").await;
    let leaks: Vec<&str> = capped
        .lines()
        .filter(|l| l.contains("CappedPazarKey8W"))
        .collect();
    assert!(
        leaks.is_empty(),
        "the session key reached the log: {leaks:#?}"
    );
}

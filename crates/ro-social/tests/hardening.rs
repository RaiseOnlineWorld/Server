//! Side-service stubs against hostile clients (Task 27 review I-1..I-3): a forged character id, a
//! connection flood and session keys in trace logs. Loopback only, no database, no fixtures (quick).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::sync::Arc;
use std::time::Duration;

use serde_json::json;
use support::{
    ALL_HOSTS, KNOWN_CHARACTER, KNOWN_SESSION, SioClient, WAIT, capture_subscriber, start,
    start_with, test_cert, test_config, text_of, wait_for_in, wait_for_log,
};
use tokio::io::AsyncReadExt;
use tokio::net::TcpStream;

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

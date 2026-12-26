//! Side-service stubs (K22) end to end on loopback: a real TLS (or plain) WebSocket speaking
//! Engine.IO v4 / Socket.IO v5 against the running listeners. No database, no fixtures (quick).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;

use ro_protocol::facts;
use ro_protocol::socketio::{BuffsReply, MembersReply, PazarMessageReply, ServerInfo};
use ro_protocol::wire_dump::{
    Body, Flow, Outcome, WireDump, WireEvent, WireReceiver, format_event,
};
use ro_social::{NoActors, NoChatDirectory, SocialConfig, SocialError, SocialServer, TlsError};
use serde_json::{Value, json};
use support::{
    ADDRESSED_SESSION, ALL_HOSTS, KNOWN_CHARACTER, KNOWN_SESSION, SHARD, SioClient, http_get, open,
    start, start_wired, test_cert, test_config, wait_for_log,
};

const CLAN: &str = "clan.riseonlineworld.com";
const CHAT: &str = "chat.riseonlineworld.com";
const AUCTION: &str = "auction.riseonlineworld.com";
const SUBEVENT: &str = "subevent.riseonlineworld.com";
const GAME_EVENTS: &str = "game-events.riseonlineworld.com";

fn clan_query(character_id: i64, session_key: &str) -> String {
    format!(
        "&character_id={character_id}&isGlobal=0&lang=en&session_key={session_key}&zone_number=1"
    )
}

/// K309 (6): the clan socket looks its session up with the client's address, so World answers the
/// session of a GM only at the address of the GM's login (World's side: `ro-game`
/// `tests/transfer/gm_session.rs`). The test directory knows [`ADDRESSED_SESSION`] only so.
#[tokio::test]
async fn the_clan_socket_looks_its_session_up_with_the_clients_address() {
    use ro_social::{ActorDirectory, SessionKey};
    let addressed = SessionKey::new(ADDRESSED_SESSION.to_owned());
    assert!(
        support::OneCharacter
            .session_character(&addressed)
            .await
            .is_none(),
        "vacuum guard: not without the address"
    );
    let server = start().await;
    let query = clan_query(KNOWN_CHARACTER, ADDRESSED_SESSION);
    let mut client = SioClient::connect(server.clan, CLAN, Some(&server.cert), &query).await;
    let (event, data) = client.next_event().await;
    assert_eq!(event, "message");
    assert_eq!(data["sub_type"], "handshake_login");
    assert_eq!(data["character"]["id"], KNOWN_CHARACTER);
}

// covers: socketio:clan.s2c.handshake_login
#[tokio::test]
async fn clan_connect_receives_handshake_login() {
    let server = start().await;
    let query = clan_query(KNOWN_CHARACTER, KNOWN_SESSION);
    let mut client = SioClient::connect(server.clan, CLAN, Some(&server.cert), &query).await;
    let (event, data) = client.next_event().await;
    assert_eq!(event, "message");
    assert_eq!(data["type"], "success");
    assert_eq!(data["event"], "character");
    assert_eq!(data["sub_type"], "handshake_login");
    assert_eq!(data["message"], "");
    assert_eq!(data["clan"], Value::Null);
    let character = data["character"].as_object().expect("character object");
    let mut keys: Vec<&str> = character.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "awakelevel",
            "class",
            "id",
            "level",
            "loyalty",
            "loyaltymonthly",
            "name",
            "nation",
            "nclan_id",
            "race",
            "seek_open",
            "user_id"
        ]
    );
    assert_eq!(character["id"], KNOWN_CHARACTER);
    assert_eq!(character["name"], "Tester");
    // Captured as a decimal string (prototype docs/auxiliary-sockets.md 6.2).
    assert_eq!(character["loyalty"], "345");
    // No entry on the party board; one that stands is told in a message of its own (`companions.rs`).
    assert_eq!(
        character["seek_open"],
        facts::SOCKETIO_CLAN_HANDSHAKE_LOGIN_SEEK_OPEN
    );

    // An identity the directory does not know gets no handshake (Node clan-social-server.js:90-93).
    let mut stranger = SioClient::connect(
        server.clan,
        CLAN,
        Some(&server.cert),
        &clan_query(1, "other"),
    )
    .await;
    stranger.expect_quiet().await;
}

// covers: socketio:clan.c2s.get_server socketio:clan.s2c.server_info
// covers: socketio:clan.c2s.get_members socketio:clan.s2c.members_reply
// covers: socketio:clan.c2s.buffs socketio:clan.s2c.buffs_reply
#[tokio::test]
async fn get_server_is_answered_with_the_catalog_shape() {
    let server = start().await;
    let mut client = SioClient::connect(server.clan, CLAN, Some(&server.cert), "").await;

    client.emit("get-server", json!({})).await;
    assert_eq!(
        client.next_event().await,
        (
            "message".to_owned(),
            serde_json::to_value(ServerInfo::new(SHARD.to_owned())).unwrap()
        )
    );
    assert_eq!(
        serde_json::to_value(ServerInfo::new(SHARD.to_owned())).unwrap(),
        json!({"event": "server", "server": SHARD})
    );

    client.emit("get-members", json!({})).await;
    let expected = serde_json::to_value(MembersReply::new(Vec::new())).unwrap();
    assert_eq!(client.next_event().await, ("message".to_owned(), expected));

    client.emit("buffs", Value::Null).await;
    let (event, data) = client.next_event().await;
    assert_eq!(event, "message");
    let results = json!({"buffs": [], "passives": [], "active_buffs": []});
    assert_eq!(
        data,
        serde_json::to_value(BuffsReply::new(results, None, String::new())).unwrap()
    );
}

/// What binds an auction socket to the character of the test directory.
fn session() -> Value {
    json!({
        "character_id": KNOWN_CHARACTER.to_string(),
        "session_key": KNOWN_SESSION,
        "hash": "h",
    })
}

// covers: socketio:chat_auction.c2s.pazar_message socketio:chat_auction.s2c.pazar_message_reply
#[tokio::test]
async fn chat_and_auction_share_a_port_by_host() {
    let server = start().await;
    let open_list = json!({"MessageType": 1, "PazarType": 1, "ZoneId": 21});

    let mut auction =
        SioClient::connect(server.chat_auction, AUCTION, Some(&server.cert), "").await;
    auction.emit("pazarItems", session()).await;
    auction.emit("pazarMessage", open_list.clone()).await;
    // Nobody sells anything while the server has no market.
    let expected = serde_json::to_value(PazarMessageReply::new(Vec::new(), 1)).unwrap();
    assert_eq!(
        auction.next_event().await,
        ("pazarMessage".to_owned(), expected)
    );
    // MessageType close: no reply.
    auction
        .emit("pazarMessage", json!({"MessageType": 0}))
        .await;
    auction.expect_quiet().await;

    // The same port with the chat host is the chat service: pazarMessage is not a chat event.
    let mut chat = SioClient::connect(server.chat_auction, CHAT, Some(&server.cert), "").await;
    chat.emit(
        "ClientRegistration",
        json!({"clanID": "12", "zoneID": "1001"}),
    )
    .await;
    chat.emit("pazarMessage", open_list).await;
    chat.expect_quiet().await;
    // The registration reached the chat service: no character is behind this socket.
    wait_for_log(&["service=\"chat\"", "no character found for the chat socket"]).await;
    wait_for_log(&["service=\"chat\"", "event=pazarMessage", "event ignored"]).await;
}

#[tokio::test]
async fn unknown_event_is_logged_not_fatal() {
    let server = start().await;
    let mut client = SioClient::connect(server.clan, CLAN, Some(&server.cert), "").await;
    client.emit("noSuchEventForTest", json!({"a": 1})).await;
    // A known event the server does not model: the shortcuts of the character, whose meaning is not
    // known (Phase 7 modelled `kingdom` and K319 built `item-failed-pool`, which stood here before).
    const NOT_MODELED: &str = "character-shortcuts";
    assert!(
        ro_protocol::socketio::Service::Clan
            .client_events()
            .contains(&NOT_MODELED),
        "vacuum guard: a known event"
    );
    assert_eq!(
        ro_protocol::matrix::socketio_record("clan", ro_protocol::Dir::C2S, NOT_MODELED)
            .map(|r| r.impl_state),
        Some(ro_protocol::matrix::Impl::None),
        "vacuum guard: an event no handler serves"
    );
    client.emit(NOT_MODELED, json!({})).await;
    client.emit("get-server", json!({})).await;
    let (event, data) = client.next_event().await;
    assert_eq!(
        (event.as_str(), &data["server"]),
        ("message", &json!(SHARD))
    );
    wait_for_log(&[
        "event=noSuchEventForTest",
        "kind=\"unknown\"",
        "event ignored",
    ])
    .await;
    wait_for_log(&[
        "event=character-shortcuts",
        "kind=\"not modeled\"",
        "event ignored",
    ])
    .await;

    let mut events = SioClient::connect(server.game_events, GAME_EVENTS, None, "").await;
    events.emit("Server_AnythingForTest", json!({})).await;
    events.expect_quiet().await;
    wait_for_log(&[
        "service=\"game events\"",
        "event=Server_AnythingForTest",
        "event ignored",
    ])
    .await;
}

/// K376 (3): the clan socket's `nation-change` is refused at level `low` without an answer, also on a verified
/// socket: nothing answers it, it reaches no handler and no report, its line names the record and the level, and
/// the socket goes on serving.
// covers: socketio:clan.c2s.nation_change
#[tokio::test]
async fn the_clan_nation_change_is_refused_without_an_answer() {
    use ro_protocol::refusal::{Answer, RefusalLevel, refused_socketio};
    use ro_protocol::socketio::Service;
    let refusal = refused_socketio(Service::Clan, "nation-change").expect("a decided refusal");
    assert_eq!(
        (refusal.level, refusal.answer, refusal.decision),
        (RefusalLevel::Low, Answer::None, "K376")
    );
    let mut server = start().await;
    let query = clan_query(KNOWN_CHARACTER, KNOWN_SESSION);
    let mut client = SioClient::connect(server.clan, CLAN, Some(&server.cert), &query).await;
    let (event, data) = client.next_event().await;
    assert_eq!(
        (event.as_str(), &data["sub_type"]),
        ("message", &json!("handshake_login")),
        "vacuum guard: a verified socket"
    );
    client
        .emit("nation-change", json!({"action": "price"}))
        .await;
    client.expect_quiet().await;
    wait_for_log(&[
        "client request refused",
        "record=\"socketio:clan.c2s.nation_change\"",
        "level=\"low\"",
        "decision=\"K376\"",
    ])
    .await;
    assert!(server.reports.try_recv().is_err(), "no report to the rules");
    // The socket still serves the next event.
    client.emit("get-server", json!({})).await;
    let (event, data) = client.next_event().await;
    assert_eq!(
        (event.as_str(), &data["server"]),
        ("message", &json!(SHARD))
    );
}

/// The client sends `item-recovery` on the clan socket too (the claim of its Item-recovery window,
/// `docs/phase-9/re-u8-u12-u14-clan-party-socketio.md` U14): a known event, served by the recovery
/// windows (K319, `ro_social::recovery`; their own tests are `tests/item_recovery.rs`), never ignored as a
/// stub or an unknown one.
#[tokio::test]
async fn the_item_recovery_claim_is_a_known_event() {
    let server = start().await;
    let mut client = SioClient::connect(server.clan, CLAN, Some(&server.cert), "").await;
    // A list request (no action). This socket has no verified character: the recovery windows judge
    // it and refuse it as unbound, without an answer.
    client.emit("item-recovery", json!({})).await;
    client.expect_quiet().await;
    // Vacuum guard: the event reached the recovery windows.
    wait_for_log(&[
        "event=item-recovery",
        "refusal=\"unbound\"",
        "item recovery request refused",
    ])
    .await;
    let ignored = support::log_text()
        .lines()
        .filter(|l| l.contains("event=item-recovery") && l.contains("event ignored"))
        .count();
    assert_eq!(ignored, 0, "served, not ignored");
}

// covers: socketio:subevent.s2c.sub_event_auth_result socketio:subevent.s2c.sub_event_list
// covers: socketio:subevent.c2s.lucky_draw_close socketio:subevent.s2c.lucky_draw_close_reply
#[tokio::test]
async fn malformed_payload_does_not_disconnect_the_service() {
    let server = start().await;
    let mut auction =
        SioClient::connect(server.chat_auction, AUCTION, Some(&server.cert), "").await;
    for bad in [
        json!({"MessageType": "open"}),
        json!({"MessageType": 1, "PazarType": 99}),
        json!({"MessageType": 1}),
        json!([1, 2, 3]),
        json!("text"),
        Value::Null,
    ] {
        auction.emit("pazarMessage", bad).await;
    }
    auction
        .emit("pazarItems", json!({"character_id": {"nested": true}}))
        .await;
    auction.expect_quiet().await;
    wait_for_log(&[
        "service=\"auction\"",
        "event=\"pazarMessage\"",
        "payload rejected",
    ])
    .await;
    // The same socket still works.
    auction.emit("pazarItems", session()).await;
    auction
        .emit(
            "pazarMessage",
            json!({"MessageType": 1, "PazarType": 2, "RightClickedPlayerId": 5, "ZoneId": 21}),
        )
        .await;
    let (event, data) = auction.next_event().await;
    assert_eq!(
        (event.as_str(), &data["PazarType"]),
        ("pazarMessage", &json!(2))
    );

    let mut subevent = SioClient::connect(server.subevent, SUBEVENT, Some(&server.cert), "").await;
    assert_eq!(subevent.next_event().await.0, "Client_SubEventAuthResult");
    assert_eq!(subevent.next_event().await.0, "Client_SubEventList");
    subevent
        .emit("Server_SubEventAuth", json!({"sessionKey": 5}))
        .await;
    subevent.expect_quiet().await;
    subevent.emit("Server_LuckyDrawClose", json!({})).await;
    assert_eq!(
        subevent.next_event().await,
        (
            "Client_LuckyDrawRollingResult".to_owned(),
            json!({"ended": true})
        )
    );

    // A frame that is not a Socket.IO packet at all may cost that socket, never the service.
    auction.send_raw("42[\"pazarMessage\",{broken").await;
    let mut again = SioClient::connect(server.chat_auction, AUCTION, Some(&server.cert), "").await;
    again.emit("pazarItems", session()).await;
    again
        .emit("pazarMessage", json!({"MessageType": 1, "PazarType": 1}))
        .await;
    assert_eq!(again.next_event().await.0, "pazarMessage");
}

/// The stub of the draw's session: the session request is answered with success, no reward and its own keys; the
/// clean request with `cleaned` (Node `luckydraw-socket-server.js:103-108`).
// covers: socketio:subevent.c2s.lucky_draw_session socketio:subevent.s2c.lucky_draw_session_reply
// covers: socketio:subevent.c2s.lucky_draw_clean_session socketio:subevent.s2c.lucky_draw_clean_reply
#[tokio::test]
async fn the_draw_session_and_its_clean_are_answered() {
    let server = start().await;
    let mut subevent = SioClient::connect(server.subevent, SUBEVENT, Some(&server.cert), "").await;
    assert_eq!(subevent.next_event().await.0, "Client_SubEventAuthResult");
    assert_eq!(subevent.next_event().await.0, "Client_SubEventList");
    subevent
        .emit("Server_LuckyDrawSession", json!({"drawId": 3}))
        .await;
    assert_eq!(
        subevent.next_event().await,
        (
            "Client_LuckyDrawResult".to_owned(),
            json!({"success": true, "rewards": [], "drawId": 3})
        )
    );
    subevent
        .emit("Server_LuckyDrawCleanSession", json!({}))
        .await;
    assert_eq!(
        subevent.next_event().await,
        (
            "Client_LuckyDrawResult".to_owned(),
            json!({"cleaned": true})
        )
    );
}

// covers: socketio:subevent.c2s.sub_event_auth socketio:subevent.s2c.sub_event_auth_result
// covers: socketio:chat_auction.c2s.pazar_items
#[tokio::test]
async fn session_key_is_not_logged() {
    let server = start().await;
    // The live session of the test directory, so the clan socket gets its handshake_login.
    let clan_secret = KNOWN_SESSION;
    let pazar_secret = "PazarSecretKey9X4";
    let subevent_secret = "SubEventSecret3M8";
    let token_secret = "ChatTokenSecret5K1";

    let mut clan = SioClient::connect(
        server.clan,
        CLAN,
        Some(&server.cert),
        &clan_query(KNOWN_CHARACTER, clan_secret),
    )
    .await;
    assert_eq!(clan.next_event().await.0, "message");

    let mut chat = SioClient::connect(
        server.chat_auction,
        CHAT,
        Some(&server.cert),
        &format!("&GUID=1&RND=2&TKN={token_secret}"),
    )
    .await;
    chat.emit(
        "chatMessage",
        json!({"IRP": [], "Message": token_secret, "MessageType": 2}),
    )
    .await;

    let mut auction =
        SioClient::connect(server.chat_auction, AUCTION, Some(&server.cert), "").await;
    auction
        .emit(
            "pazarItems",
            json!({"character_id": "4242", "session_key": pazar_secret, "hash": "h"}),
        )
        .await;

    let mut subevent = SioClient::connect(server.subevent, SUBEVENT, Some(&server.cert), "").await;
    subevent.next_event().await;
    subevent.next_event().await;
    subevent
        .emit(
            "Server_SubEventAuth",
            json!({"sessionKey": subevent_secret}),
        )
        .await;
    assert_eq!(
        subevent.next_event().await,
        (
            "Client_SubEventAuthResult".to_owned(),
            json!({"success": true})
        )
    );

    // Vacuum guard: the lines that would carry the secrets were written.
    wait_for_log(&["service=\"clan\"", "session_key=present", "connected"]).await;
    wait_for_log(&["service=\"chat\"", "TKN=present", "connected"]).await;
    // The chat line of the unbound socket is refused (Phase 2 Task 18): a violation line without
    // its text.
    wait_for_log(&["service=\"chat\"", "kind=\"unbound\"", "client violation"]).await;
    wait_for_log(&[
        "service=\"auction\"",
        "event=\"pazarItems\"",
        "session_key:string(",
        "event accepted",
    ])
    .await;
    let log = support::log_text();
    for secret in [clan_secret, pazar_secret, subevent_secret, token_secret] {
        let leaks: Vec<&str> = log.lines().filter(|line| line.contains(secret)).collect();
        assert!(leaks.is_empty(), "{secret} appears in the log: {leaks:#?}");
    }
}

#[tokio::test]
async fn clan_also_listens_on_8084() {
    // K94 P11: the development clan ports are 2096, 2097 and the clan HTTP port 8084.
    let dev =
        SocialConfig::development(IpAddr::V4(Ipv4Addr::UNSPECIFIED), SHARD.to_owned()).unwrap();
    let ports = |addrs: &[SocketAddr]| addrs.iter().map(SocketAddr::port).collect::<Vec<_>>();
    assert_eq!(ports(&dev.clan), [2096, 2097, 8084]);
    assert!(ports(&dev.clan).contains(&u16::try_from(facts::SOCKETIO_CLAN_HTTP_PORT).unwrap()));
    assert_eq!(ports(&dev.chat_auction), [8443, 8444]);
    assert_eq!(ports(&dev.subevent), [8435]);
    assert_eq!(ports(&dev.game_events), [3492]);
    assert!(
        [
            &dev.chat_auction,
            &dev.clan,
            &dev.subevent,
            &dev.game_events
        ]
        .iter()
        .all(|addrs| addrs.iter().all(|a| a.ip().is_unspecified())),
        "every listener on the given address"
    );
    dev.validate().unwrap();

    // Every clan listener serves the clan HTTP API (TLS) next to the clan socket.
    let server = start().await;
    let (status, body) = http_get(server.clan, CLAN, Some(&server.cert), "/").await;
    assert!(status.contains("200"), "{status}");
    assert_eq!(
        serde_json::from_str::<Value>(&body).unwrap(),
        json!({"server": "RiseOnline Clan API", "status": "online"})
    );
    let (_, body) = http_get(server.clan, CLAN, Some(&server.cert), "/api/clan/list").await;
    assert_eq!(
        serde_json::from_str::<Value>(&body).unwrap(),
        json!({"clans": []})
    );
    let (_, body) = http_get(server.clan, CLAN, Some(&server.cert), "/api/clan/77").await;
    assert_eq!(
        serde_json::from_str::<Value>(&body).unwrap(),
        json!({"id": "77", "name": "Unknown", "members": []})
    );
    let (status, _) = http_get(
        server.clan,
        CLAN,
        Some(&server.cert),
        "/api/clan/not-a-number",
    )
    .await;
    assert!(status.contains("404"), "{status}");

    let mut client = SioClient::connect(server.clan, CLAN, Some(&server.cert), "").await;
    client.emit("get-server", json!({})).await;
    assert_eq!(client.next_event().await.0, "message");
}

#[tokio::test]
async fn game_events_listener_has_no_tls() {
    let server = start().await;
    // Plain WebSocket: the Socket.IO connect completes without TLS.
    let mut client = SioClient::connect(server.game_events, GAME_EVENTS, None, "").await;
    client.expect_quiet().await;
    let (status, body) = http_get(server.game_events, GAME_EVENTS, None, "/").await;
    assert!(status.contains("200"), "{status}");
    assert_eq!(
        serde_json::from_str::<Value>(&body).unwrap(),
        serde_json::from_str::<Value>(facts::SOCKETIO_GAME_EVENTS_HTTP_ROOT).unwrap()
    );
    // A TLS client gets no TLS session there.
    let tls_attempt = tokio::time::timeout(
        support::WAIT,
        open(server.game_events, CLAN, Some(&server.cert)),
    )
    .await
    .expect("the TLS attempt neither failed nor succeeded");
    assert!(
        tls_attempt.is_err(),
        "the game events listener completed a TLS handshake"
    );

    // And the TLS listeners refuse plaintext Socket.IO: the subevent listener needs TLS.
    let (status, _) = http_get(server.subevent, SUBEVENT, None, "/").await;
    assert!(
        !status.contains("200"),
        "the subevent listener answered plaintext: {status}"
    );
}

#[tokio::test]
async fn certificate_without_a_side_service_host_is_refused() {
    let cert = test_cert(&[CHAT, AUCTION, CLAN]);
    let error = SocialServer::bind(
        &test_config(),
        &cert.tls,
        Arc::new(NoActors),
        Arc::new(NoChatDirectory),
    )
    .await
    .unwrap_err();
    match error {
        SocialError::Tls(TlsError::HostNotCovered { host, .. }) => assert_eq!(host, SUBEVENT),
        other => panic!("unexpected error {other:?}"),
    }
    // The full host list is accepted.
    let cert = test_cert(&ALL_HOSTS);
    SocialServer::bind(
        &test_config(),
        &cert.tls,
        Arc::new(NoActors),
        Arc::new(NoChatDirectory),
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn a_port_configured_twice_is_refused() {
    let mut cfg = test_config();
    // The same port on two addresses still clashes (the wildcard covers the loopback).
    cfg.clan = vec![SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 2096)];
    cfg.chat_auction = vec![SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 2096)];
    let cert = test_cert(&ALL_HOSTS);
    let error = SocialServer::bind(
        &cfg,
        &cert.tls,
        Arc::new(NoActors),
        Arc::new(NoChatDirectory),
    )
    .await
    .unwrap_err();
    assert!(
        matches!(
            error,
            SocialError::PortTwice {
                port: 2096,
                first: "chat+auction",
                second: "clan"
            }
        ),
        "{error:?}"
    );
}

// --- Development wire log (Task 41) ------------------------------------------------------------

/// Waits (bounded) until the wire log has an event of `record`; returns every event so far.
async fn wire_until(rx: &WireReceiver, seen: &mut Vec<WireEvent>, record: &str) {
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        while let Some(event) = rx.try_recv() {
            seen.push(event);
        }
        if seen.iter().any(|e| e.record_id() == record) {
            return;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "no wire event of {record}: {seen:?}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}

fn line_of(seen: &[WireEvent], record: &str) -> String {
    format_event(seen.iter().find(|e| e.record_id() == record).unwrap())
}

#[tokio::test]
async fn stub_events_and_rejected_payloads_are_written_to_the_wire_log() {
    let (wire, rx) = WireDump::channel(256);
    let server = start_wired(wire).await;
    let mut seen = Vec::new();

    // A clan request and its stub reply, known by its payload type (every clan reply is `message`).
    let mut clan = SioClient::connect(server.clan, CLAN, Some(&server.cert), "").await;
    clan.emit("get-server", json!({})).await;
    assert_eq!(clan.next_event().await.0, "message");
    wire_until(&rx, &mut seen, "socketio:clan.s2c.server_info").await;
    let reply = line_of(&seen, "socketio:clan.s2c.server_info");
    assert!(
        reply.contains(" outcome=sent service=clan event=message "),
        "{reply}"
    );
    assert!(
        reply.contains(&format!("\"server\":\"{SHARD}\"")),
        "{reply}"
    );
    assert!(
        reply.starts_with("[SIO-OUT rec=socketio:clan.s2c.server_info impl=stub phase=6"),
        "{reply}"
    );
    let request = line_of(&seen, "socketio:clan.c2s.get_server");
    assert!(request.contains(" outcome=handled "), "{request}");

    const SECRET: &str = "WireSecretKey77";
    let mut subevent = SioClient::connect(server.subevent, SUBEVENT, Some(&server.cert), "").await;
    assert_eq!(subevent.next_event().await.0, "Client_SubEventAuthResult");
    assert_eq!(subevent.next_event().await.0, "Client_SubEventList");
    // A rejected stub payload: its JSON text, outcome refused.
    subevent.emit("Server_LuckyDrawSession", json!([5])).await;
    let record = "socketio:subevent.c2s.lucky_draw_session";
    wire_until(&rx, &mut seen, record).await;
    let line = line_of(&seen, record);
    let start = format!("[SIO-IN rec={record} impl=stub phase=7 peer=sid:");
    assert!(line.starts_with(&start), "{line}");
    let end = " outcome=refused service=subevent event=Server_LuckyDrawSession len=3 json=[5]]";
    assert!(line.ends_with(end), "{line}");

    subevent
        .emit(
            "Server_SubEventAuth",
            json!({"sessionKey": SECRET, "zoneId": 21}),
        )
        .await;
    wire_until(&rx, &mut seen, "socketio:subevent.c2s.sub_event_auth").await;
    let auth = line_of(&seen, "socketio:subevent.c2s.sub_event_auth");
    // K120: the JSON is written, the value of the secret key is not.
    assert!(auth.contains("json="), "{auth}");
    assert!(auth.contains(r#""sessionKey":"<redacted:"#), "{auth}");
    for event in &seen {
        assert!(
            !format_event(event).contains(SECRET),
            "{}",
            format_event(event)
        );
        // Every line but a socket's opening request names a record that is not implemented.
        let Some(entry) = event.entry else {
            assert!(
                matches!(event.body, Body::SocketIoUpgrade { .. }),
                "{event:?}"
            );
            continue;
        };
        assert!(!entry.is_implemented(), "{}", entry.id);
    }
    assert!(
        seen.iter()
            .any(|e| e.flow == Flow::Out && e.outcome == Outcome::Sent)
    );
}

/// Fix round 1, I1: the lucky draw open request is kept as any object and echoed in its reply; a
/// session key in it (also nested) never reaches the IN or the OUT line.
// covers: socketio:subevent.c2s.lucky_draw_open socketio:subevent.s2c.lucky_draw_open_reply
#[tokio::test]
async fn an_echoed_session_key_never_reaches_the_wire_log() {
    const SECRET: &str = "EchoSecret42";
    let (wire, rx) = WireDump::channel(256);
    let server = start_wired(wire).await;
    let mut seen = Vec::new();
    let mut subevent = SioClient::connect(server.subevent, SUBEVENT, Some(&server.cert), "").await;
    assert_eq!(subevent.next_event().await.0, "Client_SubEventAuthResult");
    assert_eq!(subevent.next_event().await.0, "Client_SubEventList");
    subevent
        .emit(
            "Server_LuckyDrawOpen",
            json!({"sessionKey": SECRET, "inner": {"session_key": SECRET}, "drawId": 3}),
        )
        .await;
    subevent.next_event().await;
    wire_until(&rx, &mut seen, "socketio:subevent.c2s.lucky_draw_open").await;
    wire_until(
        &rx,
        &mut seen,
        "socketio:subevent.s2c.lucky_draw_open_reply",
    )
    .await;
    for event in &seen {
        let line = format_event(event);
        assert!(!line.contains(SECRET), "{line}");
    }
    let request = line_of(&seen, "socketio:subevent.c2s.lucky_draw_open");
    assert!(
        request.contains(r#""drawId":3"#),
        "the other keys stay: {request}"
    );
}

/// Waits (bounded) until the wire log has the opening-request line of a socket of `service` whose
/// `Host` header is `host`; returns that line.
async fn upgrade_line(
    rx: &WireReceiver,
    seen: &mut Vec<WireEvent>,
    service: &str,
    host: &str,
) -> String {
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
    let matches = |e: &WireEvent| {
        matches!(
            &e.body,
            Body::SocketIoUpgrade { service: s, headers, .. }
                if *s == service && headers.iter().any(|(n, v)| n == "host" && v.starts_with(host))
        )
    };
    loop {
        while let Some(event) = rx.try_recv() {
            seen.push(event);
        }
        if let Some(event) = seen.iter().find(|e| matches(e)) {
            return format_event(event);
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "no upgrade line of {service} {host}: {seen:?}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn socket_upgrade_requests_are_written_to_the_wire_log_with_every_header() {
    let (wire, rx) = WireDump::channel(256);
    let server = start_wired(wire).await;
    let mut seen = Vec::new();
    let probe = [
        ("x-probe-token", "ProbeHeaderValue7"),
        ("headertoken", "abc123"),
    ];

    // Chat: the handshake nonces GUID and TKN are catalog secrets, RND is not; headers in full.
    let _chat = SioClient::connect_with_headers(
        server.chat_auction,
        CHAT,
        Some(&server.cert),
        "&GUID=GuidSecret01&RND=rnd42&TKN=TknSecret0002",
        &probe,
    )
    .await;
    let line = upgrade_line(&rx, &mut seen, "chat_auction", CHAT).await;
    assert!(
        line.starts_with("[SIO-UPGRADE peer=sid:") && !line.contains("line_cut"),
        "{line}"
    );
    assert!(
        line.contains(
            " service=chat_auction method=GET redacted=true target=/socket.io/?EIO=4&transport=websocket&t=1&GUID=<redacted:12>&RND=rnd42&TKN=<redacted:13> headers=["
        ),
        "{line}"
    );
    assert!(
        line.contains(r#"["x-probe-token","ProbeHeaderValue7"]"#)
            && line.contains(r#"["headertoken","abc123"]"#)
            && line.contains(&format!(r#"["host","{CHAT}:"#))
            && line.contains(r#"["upgrade","websocket"]"#),
        "{line}"
    );
    assert!(
        !line.contains("GuidSecret01") && !line.contains("TknSecret0002"),
        "{line}"
    );

    // Auction (same listener, its own host) and clan (its session key is a catalog secret).
    let _auction = SioClient::connect_with_headers(
        server.chat_auction,
        AUCTION,
        Some(&server.cert),
        "",
        &probe,
    )
    .await;
    let line = upgrade_line(&rx, &mut seen, "chat_auction", AUCTION).await;
    assert!(
        line.contains(r#"["x-probe-token","ProbeHeaderValue7"]"#),
        "{line}"
    );
    let mut clan = SioClient::connect_with_headers(
        server.clan,
        CLAN,
        Some(&server.cert),
        &clan_query(KNOWN_CHARACTER, KNOWN_SESSION),
        &probe,
    )
    .await;
    assert_eq!(clan.next_event().await.0, "message");
    let line = upgrade_line(&rx, &mut seen, "clan", CLAN).await;
    assert!(
        line.contains(&format!(
            "&session_key=<redacted:{}>&zone_number=1 headers=",
            KNOWN_SESSION.len()
        )) && line.contains(r#"["x-probe-token","ProbeHeaderValue7"]"#),
        "{line}"
    );
    assert!(!line.contains(KNOWN_SESSION), "{line}");

    // Subevent and game events (no TLS) write theirs too.
    let _subevent =
        SioClient::connect_with_headers(server.subevent, SUBEVENT, Some(&server.cert), "", &probe)
            .await;
    let line = upgrade_line(&rx, &mut seen, "subevent", SUBEVENT).await;
    assert!(
        line.contains(r#"["x-probe-token","ProbeHeaderValue7"]"#),
        "{line}"
    );
    let _events =
        SioClient::connect_with_headers(server.game_events, GAME_EVENTS, None, "", &probe).await;
    let line = upgrade_line(&rx, &mut seen, "game_events", GAME_EVENTS).await;
    assert!(
        line.contains(r#"["x-probe-token","ProbeHeaderValue7"]"#),
        "{line}"
    );
}

#[tokio::test]
async fn upgrade_requests_are_not_written_when_the_wire_log_is_off() {
    // The log is off but keeps its receiver: a socket that wrote despite the switch would reach it.
    let (wire, rx) = WireDump::switched_off_channel(256);
    let server = start_wired(wire).await;
    let header = "OffProbeHeaderValue3";
    let mut chat = SioClient::connect_with_headers(
        server.chat_auction,
        CHAT,
        Some(&server.cert),
        "&GUID=g&RND=r&TKN=t",
        &[("x-probe-token", header)],
    )
    .await;
    let mut clan = SioClient::connect_with_headers(
        server.clan,
        CLAN,
        Some(&server.cert),
        &clan_query(KNOWN_CHARACTER, KNOWN_SESSION),
        &[("x-probe-token", header)],
    )
    .await;
    // Vacuum guard: both sockets connected and were served (the clan socket got its
    // handshake_login, the chat socket's event reached the service).
    assert_eq!(clan.next_event().await.0, "message");
    chat.emit("noSuchEventForTest", json!({})).await;
    wait_for_log(&["service=\"chat\"", "event ignored"]).await;
    assert!(
        rx.try_recv().is_none(),
        "a wire line was written while the log is off"
    );
    assert!(
        !support::log_text().contains(header),
        "an upgrade header reached a log"
    );
}

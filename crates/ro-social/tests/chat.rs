//! The chat service (Phase 2 Task 18): binding a socket to its character, routing by type (K126;
//! official session 3 S3.1), the s2c `chatMessage` built from the sender's identity, `pmBlock`, the
//! limits, and chat text never logged. Real sockets on a running server; the test directory binds a
//! socket by its handshake `GUID` (the production rule is the wiring's).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use ro_social::{ChatIdentity, ChatLimits, SocialReport, SocialViolation};
use serde_json::{Value, json};
use std::time::Duration;
use support::{
    KNOWN_CHARACTER, KNOWN_SESSION, Running, SioClient, TestChat, start_chat, wait_for_log,
};

const CHAT: &str = "chat.riseonlineworld.com";
const CLAN: &str = "clan.riseonlineworld.com";
const DORION_1: i32 = 7000;
const DORION_2: i32 = 7001;

fn identity(character: i64, name: &str, instance: u32, zone_number: i32) -> ChatIdentity {
    ChatIdentity {
        account: character,
        character,
        name: name.to_owned(),
        nation: 1,
        is_gm: false,
        zone_number,
        instance,
        clan_id: -1,
        transfer_to: None,
    }
}

/// A chat socket whose handshake `GUID` is `guid`, registered with `zone` and no clan, bound when
/// the directory knows the GUID (the bound line names `character`).
async fn bound(server: &Running, guid: &str, character: i64, zone: i32) -> SioClient {
    let mut client = connect(server, guid).await;
    register(&mut client, "-1", zone).await;
    wait_for_log(&["chat socket bound", &format!("character_id={character}")]).await;
    client
}

async fn connect(server: &Running, guid: &str) -> SioClient {
    SioClient::connect(
        server.chat_auction,
        CHAT,
        Some(&server.cert),
        &format!("&GUID={guid}&RND=r&TKN=t"),
    )
    .await
}

async fn register(client: &mut SioClient, clan: &str, zone: i32) {
    client
        .emit(
            "ClientRegistration",
            json!({"clanID": clan, "zoneID": zone.to_string()}),
        )
        .await;
}

/// A chat line as the real client writes it: `MessageType` a JSON float (G-P2-13).
fn line(message_type: i32, text: &str, irp: &[i64], rmp: Option<&str>) -> Value {
    let mut value = json!({"Message": text, "MessageType": f64::from(message_type)});
    if !irp.is_empty() {
        value["IRP"] = json!(irp.iter().map(i64::to_string).collect::<Vec<_>>());
    }
    if let Some(name) = rmp {
        value["RMP"] = json!(name);
    }
    value
}

/// The next `chatMessage` of `client`: (PlayerName, MessageType, Message).
async fn received(client: &mut SioClient) -> (String, i64, String) {
    let (event, data) = client.next_event().await;
    assert_eq!(event, "chatMessage");
    (
        data["PlayerName"].as_str().unwrap().to_owned(),
        data["MessageType"].as_i64().unwrap(),
        data["Message"].as_str().unwrap().to_owned(),
    )
}

// covers: socketio:chat_auction.c2s.client_registration socketio:chat_auction.c2s.chat_message
// covers: socketio:chat_auction.s2c.chat_message_out
#[tokio::test]
async fn binding_resolves_the_character_from_the_directory_and_the_registration() {
    let chat = TestChat::of(&[("g1", identity(101, "Ali", 1, DORION_1))]);
    let server = start_chat(chat, ChatLimits::DEVELOPMENT).await;
    let mut ali = bound(&server, "g1", 101, DORION_1).await;
    // No clan socket: the fallback rule (the last zone admission of the address) found it.
    wait_for_log(&[
        "chat socket bound",
        "character_id=101",
        "rule=\"zone_admission\"",
    ])
    .await;
    ali.emit("chatMessage", line(8, "hello", &[], None)).await;
    // The sender's fields come from the identity, never from the client.
    let (event, data) = ali.next_event().await;
    assert_eq!(event, "chatMessage");
    assert_eq!(
        data,
        json!({
            "PlayerId": "101",
            "PlayerName": "Ali",
            "PlayerNation": 1,
            "channelId": "0",
            "isGM": 0,
            "MessageType": 8,
            "Message": "hello",
            "address": "127.0.0.1"
        })
    );
}

#[tokio::test]
async fn a_registration_that_disagrees_with_the_identity_binds_nothing() {
    let chat = TestChat::of(&[("g2", identity(102, "Kaan", 1, DORION_1))]);
    let server = start_chat(chat, ChatLimits::DEVELOPMENT).await;
    let mut kaan = connect(&server, "g2").await;
    // Channel 2 is not where the identity plays; a clan the character is not in.
    register(&mut kaan, "-1", DORION_2).await;
    wait_for_log(&["kind=\"binding_mismatch\"", "detail=\"zone\""]).await;
    register(&mut kaan, "12", DORION_1).await;
    wait_for_log(&["kind=\"binding_mismatch\"", "detail=\"clan\""]).await;
    kaan.emit("chatMessage", line(8, "hello", &[], None)).await;
    kaan.expect_quiet().await;
    wait_for_log(&["kind=\"unbound\"", "chat line of an unbound socket"]).await;
}

/// The clan socket of the test session (the actor directory of the support module resolves it).
async fn verified_clan(server: &Running, character: i64) -> SioClient {
    SioClient::connect(
        server.clan,
        CLAN,
        Some(&server.cert),
        &format!(
            "&character_id={character}&isGlobal=0&lang=en&session_key={KNOWN_SESSION}&zone_number=1"
        ),
    )
    .await
}

#[tokio::test]
async fn the_clan_socket_and_the_admission_of_one_player_bind_it() {
    // The usual case: one player behind the address has both a session-verified clan socket and
    // a zone admission; one candidate, found first by its clan socket.
    let chat = TestChat::of(&[("same", identity(KNOWN_CHARACTER, "Clanner", 1, DORION_1))]);
    let server = start_chat(chat, ChatLimits::DEVELOPMENT).await;
    let mut clan = verified_clan(&server, KNOWN_CHARACTER).await;
    assert_eq!(clan.next_event().await.0, "message");
    wait_for_log(&["verified clan socket noted"]).await;
    let mut socket = connect(&server, "same").await;
    register(&mut socket, "-1", DORION_1).await;
    wait_for_log(&[
        "chat socket bound",
        &format!("character_id={KNOWN_CHARACTER}"),
        "rule=\"clan_socket\"",
    ])
    .await;
    socket
        .emit("chatMessage", line(8, "hello", &[], None))
        .await;
    assert_eq!(received(&mut socket).await.0, "Clanner");
}

/// The chat socket of the clan-verified test character from `guid`, bound (its own line comes back: other tests log
/// the same binding lines, so the log alone does not tell this socket's).
async fn verified_chat(server: &Running, guid: &str) -> SioClient {
    let mut socket = connect(server, guid).await;
    register(&mut socket, "-1", DORION_1).await;
    assert_eq!(speaks_once_bound(&mut socket, "ready").await.0, "Clanner");
    socket
}

/// Says `text` on `socket` until its own line comes back (it is bound then), at most [`support::WAIT`]; a line of an
/// unbound socket is refused at once, never kept.
async fn speaks_once_bound(socket: &mut SioClient, text: &str) -> (String, i64, String) {
    let deadline = tokio::time::Instant::now() + support::WAIT;
    loop {
        socket.emit("chatMessage", line(8, text, &[], None)).await;
        if let Some((event, data)) = socket.next_event_within(support::QUIET).await {
            assert_eq!(event, "chatMessage");
            // A slow echo of an earlier try is not left for the next read.
            while socket.next_event_within(support::QUIET).await.is_some() {}
            return (
                data["PlayerName"].as_str().unwrap().to_owned(),
                data["MessageType"].as_i64().unwrap(),
                data["Message"].as_str().unwrap().to_owned(),
            );
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "the socket was never bound"
        );
    }
}

/// K418 (2) (RE 93b1b391c: the chat handshake proves nothing): a second chat socket the address rule finds for the
/// character does not replace its still-connected chat socket that the clan socket verified. It waits, its lines go
/// nowhere, and it binds once the old socket closes.
#[tokio::test]
async fn a_new_chat_socket_waits_while_the_verified_one_is_connected() {
    let chat = TestChat::of(&[("same", identity(KNOWN_CHARACTER, "Clanner", 1, DORION_1))]);
    let server = start_chat(chat, ChatLimits::DEVELOPMENT).await;
    let mut clan = verified_clan(&server, KNOWN_CHARACTER).await;
    assert_eq!(clan.next_event().await.0, "message");
    wait_for_log(&["verified clan socket noted"]).await;
    let mut old = verified_chat(&server, "same").await;

    let mut new = connect(&server, "same").await;
    register(&mut new, "-1", DORION_1).await;
    wait_for_log(&[
        "chat socket waits: the verified chat socket of its character is still connected",
        &format!("character_id={KNOWN_CHARACTER}"),
    ])
    .await;
    // The old socket still speaks for the character; the new one speaks for nobody and hears nothing.
    new.emit("chatMessage", line(8, "new", &[], None)).await;
    new.expect_quiet().await;
    old.emit("chatMessage", line(8, "old", &[], None)).await;
    assert_eq!(
        received(&mut old).await,
        ("Clanner".to_owned(), 8, "old".to_owned())
    );
    new.expect_quiet().await;

    // Once the old socket closes, the waiting one is checked again and binds.
    old.close().await;
    assert_eq!(
        speaks_once_bound(&mut new, "after").await,
        ("Clanner".to_owned(), 8, "after".to_owned())
    );
}

/// K418 (2): a verified chat socket that closed first keeps nothing: the next socket of the character binds.
#[tokio::test]
async fn a_new_chat_socket_binds_once_the_verified_one_is_closed() {
    let chat = TestChat::of(&[("same", identity(KNOWN_CHARACTER, "Clanner", 1, DORION_1))]);
    let server = start_chat(chat, ChatLimits::DEVELOPMENT).await;
    let mut clan = verified_clan(&server, KNOWN_CHARACTER).await;
    assert_eq!(clan.next_event().await.0, "message");
    wait_for_log(&["verified clan socket noted"]).await;
    let old = verified_chat(&server, "same").await;
    old.close().await;

    let mut new = connect(&server, "same").await;
    register(&mut new, "-1", DORION_1).await;
    assert_eq!(
        speaks_once_bound(&mut new, "hello").await,
        ("Clanner".to_owned(), 8, "hello".to_owned())
    );
}

/// Live 2026-12-28, after a teleport: the client opens its chat and clan sockets together, and the chat
/// registration was asked for before the clan socket was verified. It found nobody and stayed unbound until the
/// client registered again. The verified clan socket asks for the address's unbound registrations again.
#[tokio::test]
async fn a_registration_asked_before_the_clan_socket_binds_once_it_is_verified() {
    let chat = TestChat::of(&[("unused", identity(KNOWN_CHARACTER, "Clanner", 1, DORION_1))]);
    let server = start_chat(chat, ChatLimits::DEVELOPMENT).await;
    let mut socket = connect(&server, "late").await;
    register(&mut socket, "-1", DORION_1).await;
    wait_for_log(&["no character found for the chat socket"]).await;
    let mut clan = verified_clan(&server, KNOWN_CHARACTER).await;
    assert_eq!(clan.next_event().await.0, "message");
    wait_for_log(&[
        "chat socket bound",
        &format!("character_id={KNOWN_CHARACTER}"),
        "rule=\"clan_socket\"",
    ])
    .await;
    socket
        .emit("chatMessage", line(8, "hello", &[], None))
        .await;
    assert_eq!(received(&mut socket).await.0, "Clanner");
}

#[tokio::test]
async fn the_registration_picks_the_candidate_of_its_zone() {
    // A verified clan socket and another player's admission behind one address in different
    // zones: the registered zone decides; once the clan socket is gone, the admission is left.
    let chat = TestChat::of(&[
        ("by-admission", identity(1401, "Admitted", 2, DORION_2)),
        ("unused", identity(KNOWN_CHARACTER, "Clanner", 1, DORION_1)),
    ]);
    let server = start_chat(chat, ChatLimits::DEVELOPMENT).await;
    let mut clan = verified_clan(&server, KNOWN_CHARACTER).await;
    assert_eq!(clan.next_event().await.0, "message");
    wait_for_log(&["verified clan socket noted"]).await;

    let mut socket = connect(&server, "by-admission").await;
    register(&mut socket, "-1", DORION_1).await;
    wait_for_log(&[
        "chat socket bound",
        &format!("character_id={KNOWN_CHARACTER}"),
        "rule=\"clan_socket\"",
    ])
    .await;
    socket
        .emit("chatMessage", line(8, "hello", &[], None))
        .await;
    assert_eq!(received(&mut socket).await.0, "Clanner");

    clan.close().await;
    wait_for_log(&["verified clan socket gone"]).await;
    register(&mut socket, "-1", DORION_2).await;
    wait_for_log(&[
        "chat socket bound",
        "character_id=1401",
        "rule=\"zone_admission\"",
    ])
    .await;
    socket
        .emit("chatMessage", line(8, "again", &[], None))
        .await;
    assert_eq!(received(&mut socket).await.0, "Admitted");
}

#[tokio::test]
async fn two_players_behind_one_address_in_one_zone_bind_nobody() {
    // K128 (user decision): more than one candidate confirms the registration, so neither socket
    // binds; one info line, no violation; their chat is refused like any unbound socket's.
    let chat = TestChat::default();
    chat.add("shared", identity(2301, "Ali", 1, DORION_1));
    chat.add("shared", identity(2302, "Bora", 1, DORION_1));
    let server = start_chat(chat, ChatLimits::DEVELOPMENT).await;
    let mut first = connect(&server, "shared").await;
    let mut second = connect(&server, "shared").await;
    register(&mut first, "-1", DORION_1).await;
    register(&mut second, "-1", DORION_1).await;
    wait_for_n_logs(&["INFO", "rule=\"ambiguous\"", "candidates=2"], 2).await;
    first.emit("chatMessage", line(8, "hi", &[], None)).await;
    wait_for_log(&["kind=\"unbound\"", "chat line of an unbound socket"]).await;
    first.expect_quiet().await;
    second.expect_quiet().await;
    let log = support::log_text();
    assert!(!log.contains("chat socket bound"), "a socket was bound");
    assert!(
        !log.contains("binding_mismatch"),
        "ambiguity is not a violation"
    );
    assert!(
        !log.contains("Ali") && !log.contains("Bora"),
        "the line names no character"
    );
}

#[tokio::test]
async fn a_clan_socket_without_handshake_login_does_not_bind_chat() {
    // A claimed character the session did not select gets no handshake_login: it names nobody.
    let chat = TestChat::of(&[
        ("by-admission", identity(1501, "Admitted", 1, DORION_1)),
        (
            "unused",
            identity(KNOWN_CHARACTER + 1, "Forged", 1, DORION_1),
        ),
    ]);
    let server = start_chat(chat, ChatLimits::DEVELOPMENT).await;
    let mut clan = verified_clan(&server, KNOWN_CHARACTER + 1).await;
    clan.expect_quiet().await;
    let mut socket = connect(&server, "by-admission").await;
    register(&mut socket, "-1", DORION_1).await;
    wait_for_log(&[
        "chat socket bound",
        "character_id=1501",
        "rule=\"zone_admission\"",
    ])
    .await;
    assert!(!support::log_text().contains("verified clan socket noted"));
}

#[tokio::test]
async fn unbound_socket_messages_are_refused() {
    let server = start_chat(TestChat::default(), ChatLimits::DEVELOPMENT).await;
    let mut stranger = connect(&server, "unknown").await;
    register(&mut stranger, "-1", DORION_1).await;
    wait_for_log(&["no character found for the chat socket"]).await;
    stranger.emit("chatMessage", line(8, "hi", &[], None)).await;
    stranger.expect_quiet().await;
    wait_for_log(&["kind=\"unbound\""]).await;
}

#[tokio::test]
async fn say_reaches_only_the_listed_players_that_really_see_the_sender() {
    // Controller ruling (fix round 1, I-1): IRP is intersected with the sender's real in-range set
    // (the instance's observers of the sender), never trusted alone.
    let chat = TestChat::of(&[
        ("a", identity(201, "Ali", 1, DORION_1)),
        ("b", identity(202, "Bora", 1, DORION_1)),
        ("c", identity(203, "Cem", 2, DORION_2)),
        ("d", identity(204, "Deniz", 1, DORION_1)),
    ]);
    chat.set_in_range(201, &[202, 203]);
    let server = start_chat(chat, ChatLimits::DEVELOPMENT).await;
    let mut a = bound(&server, "a", 201, DORION_1).await;
    let mut b = bound(&server, "b", 202, DORION_1).await;
    let mut c = bound(&server, "c", 203, DORION_2).await;
    let mut d = bound(&server, "d", 204, DORION_1).await;
    // The client lists itself, Bora (in range), Cem (another instance) and Deniz (bound in the
    // same instance but out of range): Cem and Deniz get nothing.
    a.emit("chatMessage", line(1, "near", &[201, 202, 203, 204], None))
        .await;
    assert_eq!(
        received(&mut a).await,
        ("Ali".to_owned(), 1, "near".to_owned())
    );
    assert_eq!(
        received(&mut b).await,
        ("Ali".to_owned(), 1, "near".to_owned())
    );
    c.expect_quiet().await;
    d.expect_quiet().await;
}

#[tokio::test]
async fn yell_reaches_the_instance_and_global_every_bound_socket() {
    let chat = TestChat::of(&[
        ("a", identity(301, "Ali", 1, DORION_1)),
        ("b", identity(302, "Bora", 1, DORION_1)),
        ("c", identity(303, "Cem", 2, DORION_2)),
    ]);
    let server = start_chat(chat, ChatLimits::DEVELOPMENT).await;
    let mut a = bound(&server, "a", 301, DORION_1).await;
    let mut b = bound(&server, "b", 302, DORION_1).await;
    let mut c = bound(&server, "c", 303, DORION_2).await;
    a.emit("chatMessage", line(2, "zone", &[301], None)).await;
    assert_eq!(received(&mut a).await.2, "zone");
    assert_eq!(received(&mut b).await.2, "zone");
    c.expect_quiet().await;
    c.emit("chatMessage", line(8, "everyone", &[], None)).await;
    for client in [&mut a, &mut b, &mut c] {
        assert_eq!(
            received(client).await,
            ("Cem".to_owned(), 8, "everyone".to_owned())
        );
    }
    // Yell and Global log counts, never every id (rate-safe).
    let yell = wait_for_log(&["chat line delivered", "character_id=301", "message_type=2"]).await;
    assert!(
        yell.contains("recipients=2") && yell.contains("sockets=2"),
        "{yell}"
    );
    let global = wait_for_log(&["chat line delivered", "character_id=303", "message_type=8"]).await;
    assert!(
        global.contains("recipients=3") && global.contains("sockets=3"),
        "{global}"
    );
    assert!(
        !yell.contains("recipients=[") && !global.contains("recipients=["),
        "ids in a broadcast log line"
    );
}

#[tokio::test]
async fn whisper_reaches_the_target_player_id_only() {
    let chat = TestChat::of(&[
        ("a", identity(401, "Ali", 1, DORION_1)),
        ("b", identity(402, "Bora", 2, DORION_2)),
        ("c", identity(403, "Cem", 1, DORION_1)),
    ]);
    let server = start_chat(chat, ChatLimits::DEVELOPMENT).await;
    let mut a = bound(&server, "a", 401, DORION_1).await;
    let mut b = bound(&server, "b", 402, DORION_2).await;
    let mut c = bound(&server, "c", 403, DORION_1).await;
    // {Message, MessageType: 6, RMP: <the target's PlayerId>} (peer verdict 2026-12-11).
    a.emit("chatMessage", line(6, "psst", &[], Some("402")))
        .await;
    assert_eq!(
        received(&mut b).await,
        ("Ali".to_owned(), 6, "psst".to_owned())
    );
    // The official server sends no whisper back to its sender (official session 3 S3.1).
    a.expect_quiet().await;
    c.expect_quiet().await;
    // A whisper keeps its recipient ids in the log (E2E round 3).
    let logged = wait_for_log(&["chat line delivered", "character_id=401", "message_type=6"]).await;
    assert!(logged.contains("recipients=[402]"), "{logged}");
    // A whisper to oneself delivers nothing.
    a.emit("chatMessage", line(6, "ben", &[], Some("401")))
        .await;
    a.expect_quiet().await;
    wait_for_log(&["chat line not delivered", "whisper to oneself"]).await;
}

#[tokio::test]
async fn whisper_to_an_unknown_id_is_not_delivered_and_a_name_is_malformed() {
    let chat = TestChat::of(&[("a", identity(501, "Ali", 1, DORION_1))]);
    let server = start_chat(chat.clone(), ChatLimits::DEVELOPMENT).await;
    let mut a = bound(&server, "a", 501, DORION_1).await;
    a.emit("chatMessage", line(6, "psst", &[], Some("999999")))
        .await;
    a.expect_quiet().await;
    wait_for_log(&["chat line not delivered", "unknown or offline player id"]).await;
    assert_eq!(chat.told_not_online(), [501]);
    // A name is not a player id.
    a.emit("chatMessage", line(6, "psst", &[], Some("Ali")))
        .await;
    wait_for_log(&["kind=\"malformed\"", "RMP is not a player id"]).await;
    // A whisper without RMP breaks its shape.
    a.emit("chatMessage", line(6, "psst", &[], None)).await;
    wait_for_log(&["kind=\"malformed\"", "whisper without RMP"]).await;
    assert_eq!(chat.told_not_online(), [501], "a broken line says nothing");
}

#[tokio::test]
async fn group_lines_without_a_group_reach_nobody_and_other_types_are_refused() {
    let chat = TestChat::of(&[("a", identity(601, "Ali", 1, DORION_1))]);
    let server = start_chat(chat, ChatLimits::DEVELOPMENT).await;
    let mut a = bound(&server, "a", 601, DORION_1).await;
    for message_type in [4, 5, 12] {
        a.emit("chatMessage", line(message_type, "alone", &[], None))
            .await;
        wait_for_log(&[
            "chat line not delivered",
            "the sender is in no such group",
            &format!("message_type={message_type}"),
        ])
        .await;
    }
    a.emit("chatMessage", line(3, "emote", &[], None)).await;
    wait_for_log(&["kind=\"unexpected_type\""]).await;
    a.expect_quiet().await;
}

// covers: socketio:chat_auction.c2s.pm_block
#[tokio::test]
async fn pm_block_is_kept_and_not_enforced() {
    // The whisper block list is the client's own (official session S3.8): the server keeps the
    // notification and still delivers.
    let chat = TestChat::of(&[
        ("a", identity(701, "Ali", 1, DORION_1)),
        ("b", identity(702, "Bora", 1, DORION_1)),
    ]);
    let server = start_chat(chat, ChatLimits::DEVELOPMENT).await;
    let mut a = bound(&server, "a", 701, DORION_1).await;
    // The client sends `{}` and `{action: "unblock"}` at login, before its registration: kept for
    // the character the socket binds to, no violation.
    let mut b = connect(&server, "b").await;
    b.emit("pmBlock", json!({})).await;
    wait_for_log(&["pmBlock kept until the socket is bound"]).await;
    register(&mut b, "-1", DORION_1).await;
    wait_for_log(&["pmBlock kept", "character_id=702", "with_action=false"]).await;
    b.emit("pmBlock", json!({"action": "unblock"})).await;
    wait_for_log(&["pmBlock kept", "character_id=702", "with_action=true"]).await;
    a.emit("chatMessage", line(6, "still", &[], Some("702")))
        .await;
    assert_eq!(received(&mut b).await.2, "still");
    a.expect_quiet().await;
    assert!(!support::log_text().contains("client violation"));
}

#[tokio::test]
async fn flood_is_limited_and_recorded() {
    let limits = ChatLimits {
        messages_per_s: 1,
        burst: 2,
        max_text_chars: 255,
    };
    let chat = TestChat::of(&[("a", identity(801, "Ali", 1, DORION_1))]);
    let server = start_chat(chat, limits).await;
    let mut a = bound(&server, "a", 801, DORION_1).await;
    for n in 0..3 {
        a.emit("chatMessage", line(8, &format!("m{n}"), &[], None))
            .await;
    }
    assert_eq!(received(&mut a).await.2, "m0");
    assert_eq!(received(&mut a).await.2, "m1");
    a.expect_quiet().await;
    wait_for_log(&[
        "chat flood: lines over the rate refused",
        "character_id=801",
    ])
    .await;
    wait_for_log(&["kind=\"flood\""]).await;
}

#[tokio::test]
async fn over_long_and_empty_text_is_refused() {
    let limits = ChatLimits {
        messages_per_s: 10,
        burst: 10,
        max_text_chars: 5,
    };
    let chat = TestChat::of(&[("a", identity(901, "Ali", 1, DORION_1))]);
    let server = start_chat(chat, limits).await;
    let mut a = bound(&server, "a", 901, DORION_1).await;
    a.emit("chatMessage", line(8, "", &[], None)).await;
    wait_for_log(&["kind=\"malformed\"", "empty text"]).await;
    a.emit("chatMessage", line(8, "toolong", &[], None)).await;
    wait_for_log(&["kind=\"malformed\"", "text too long"]).await;
    a.expect_quiet().await;
    // Exactly the bound passes, counted in characters.
    a.emit("chatMessage", line(8, "çğış!", &[], None)).await;
    assert_eq!(received(&mut a).await.2, "çğış!");
}

#[tokio::test]
async fn non_ascii_text_round_trips() {
    let chat = TestChat::of(&[("a", identity(1001, "Ali", 1, DORION_1))]);
    let server = start_chat(chat, ChatLimits::DEVELOPMENT).await;
    let mut a = bound(&server, "a", 1001, DORION_1).await;
    let text = "Merhaba dünya — ışık 🌍";
    a.emit("chatMessage", line(8, text, &[], None)).await;
    assert_eq!(received(&mut a).await.2, text);
}

#[tokio::test]
async fn real_client_shapes_are_accepted() {
    // Official session 3: Say/Yell with IRP strings, Whisper with RMP, the types as JSON floats.
    let chat = TestChat::of(&[("a", identity(1101, "Ali", 1, DORION_1))]);
    let server = start_chat(chat, ChatLimits::DEVELOPMENT).await;
    let mut a = bound(&server, "a", 1101, DORION_1).await;
    a.emit(
        "chatMessage",
        json!({"IRP": ["1101"], "Message": "say", "MessageType": 1.0}),
    )
    .await;
    assert_eq!(received(&mut a).await.1, 1);
    a.emit(
        "chatMessage",
        json!({"Message": "self", "MessageType": 6.0, "RMP": "1101"}),
    )
    .await;
    // A whisper to oneself delivers nothing (no echo to the sender).
    a.expect_quiet().await;
}

#[tokio::test]
async fn re_registration_after_a_zone_change_rebinds() {
    let chat = TestChat::of(&[
        ("a", identity(1201, "Ali", 1, DORION_1)),
        ("b", identity(1202, "Bora", 2, DORION_2)),
    ]);
    let server = start_chat(chat.clone(), ChatLimits::DEVELOPMENT).await;
    let mut a = bound(&server, "a", 1201, DORION_1).await;
    let mut b = bound(&server, "b", 1202, DORION_2).await;
    // Ali changes to channel 2: the client sends ClientRegistration again (official session S3.5).
    chat.set("a", identity(1201, "Ali", 2, DORION_2));
    register(&mut a, "-1", DORION_2).await;
    wait_for_log(&["chat socket bound", "character_id=1201", "zone=7001"]).await;
    a.emit("chatMessage", line(2, "same channel now", &[], None))
        .await;
    assert_eq!(received(&mut a).await.2, "same channel now");
    assert_eq!(received(&mut b).await.2, "same channel now");
}

#[tokio::test]
async fn chat_text_is_never_logged() {
    let limits = ChatLimits {
        messages_per_s: 10,
        burst: 10,
        max_text_chars: 255,
    };
    let chat = TestChat::of(&[("a", identity(1301, "Ali", 1, DORION_1))]);
    let server = start_chat(chat, limits).await;
    let mut a = bound(&server, "a", 1301, DORION_1).await;
    let secret = "PrivateChatTextQ7Z";
    for message_type in [1, 2, 4, 6, 8, 3] {
        a.emit(
            "chatMessage",
            line(message_type, secret, &[1301], Some("1301")),
        )
        .await;
    }
    // Vacuum guard: the lines were handled and logged by type.
    wait_for_log(&["kind=\"unexpected_type\""]).await;
    wait_for_log(&["the sender is in no such group", "message_type=4"]).await;
    assert!(
        !support::log_text().contains(secret),
        "chat text in the log"
    );
}

#[tokio::test]
async fn a_say_without_a_known_range_reaches_only_the_sender() {
    let chat = TestChat::of(&[
        ("a", identity(1801, "Ali", 1, DORION_1)),
        ("b", identity(1802, "Bora", 1, DORION_1)),
    ]);
    let server = start_chat(chat, ChatLimits::DEVELOPMENT).await;
    let mut a = bound(&server, "a", 1801, DORION_1).await;
    let mut b = bound(&server, "b", 1802, DORION_1).await;
    a.emit("chatMessage", line(1, "alone", &[1802], None)).await;
    assert_eq!(received(&mut a).await.2, "alone");
    b.expect_quiet().await;
    wait_for_log(&["in-range set unknown, the Say line reaches the sender only"]).await;
}

#[tokio::test]
async fn a_stale_binding_answer_is_dropped() {
    // Fix round 1, I-2: one ask per socket at a time; an answer for an older registration neither
    // binds nor counts a mismatch.
    let chat = TestChat::of(&[("g", identity(1601, "Ali", 1, DORION_1))]);
    let server = start_chat(chat.clone(), ChatLimits::DEVELOPMENT).await;
    let mut socket = connect(&server, "g").await;
    // The first lookup is held; World still says channel 1 while the client already names 2.
    chat.hold();
    register(&mut socket, "-1", DORION_2).await;
    wait_for_log(&["chat binding lookup started"]).await;
    // The player is on channel 2 now; the client registers again while the first ask runs.
    chat.set("g", identity(1601, "Ali", 2, DORION_2));
    register(&mut socket, "-1", DORION_2).await;
    wait_for_log(&["chat registration waits for the running lookup"]).await;
    chat.release();
    wait_for_log(&["stale chat binding answer dropped"]).await;
    wait_for_log(&["chat socket bound", "character_id=1601", "zone=7001"]).await;
    assert!(
        !support::log_text().contains("binding_mismatch"),
        "the stale answer counted a mismatch"
    );
}

#[tokio::test]
async fn registrations_over_the_rate_are_a_violation() {
    let chat = TestChat::of(&[("g", identity(1901, "Ali", 1, DORION_1))]);
    let server = start_chat(chat, ChatLimits::DEVELOPMENT).await;
    let mut socket = connect(&server, "g").await;
    for _ in 0..8 {
        register(&mut socket, "-1", DORION_1).await;
    }
    wait_for_log(&["kind=\"flood\"", "registrations over the rate"]).await;
    // The ones within the rate still bind.
    wait_for_log(&["chat socket bound", "character_id=1901"]).await;
}

#[tokio::test]
async fn a_chat_line_that_does_not_decode_is_a_malformed_violation() {
    let chat = TestChat::of(&[("g", identity(2001, "Ali", 1, DORION_1))]);
    let server = start_chat(chat, ChatLimits::DEVELOPMENT).await;
    let mut socket = bound(&server, "g", 2001, DORION_1).await;
    socket
        .emit("chatMessage", json!({"Message": 5, "MessageType": 8}))
        .await;
    // Logged by shape, never the value.
    wait_for_log(&["kind=\"malformed\"", "Message:number"]).await;
    socket.expect_quiet().await;
}

#[tokio::test]
async fn a_disconnect_ends_the_binding() {
    let chat = TestChat::of(&[
        ("a", identity(2101, "Ali", 1, DORION_1)),
        ("b", identity(2102, "Bora", 1, DORION_1)),
    ]);
    let server = start_chat(chat, ChatLimits::DEVELOPMENT).await;
    let mut a = bound(&server, "a", 2101, DORION_1).await;
    let b = bound(&server, "b", 2102, DORION_1).await;
    b.close().await;
    wait_for_log(&["chat socket gone"]).await;
    // Bora's player id reaches nobody once the socket is gone.
    a.emit("chatMessage", line(6, "psst", &[], Some("2102")))
        .await;
    wait_for_log(&["chat line not delivered", "unknown or offline player id"]).await;
    a.expect_quiet().await;
}

/// A socket bound by a zone admission alone keeps nothing: a newer one takes over (K418 (2) keeps only a clan-verified
/// one).
#[tokio::test]
async fn a_newer_socket_of_the_character_takes_over() {
    let chat = TestChat::of(&[("g", identity(2201, "Ali", 1, DORION_1))]);
    let server = start_chat(chat, ChatLimits::DEVELOPMENT).await;
    let mut old = bound(&server, "g", 2201, DORION_1).await;
    let mut new = connect(&server, "g").await;
    register(&mut new, "-1", DORION_1).await;
    wait_for_n_logs(&["chat socket bound", "character_id=2201"], 2).await;
    // The older socket is unbound now; the newer one speaks for the character.
    old.emit("chatMessage", line(8, "old", &[], None)).await;
    wait_for_log(&["kind=\"unbound\""]).await;
    new.emit("chatMessage", line(8, "new", &[], None)).await;
    assert_eq!(received(&mut new).await.2, "new");
    old.expect_quiet().await;
}

/// Waits (bounded) until `count` log lines carry every part of `parts`.
async fn wait_for_n_logs(parts: &[&str], count: usize) {
    let deadline = tokio::time::Instant::now() + support::WAIT;
    loop {
        let found = support::log_text()
            .lines()
            .filter(|l| parts.iter().all(|p| l.contains(p)))
            .count();
        if found >= count {
            return;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "{count} lines with {parts:?} not logged (found {found})"
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn say_lines_waiting_for_their_range_are_bounded() {
    // Review N-4: one range ask at a time per socket, at most 8 Say lines waiting behind it.
    let limits = ChatLimits {
        messages_per_s: 50,
        burst: 50,
        max_text_chars: 255,
    };
    let chat = TestChat::of(&[("a", identity(2401, "Ali", 1, DORION_1))]);
    chat.set_in_range(2401, &[]);
    let server = start_chat(chat.clone(), limits).await;
    let mut a = bound(&server, "a", 2401, DORION_1).await;
    chat.hold_range();
    // The first line's ask is held, eight wait, the tenth is refused.
    for n in 0..10 {
        a.emit("chatMessage", line(1, &format!("s{n}"), &[], None))
            .await;
    }
    wait_for_log(&["kind=\"flood\"", "lines waiting for their hearers"]).await;
    chat.release_range();
    for n in 0..9 {
        assert_eq!(received(&mut a).await.2, format!("s{n}"));
    }
    a.expect_quiet().await;
}

#[tokio::test]
async fn a_repeated_ambiguous_registration_logs_info_once() {
    // Review N-3: the ambiguous line is an `info` once per socket per minute, then `debug`.
    // The log is process-wide (G-Q-68): three candidates make this test's lines its own, as no
    // other test of the binary has three players behind one address.
    let chat = TestChat::default();
    chat.add("shared", identity(2501, "Ali", 1, DORION_1));
    chat.add("shared", identity(2502, "Bora", 1, DORION_1));
    chat.add("shared", identity(2503, "Cem", 1, DORION_1));
    let server = start_chat(chat, ChatLimits::DEVELOPMENT).await;
    let mut socket = connect(&server, "shared").await;
    let ours = |level: &'static str| {
        move |l: &&str| {
            l.contains(level) && l.contains("rule=\"ambiguous\"") && l.contains("candidates=3")
        }
    };
    register(&mut socket, "-1", DORION_1).await;
    wait_for_log(&["INFO", "rule=\"ambiguous\"", "candidates=3"]).await;
    register(&mut socket, "-1", DORION_1).await;
    wait_for_log(&["DEBUG", "chat socket still ambiguous", "candidates=3"]).await;
    let log = support::log_text();
    assert_eq!(log.lines().filter(ours("DEBUG")).count(), 1, "vacuum guard");
    assert_eq!(log.lines().filter(ours("INFO")).count(), 1);
}

/// Fix round 1 (item 3): a global notice (`NoticeScope::Everyone`) reaches every verified clan
/// socket, also one whose player is in no instance (no presence was ever reported for it).
// covers: socketio:clan.s2c.notice_message
#[tokio::test]
async fn a_global_notice_reaches_a_verified_clan_socket_that_is_in_no_instance() {
    let server = start_chat(TestChat::default(), ChatLimits::DEVELOPMENT).await;
    let mut clan = verified_clan(&server, KNOWN_CHARACTER).await;
    let (event, _) = clan.next_event().await;
    assert_eq!(event, "message", "the handshake_login first");
    wait_for_log(&[
        "verified clan socket noted",
        &format!("character_id={KNOWN_CHARACTER}"),
    ])
    .await;
    server
        .notices
        .send(ro_social::ServerNotice {
            to: ro_social::NoticeScope::Everyone,
            text: "Herkese duyuru".to_owned(),
            top: true,
            shout: None,
        })
        .await;
    let (event, data) = clan.next_event().await;
    assert_eq!(event, "notice-message");
    assert_eq!(data["message"], json!("Herkese duyuru"));
    assert_eq!(data["position"], json!(1));
}

/// Chat E2E round 3 (item 3): a GM notice reaches the verified clan sockets it addresses as the
/// official top banner, the clan-socket `notice-message {type, message, event, position}`
/// (official session 3 S3.2): position 1 with ShowTopNotice, 0 without (guessed); a clan socket
/// of another character gets nothing.
// covers: socketio:clan.s2c.notice_message
#[tokio::test]
async fn a_gm_notice_reaches_the_verified_clan_sockets_as_the_top_banner() {
    let server = start_chat(TestChat::default(), ChatLimits::DEVELOPMENT).await;
    let mut clan = verified_clan(&server, KNOWN_CHARACTER).await;
    let (event, _) = clan.next_event().await;
    assert_eq!(event, "message", "the handshake_login first");
    wait_for_log(&[
        "verified clan socket noted",
        &format!("character_id={KNOWN_CHARACTER}"),
    ])
    .await;
    server
        .notices
        .send(ro_social::ServerNotice {
            to: ro_social::NoticeScope::Characters(vec![KNOWN_CHARACTER]),
            text: "Sunucu bakimi".to_owned(),
            top: true,
            shout: None,
        })
        .await;
    let (event, data) = clan.next_event().await;
    assert_eq!(event, "notice-message");
    assert_eq!(
        data,
        json!({"type": "notice", "message": "Sunucu bakimi", "event": "notice", "position": 1})
    );
    // The official key order is the order the server writes (the test client's map sorts keys).
    // This holds for the emitted frame because socketioxide 0.19 encodes a payload with
    // `serde_json::to_string`, which keeps the struct's field order; emitting a `serde_json::Value`
    // instead (`emit_value`, a sorted map) would change the order without failing this check.
    assert_eq!(
        serde_json::to_string(&ro_protocol::socketio::NoticeMessage::new(
            "Sunucu bakimi".to_owned(),
            1
        ))
        .unwrap(),
        r#"{"type":"notice","message":"Sunucu bakimi","event":"notice","position":1}"#,
        "the official key order"
    );
    server
        .notices
        .send(ro_social::ServerNotice {
            to: ro_social::NoticeScope::Characters(vec![KNOWN_CHARACTER + 1]),
            text: "baskasina".to_owned(),
            top: true,
            shout: None,
        })
        .await;
    clan.expect_quiet().await;
    server
        .notices
        .send(ro_social::ServerNotice {
            to: ro_social::NoticeScope::Everyone,
            text: "herkese".to_owned(),
            top: false,
            shout: None,
        })
        .await;
    let (event, data) = clan.next_event().await;
    assert_eq!(event, "notice-message");
    assert_eq!(data["position"], json!(0));
    // The wire tap is off in `start_chat`, so the text could only come from a log line.
    assert!(
        !support::log_text().contains("Sunucu bakimi"),
        "notice text in the log"
    );
}

/// Every report of `server` until none came for a while (the test plays the server wiring).
async fn reports(server: &mut Running) -> Vec<SocialReport> {
    let mut got = Vec::new();
    while let Ok(Some(report)) =
        tokio::time::timeout(Duration::from_millis(300), server.reports.recv()).await
    {
        got.push(report);
    }
    got
}

/// P9-288: a violation of a bound socket reaches the server for its character, so the rules of the player's
/// instance see it; one of an unbound socket never does, whatever character it would name.
#[tokio::test]
async fn a_bound_sockets_violation_is_reported_for_its_character_and_a_strangers_is_not() {
    let limits = ChatLimits {
        messages_per_s: 1,
        burst: 2,
        max_text_chars: 255,
    };
    let chat = TestChat::of(&[("a", identity(801, "Ali", 1, DORION_1))]);
    let mut server = start_chat(chat, limits).await;
    let mut stranger = connect(&server, "stranger").await;
    register(&mut stranger, "-1", DORION_1).await;
    for n in 0..3 {
        stranger
            .emit("chatMessage", line(8, &format!("s{n}"), &[], None))
            .await;
    }
    stranger.expect_quiet().await;
    let mut a = bound(&server, "a", 801, DORION_1).await;
    for n in 0..3 {
        a.emit("chatMessage", line(8, &format!("m{n}"), &[], None))
            .await;
    }
    assert_eq!(received(&mut a).await.2, "m0");
    assert_eq!(received(&mut a).await.2, "m1");
    a.expect_quiet().await;
    assert_eq!(
        reports(&mut server).await,
        [SocialReport {
            character: 801,
            violation: SocialViolation::Flood,
            service: "chat",
            detail: "over the rate",
        }]
    );
}

/// P9-288: a chat type the service does not take is reported with the bound character too.
#[tokio::test]
async fn a_bound_sockets_unexpected_type_is_reported() {
    let chat = TestChat::of(&[("a", identity(802, "Ayse", 1, DORION_1))]);
    let mut server = start_chat(chat, ChatLimits::DEVELOPMENT).await;
    let mut a = bound(&server, "a", 802, DORION_1).await;
    a.emit("chatMessage", line(3, "emote", &[], None)).await;
    a.expect_quiet().await;
    assert_eq!(
        reports(&mut server).await,
        [SocialReport {
            character: 802,
            violation: SocialViolation::UnexpectedType,
            service: "chat",
            detail: "message type not taken",
        }]
    );
}

/// P9-288: a clan socket whose claim disagrees with its session is reported for the character the session
/// selected, never for the claimed one.
#[tokio::test]
async fn a_clan_claim_of_another_character_is_reported_for_the_sessions_own() {
    let mut server = start_chat(TestChat::default(), ChatLimits::DEVELOPMENT).await;
    let mut clan = verified_clan(&server, KNOWN_CHARACTER + 1).await;
    clan.expect_quiet().await;
    assert_eq!(
        reports(&mut server).await,
        [SocialReport {
            character: KNOWN_CHARACTER,
            violation: SocialViolation::BindingMismatch,
            service: "clan",
            detail: "character_id mismatch: the session selected another character, no handshake_login",
        }]
    );
}

/// K384 (6), RE K384.1: a rare item reaches every verified clan socket as the `shout-iteminfo` card, never as the
/// banner; its keys are texts, `room_type` 5 and `proc_idx` 1 as in every recorded card.
// covers: socketio:clan.s2c.shout_item
#[tokio::test]
async fn a_rare_item_reaches_the_clan_sockets_as_the_shout_card() {
    let server = start_chat(TestChat::default(), ChatLimits::DEVELOPMENT).await;
    let mut clan = verified_clan(&server, KNOWN_CHARACTER).await;
    let (event, _) = clan.next_event().await;
    assert_eq!(event, "message", "the handshake_login first");
    wait_for_log(&[
        "verified clan socket noted",
        &format!("character_id={KNOWN_CHARACTER}"),
    ])
    .await;
    server
        .notices
        .send(ro_social::ServerNotice {
            to: ro_social::NoticeScope::Everyone,
            text: "Aras upgraded an item".to_owned(),
            top: true,
            shout: Some(ro_social::ItemShout {
                player_name: "Aras".to_owned(),
                item: 120_110_109,
                kind: 5,
                target_name: "BlackSmith".to_owned(),
                zone: 7000,
                zone_number: 7006,
                zone_name: "Dorion 7".to_owned(),
            }),
        })
        .await;
    let (event, data) = clan.next_event().await;
    assert_eq!(event, "shout-iteminfo");
    assert_eq!(
        data,
        json!({
            "player_name": "Aras", "target_name": "BlackSmith", "item_num": "120110109",
            "shout_type": "5", "base_zoneid": "7000", "zone_id": "7006", "zone_name": "Dorion 7",
            "room_type": "5", "proc_idx": "1",
        })
    );
    clan.expect_quiet().await;
}

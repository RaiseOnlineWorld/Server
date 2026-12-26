//! Chat across zone change and restart (plan Phase 2 Task 30; G-P2-14; Task 18 review M-1, M-2):
//! World's presence updates keep the chat bindings with the players (a leave ends a binding, an
//! admission checks the waiting registrations again), a registration that names the zone the
//! player is being transferred into waits without a violation, a reconnect after a server restart
//! (a fresh handshake) is bound once the player is back in the game, and the request targets the
//! official server's parser accepts are served.
//!
//! Real sockets on a running server. The test plays World: the test directory binds a socket by
//! its handshake `GUID` (the production rule, the peer address and the registration, is the
//! wiring's) and the test sends World's presence updates itself.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::net::{IpAddr, Ipv4Addr};

use ro_social::{ChatIdentity, ChatLimits, Presence, PresenceUpdate};
use serde_json::{Value, json};
use support::{
    Running, SioClient, TestChat, WAIT, log_text, raw_upgrade, start_chat, wait_for_log,
};

const CHAT: &str = "chat.riseonlineworld.com";
const DORION_1: i32 = 7000;
const DORION_2: i32 = 7001;
const LUNASKAR: i32 = 2000;
/// The address every test socket comes from.
const LOOPBACK: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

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

/// An admission of `character` from the test sockets' address.
fn online(character: i64, zone_number: i32, instance: u32) -> PresenceUpdate {
    online_from(character, zone_number, instance, Some(LOOPBACK))
}

fn online_from(
    character: i64,
    zone_number: i32,
    instance: u32,
    peer: Option<IpAddr>,
) -> PresenceUpdate {
    PresenceUpdate {
        character,
        presence: Presence::Online {
            zone_number,
            instance,
            peer,
        },
    }
}

/// How many log lines carry every part of `parts`.
fn count(parts: &[&str]) -> usize {
    log_text()
        .lines()
        .filter(|l| parts.iter().all(|p| l.contains(p)))
        .count()
}

fn offline(character: i64) -> PresenceUpdate {
    PresenceUpdate {
        character,
        presence: Presence::Offline,
    }
}

/// A chat socket in the R-09 form: a fresh engine.io handshake with its own query nonces
/// (`?EIO=4&transport=websocket&t=..&GUID=..&RND=..&TKN=..`, official session 3), no session id.
async fn connect(server: &Running, guid: &str) -> SioClient {
    SioClient::connect(
        server.chat_auction,
        CHAT,
        Some(&server.cert),
        &format!("&GUID={guid}&RND=249305&TKN=t"),
    )
    .await
}

async fn register(client: &mut SioClient, zone: i32) {
    client
        .emit(
            "ClientRegistration",
            json!({"clanID": "-1", "zoneID": zone.to_string()}),
        )
        .await;
}

async fn bound(server: &Running, guid: &str, character: i64, zone: i32) -> SioClient {
    let mut client = connect(server, guid).await;
    register(&mut client, zone).await;
    wait_for_log(&["chat socket bound", &format!("character_id={character}")]).await;
    client
}

fn line(message_type: i32, text: &str, rmp: Option<i64>) -> Value {
    let mut value = json!({"Message": text, "MessageType": message_type});
    if let Some(id) = rmp {
        value["RMP"] = json!(id.to_string());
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

/// Waits (bounded) until `count` log lines carry every part of `parts`.
async fn wait_for_n_logs(parts: &[&str], count: usize) {
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let found = log_text()
            .lines()
            .filter(|l| parts.iter().all(|p| l.contains(p)))
            .count();
        if found >= count {
            return;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "{found} of {count} lines with {parts:?}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}

/// Task 18 review M-1: a whisper follows its target across a zone change. Without the transfer
/// record (plan Task 27) the change is the leave of the old admission, then the admission in the
/// new zone; the client's registration of the new zone can come between the two. Nothing is
/// bound then and nothing is a violation; the admission's presence update binds the socket.
#[tokio::test]
async fn whisper_follows_a_zone_change() {
    let chat = TestChat::of(&[
        ("a", identity(3101, "Ali", 1, DORION_1)),
        ("b", identity(3102, "Bora", 1, DORION_1)),
    ]);
    let server = start_chat(chat.clone(), ChatLimits::DEVELOPMENT).await;
    let mut a = bound(&server, "a", 3101, DORION_1).await;
    let mut b = bound(&server, "b", 3102, DORION_1).await;

    // Bora takes a gate to Lunaskar: World sees its Dorion admission leave first.
    chat.clear("b");
    server.presence.update(offline(3102)).await;
    wait_for_log(&[
        "chat binding ended: the player left the game",
        "character_id=3102",
    ])
    .await;
    a.emit("chatMessage", line(6, "nerede", Some(3102))).await;
    wait_for_log(&["chat line not delivered", "unknown or offline player id"]).await;

    // The client registers Lunaskar before World admits Bora there.
    register(&mut b, LUNASKAR).await;
    wait_for_log(&["no character found for the chat socket"]).await;
    chat.set("b", identity(3102, "Bora", 3, LUNASKAR));
    server.presence.update(online(3102, LUNASKAR, 3)).await;
    wait_for_log(&[
        "chat registration checked again at an admission",
        "zone=2000",
    ])
    .await;
    wait_for_log(&["chat socket bound", "character_id=3102", "zone=2000"]).await;

    // The whisper finds Bora in Lunaskar (and does not echo to the sender).
    a.emit("chatMessage", line(6, "merhaba", Some(3102))).await;
    assert_eq!(
        received(&mut b).await,
        ("Ali".to_owned(), 6, "merhaba".to_owned())
    );
    a.expect_quiet().await;
    // Yell follows Bora's new instance: Ali in Dorion does not hear it.
    b.emit("chatMessage", line(2, "lunaskar", None)).await;
    assert_eq!(received(&mut b).await.2, "lunaskar");
    a.expect_quiet().await;
    assert!(
        !log_text().contains("binding_mismatch"),
        "a zone change is no violation"
    );
}

/// Task 18 review M-2 and N-2: while World transfers the player into the zone it registers, the
/// socket waits (no violation) and stays the character's one binding: the admission binds it, a
/// repeated registration rebinds the same socket, and a whisper reaches it once.
#[tokio::test]
async fn re_registration_after_transfer_keeps_one_binding() {
    let chat = TestChat::of(&[
        ("a", identity(3201, "Ali", 1, DORION_1)),
        ("b", identity(3202, "Bora", 1, DORION_1)),
    ]);
    let server = start_chat(chat.clone(), ChatLimits::DEVELOPMENT).await;
    let mut a = bound(&server, "a", 3201, DORION_1).await;
    let mut b = bound(&server, "b", 3202, DORION_1).await;

    // World has started Bora's transfer to Lunaskar; Bora is still admitted in Dorion.
    chat.set(
        "b",
        ChatIdentity {
            transfer_to: Some(LUNASKAR),
            ..identity(3202, "Bora", 1, DORION_1)
        },
    );
    register(&mut b, LUNASKAR).await;
    wait_for_log(&["chat socket waits for its player's transfer"]).await;

    chat.set("b", identity(3202, "Bora", 3, LUNASKAR));
    server.presence.update(online(3202, LUNASKAR, 3)).await;
    wait_for_log(&["chat socket bound", "character_id=3202", "zone=2000"]).await;
    // The client registers again (it does at every change): the same socket, one binding.
    register(&mut b, LUNASKAR).await;
    wait_for_n_logs(&["chat socket bound", "character_id=3202", "zone=2000"], 2).await;

    a.emit("chatMessage", line(6, "tek", Some(3202))).await;
    assert_eq!(received(&mut b).await.2, "tek");
    a.expect_quiet().await;
    b.expect_quiet().await;
    assert!(
        !log_text().contains("binding_mismatch"),
        "a socket in transfer is no violation"
    );
}

/// G-P2-14 (R-09): after a server restart the client reconnects to the same address with a fresh
/// handshake (new nonces, no session id) and sends its registration again. The restarted server
/// knows nobody until the player logs in again; World's admission then binds the socket, through
/// the directory, never from the URL.
#[tokio::test]
async fn reconnect_after_restart_is_accepted() {
    let before = TestChat::of(&[("g1", identity(3301, "Ali", 1, DORION_1))]);
    let first = start_chat(before, ChatLimits::DEVELOPMENT).await;
    let mut old = bound(&first, "g1", 3301, DORION_1).await;
    drop(first);
    assert!(
        old.closed_within(WAIT).await,
        "the restart closed the socket"
    );

    let after = TestChat::default();
    let second = start_chat(after.clone(), ChatLimits::DEVELOPMENT).await;
    let mut socket = connect(&second, "g2").await;
    register(&mut socket, DORION_1).await;
    wait_for_log(&["no character found for the chat socket"]).await;

    // The player logs in again: World admits it and announces it.
    after.set("g2", identity(3301, "Ali", 1, DORION_1));
    second.presence.update(online(3301, DORION_1, 1)).await;
    wait_for_log(&["chat socket bound", "character_id=3301", "zone=7000"]).await;
    socket
        .emit("chatMessage", line(8, "geri geldim", None))
        .await;
    assert_eq!(received(&mut socket).await.2, "geri geldim");
}

/// A reconnect whose player does not come back (its session ended) stays unbound: its lines are
/// refused, and neither its leave nor another player's admission in its zone binds it (the update
/// only makes the directory be asked again).
#[tokio::test]
async fn reconnect_with_ended_session_is_refused() {
    let chat = TestChat::default();
    let server = start_chat(chat.clone(), ChatLimits::DEVELOPMENT).await;
    let mut socket = connect(&server, "g3").await;
    register(&mut socket, DORION_1).await;
    wait_for_log(&["no character found for the chat socket"]).await;

    server.presence.update(offline(3401)).await;
    // Review M-2: an admission from another address does not look this socket up again.
    let elsewhere = Some(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 9)));
    server
        .presence
        .update(online_from(3403, DORION_1, 1, elsewhere))
        .await;
    chat.set("other", identity(3402, "Kaan", 1, DORION_1));
    server.presence.update(online(3402, DORION_1, 1)).await;
    wait_for_log(&["chat registration checked again at an admission"]).await;
    wait_for_n_logs(&["no character found for the chat socket"], 2).await;
    assert_eq!(
        count(&["chat registration checked again at an admission"]),
        1,
        "only the admission from the socket's address"
    );

    socket.emit("chatMessage", line(8, "kimse", None)).await;
    wait_for_log(&["kind=\"unbound\"", "chat line of an unbound socket"]).await;
    socket.expect_quiet().await;
    let bound_here = log_text()
        .lines()
        .filter(|l| l.contains("chat socket bound"))
        .filter(|l| l.contains("character_id=3401") || l.contains("character_id=3402"))
        .count();
    assert_eq!(bound_here, 0, "nothing was bound");
}

/// Task 18 review M-1: a logout (a kick or ban takes the same leave path) ends the binding: the
/// player's lines are refused and whispers do not reach it. Its next admission binds the socket's
/// last registration again.
#[tokio::test]
async fn logout_removes_presence() {
    let chat = TestChat::of(&[
        ("a", identity(3501, "Ali", 1, DORION_1)),
        ("b", identity(3502, "Bora", 1, DORION_1)),
    ]);
    let server = start_chat(chat.clone(), ChatLimits::DEVELOPMENT).await;
    let mut a = bound(&server, "a", 3501, DORION_1).await;
    let mut b = bound(&server, "b", 3502, DORION_1).await;

    chat.clear("b");
    server.presence.update(offline(3502)).await;
    wait_for_log(&[
        "chat binding ended: the player left the game",
        "character_id=3502",
    ])
    .await;
    a.emit("chatMessage", line(6, "orada misin", Some(3502)))
        .await;
    wait_for_log(&["chat line not delivered", "unknown or offline player id"]).await;
    b.emit("chatMessage", line(8, "hala buradayim", None)).await;
    wait_for_log(&["kind=\"unbound\"", "chat line of an unbound socket"]).await;
    a.expect_quiet().await;
    b.expect_quiet().await;

    // Bora logs in again: the socket's last registration binds again.
    chat.set("b", identity(3502, "Bora", 1, DORION_1));
    server.presence.update(online(3502, DORION_1, 1)).await;
    wait_for_n_logs(&["chat socket bound", "character_id=3502"], 2).await;
    a.emit("chatMessage", line(6, "hos geldin", Some(3502)))
        .await;
    assert_eq!(received(&mut b).await.2, "hos geldin");
}

/// G-P2-14: the restarted client's reconnects ended in hyper's `invalid URI`. A target with bytes
/// the official server's parser (Node.js) accepts and the `http` crate refuses is served, and the
/// handler reads the decoded query (the socket binds by its GUID `a<b>`); the form of the target is
/// logged without its values. A target hyper still refuses (a control byte) is answered 400 and its
/// form logged the same way: the evidence for the next restart.
#[tokio::test]
async fn a_reconnect_target_with_bytes_node_accepts_is_served() {
    let chat = TestChat::of(&[("a<b>", identity(4201, "Ayla", 1, DORION_1))]);
    let server = start_chat(chat, ChatLimits::DEVELOPMENT).await;
    let (status, io) = raw_upgrade(
        server.chat_auction,
        CHAT,
        Some(&server.cert),
        b"/socket.io/?EIO=4&transport=websocket&t=1&GUID=a<b>&RND=1&TKN=t\"x",
    )
    .await;
    assert_eq!(status, "HTTP/1.1 101 Switching Protocols");
    wait_for_log(&[
        "request target bytes the http parser refuses were percent-encoded",
        "GUID:4[\"printable-refused\"]",
        "TKN:3[\"printable-refused\"]",
    ])
    .await;
    let mut socket = SioClient::over_upgraded(io)
        .await
        .expect("the Socket.IO connect over the upgraded stream");
    register(&mut socket, DORION_1).await;
    wait_for_log(&["chat socket bound", "character_id=4201"]).await;

    // Vacuum guard: a byte nobody accepts is still refused, and logged by form.
    let (status, _) = raw_upgrade(
        server.chat_auction,
        CHAT,
        Some(&server.cert),
        b"/socket.io/?EIO=4&transport=websocket&t=1&GUID=a\x01b&RND=1&TKN=t",
    )
    .await;
    assert!(status.starts_with("HTTP/1.1 400"), "{status}");
    wait_for_log(&[
        "request target the http parser refuses",
        "GUID:3[\"control\"]",
    ])
    .await;
    let text = log_text();
    assert!(
        !text.contains("a<b>") && !text.contains("t\"x"),
        "a query value in the log"
    );
}

/// Review I-1: a lookup that is in flight when the player leaves (a kick or ban) cannot bind the
/// socket again afterwards: the leave makes its answer stale, and the fresh lookup finds nobody.
#[tokio::test]
async fn a_lookup_in_flight_at_a_leave_does_not_rebind() {
    let chat = TestChat::of(&[("k", identity(3601, "Kemal", 1, DORION_1))]);
    let server = start_chat(chat.clone(), ChatLimits::DEVELOPMENT).await;
    let mut socket = bound(&server, "k", 3601, DORION_1).await;
    // A registration whose lookup World answers while Kemal is still in the game; held.
    chat.hold();
    register(&mut socket, DORION_1).await;
    wait_for_n_logs(&["chat binding lookup started"], 2).await;
    // Kemal is kicked.
    chat.clear("k");
    server.presence.update(offline(3601)).await;
    wait_for_log(&[
        "chat binding ended: the player left the game",
        "character_id=3601",
    ])
    .await;
    chat.release();
    wait_for_log(&["stale chat binding answer dropped"]).await;
    wait_for_log(&["no character found for the chat socket"]).await;
    socket
        .emit("chatMessage", line(8, "hala buradayim", None))
        .await;
    wait_for_log(&["kind=\"unbound\"", "chat line of an unbound socket"]).await;
    socket.expect_quiet().await;
    assert_eq!(
        count(&["chat socket bound", "character_id=3601"]),
        1,
        "bound once, before the kick"
    );
}

/// G-Q-74 (Task 30 review m-1): an admission from another address leaves a lookup in flight as
/// it is (it cannot change who is behind the socket's address); one from the socket's address
/// makes it stale, and the socket is looked up again. The answer is judged when it comes, against
/// the updates since its lookup started (P9-293, `News`).
#[tokio::test]
async fn an_admission_from_another_address_leaves_a_lookup_in_flight() {
    let chat = TestChat::of(&[("s", identity(4301, "Selin", 1, DORION_1))]);
    let server = start_chat(chat.clone(), ChatLimits::DEVELOPMENT).await;
    let mut socket = connect(&server, "s").await;
    chat.hold();
    register(&mut socket, DORION_1).await;
    wait_for_log(&["chat binding lookup started"]).await;
    let stale = "stale chat binding answer dropped";
    let elsewhere = Some(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 9)));
    server
        .presence
        .update(online_from(4302, LUNASKAR, 3, elsewhere))
        .await;
    // The chat task takes its commands in order: the update is applied before the answer that
    // the release lets through.
    chat.release();
    wait_for_log(&["chat socket bound", "character_id=4301"]).await;
    assert_eq!(count(&[stale]), 0, "not made stale");
    assert_eq!(count(&["chat binding lookup started"]), 1, "asked once");

    // Control: from the socket's own address the lookup in flight is made stale: its answer is
    // dropped and the registration is asked for again.
    chat.hold();
    register(&mut socket, DORION_1).await;
    wait_for_n_logs(&["chat binding lookup started"], 2).await;
    server.presence.update(online(4304, LUNASKAR, 3)).await;
    chat.release();
    wait_for_log(&[stale]).await;
    wait_for_n_logs(&["chat binding lookup started"], 3).await;
    assert_eq!(count(&[stale]), 1, "the one answer in flight at the update");
}

/// Review I-2: a socket a newer one took over is not looked up again by an admission into its
/// zone: the newer socket keeps the binding, also after the old one goes.
#[tokio::test]
async fn a_superseded_socket_is_not_checked_again() {
    let chat = TestChat::of(&[("g", identity(3701, "Ali", 1, DORION_1))]);
    let server = start_chat(chat.clone(), ChatLimits::DEVELOPMENT).await;
    let mut old = bound(&server, "g", 3701, DORION_1).await;
    let mut new = connect(&server, "g").await;
    register(&mut new, DORION_1).await;
    wait_for_n_logs(&["chat socket bound", "character_id=3701"], 2).await;
    // Kaan's socket waits for Kaan's admission.
    let mut kaan = connect(&server, "v").await;
    register(&mut kaan, DORION_1).await;
    wait_for_log(&["no character found for the chat socket"]).await;
    chat.set("v", identity(3702, "Kaan", 1, DORION_1));
    server.presence.update(online(3702, DORION_1, 1)).await;
    wait_for_log(&["chat socket bound", "character_id=3702"]).await;
    // Ali's two sockets and Kaan's registration, then Kaan's waiting socket: not the old one.
    assert_eq!(count(&["chat binding lookup started"]), 4);

    new.emit("chatMessage", line(8, "yeni", None)).await;
    assert_eq!(received(&mut new).await.2, "yeni");
    old.emit("chatMessage", line(8, "eski", None)).await;
    wait_for_log(&["kind=\"unbound\"", "chat line of an unbound socket"]).await;
    old.close().await;
    wait_for_log(&["chat socket gone"]).await;
    new.emit("chatMessage", line(8, "hala", None)).await;
    assert_eq!(received(&mut new).await.2, "hala");
}

/// Review M-1: a client's registration is judged once. A server-side re-check that still finds no
/// confirming character records no second `binding_mismatch`.
#[tokio::test]
async fn a_recheck_records_no_second_mismatch() {
    let chat = TestChat::of(&[("m", identity(3801, "Mert", 2, DORION_2))]);
    let server = start_chat(chat, ChatLimits::DEVELOPMENT).await;
    let mut socket = connect(&server, "m").await;
    register(&mut socket, DORION_1).await;
    wait_for_log(&["kind=\"binding_mismatch\"", "detail=\"zone\""]).await;
    server.presence.update(online(3802, DORION_1, 1)).await;
    wait_for_log(&["chat re-check found no confirming character"]).await;
    assert_eq!(count(&["kind=\"binding_mismatch\""]), 1);
}

/// Review M-6: an admission without a leave before it (a lost leave update, or a transfer once
/// Task 27 announces one) moves the bound socket's scope: its Yell reaches the new instance only.
#[tokio::test]
async fn a_bound_socket_follows_its_player_to_a_new_instance() {
    let chat = TestChat::of(&[
        ("a", identity(3901, "Ali", 1, DORION_1)),
        ("b", identity(3902, "Bora", 1, DORION_1)),
    ]);
    let server = start_chat(chat, ChatLimits::DEVELOPMENT).await;
    let mut a = bound(&server, "a", 3901, DORION_1).await;
    let mut b = bound(&server, "b", 3902, DORION_1).await;
    // Vacuum guard: in one instance Yell reaches both.
    a.emit("chatMessage", line(2, "birlikte", None)).await;
    assert_eq!(received(&mut a).await.2, "birlikte");
    assert_eq!(received(&mut b).await.2, "birlikte");

    server.presence.update(online(3901, LUNASKAR, 3)).await;
    wait_for_log(&[
        "chat binding follows the player",
        "character_id=3901",
        "zone=2000",
    ])
    .await;
    a.emit("chatMessage", line(2, "uzaktan", None)).await;
    assert_eq!(received(&mut a).await.2, "uzaktan");
    b.expect_quiet().await;
    b.emit("chatMessage", line(2, "burada", None)).await;
    assert_eq!(received(&mut b).await.2, "burada");
    a.expect_quiet().await;
}

/// Review M-7: lost presence updates look every registered socket up again: a waiting socket
/// whose player is in the game now binds, a bound one whose player left is unbound.
#[tokio::test]
async fn resync_looks_every_registered_socket_up_again() {
    let chat = TestChat::default();
    let server = start_chat(chat.clone(), ChatLimits::DEVELOPMENT).await;
    let mut socket = connect(&server, "r").await;
    register(&mut socket, DORION_1).await;
    wait_for_log(&["no character found for the chat socket"]).await;

    chat.set("r", identity(4001, "Rana", 1, DORION_1));
    server.presence.resync().await;
    wait_for_log(&["presence updates lost: chat bindings checked again"]).await;
    wait_for_log(&["chat socket bound", "character_id=4001"]).await;

    chat.clear("r");
    server.presence.resync().await;
    wait_for_n_logs(&["no character found for the chat socket"], 2).await;
    socket.emit("chatMessage", line(8, "kimse yok", None)).await;
    wait_for_log(&["kind=\"unbound\"", "chat line of an unbound socket"]).await;

    // G-Q-74 (Task 30 review m-2): a lookup in flight at a resync is not trusted: its answer is
    // dropped as stale and the socket is looked up again, once.
    let started = count(&["chat binding lookup started"]);
    chat.hold();
    register(&mut socket, DORION_1).await;
    wait_for_n_logs(&["chat binding lookup started"], started + 1).await;
    chat.set("r", identity(4001, "Rana", 1, DORION_1));
    server.presence.resync().await;
    wait_for_n_logs(&["presence updates lost: chat bindings checked again"], 3).await;
    chat.release();
    wait_for_log(&["stale chat binding answer dropped"]).await;
    wait_for_n_logs(&["chat socket bound", "character_id=4001"], 2).await;
    assert_eq!(
        count(&["chat binding lookup started"]),
        started + 2,
        "the held one and one again"
    );
}

/// P9-293 (4): a lookup that gets no whole answer decides nothing, so a bound socket keeps its binding.
/// Before, it was unbound until its next registration.
#[tokio::test]
async fn a_lookup_without_an_answer_keeps_the_binding() {
    let chat = TestChat::of(&[("w", identity(4101, "Nur", 1, DORION_1))]);
    let server = start_chat(chat.clone(), ChatLimits::DEVELOPMENT).await;
    let mut socket = bound(&server, "w", 4101, DORION_1).await;
    chat.answer_nothing(true);
    server.presence.resync().await;
    wait_for_log(&[
        "chat binding kept without a whole answer",
        "character_id=4101",
    ])
    .await;
    socket
        .emit("chatMessage", line(8, "still here", None))
        .await;
    assert_eq!(received(&mut socket).await.2, "still here");
}

/// P9-293 (5): a presence update makes stale only the lookups it concerns. An admission from another address
/// and the leave of a player who is no candidate leave the lookup in flight standing: its answer binds the
/// socket, without a second lookup.
#[tokio::test]
async fn an_update_that_does_not_concern_a_lookup_leaves_it_standing() {
    let chat = TestChat::of(&[("s", identity(4201, "Selin", 1, DORION_1))]);
    let server = start_chat(chat.clone(), ChatLimits::DEVELOPMENT).await;
    chat.hold();
    let mut socket = connect(&server, "s").await;
    register(&mut socket, DORION_1).await;
    wait_for_log(&["chat binding lookup started"]).await;
    // A documentation address (RFC 5737), not the test sockets' one.
    let elsewhere = IpAddr::V4(Ipv4Addr::new(192, 0, 2, 7));
    server
        .presence
        .update(online_from(4202, LUNASKAR, 3, Some(elsewhere)))
        .await;
    server.presence.update(offline(4203)).await;
    chat.release();
    wait_for_log(&["chat socket bound", "character_id=4201"]).await;
    assert_eq!(
        count(&["chat binding lookup started"]),
        1,
        "the first answer decided"
    );
    assert_eq!(count(&["stale chat binding answer dropped"]), 0);
    socket
        .emit("chatMessage", line(8, "first answer", None))
        .await;
    assert_eq!(received(&mut socket).await.2, "first answer");
}

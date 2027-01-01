//! The end of a login session closes its side-service sockets (Phase 8 Task 19, "a kick closes every link"):
//! the verified clan socket of the session's character (the friends, the tickets and the item windows ride on
//! it), its bound auction socket and its bound chat socket. The sockets of another character, and a socket
//! that never proved a session, stay open. Real sockets on a running server; the test plays World and the
//! wiring, which hand World's session ends to [`ro_social::SessionSockets::close`].

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

mod support;

use ro_social::{ChatIdentity, ChatLimits, Presence, PresenceUpdate};
use serde_json::json;
use support::{
    KNOWN_CHARACTER, KNOWN_SESSION, QUIET, Running, SioClient, TestChat, WAIT, start_chat,
    wait_for_log,
};

const CHAT: &str = "chat.riseonlineworld.com";
const AUCTION: &str = "auction.riseonlineworld.com";
const CLAN: &str = "clan.riseonlineworld.com";
const DORION_1: i32 = 7000;
/// Another player, whose sockets the end of the session must not touch.
const OTHER: i64 = 101;

fn identity(character: i64, name: &str) -> ChatIdentity {
    ChatIdentity {
        account: character,
        character,
        name: name.to_owned(),
        nation: 1,
        is_gm: false,
        zone_number: DORION_1,
        instance: 1,
        clan_id: -1,
        transfer_to: None,
    }
}

/// A chat socket with the handshake `GUID` `guid`, registered and bound to `character`.
async fn bound_chat(server: &Running, guid: &str, character: i64) -> SioClient {
    let query = format!("&GUID={guid}&RND=r&TKN=t");
    let mut client =
        SioClient::connect(server.chat_auction, CHAT, Some(&server.cert), &query).await;
    let registration = json!({"clanID": "-1", "zoneID": DORION_1.to_string()});
    client.emit("ClientRegistration", registration).await;
    wait_for_log(&["chat socket bound", &format!("character_id={character}")]).await;
    client
}

/// The clan socket of [`KNOWN_SESSION`], past its `handshake_login`.
async fn verified_clan(server: &Running) -> SioClient {
    let query = format!("&character_id={KNOWN_CHARACTER}&session_key={KNOWN_SESSION}");
    let mut client = SioClient::connect(server.clan, CLAN, Some(&server.cert), &query).await;
    let (event, data) = client.next_event().await;
    assert_eq!(
        (event.as_str(), &data["sub_type"]),
        ("message", &json!("handshake_login"))
    );
    client
}

/// The auction socket of [`KNOWN_SESSION`], bound by its `pazarItems`.
async fn bound_auction(server: &Running) -> SioClient {
    let mut client = SioClient::connect(server.chat_auction, AUCTION, Some(&server.cert), "").await;
    let claim = json!({
        "character_id": KNOWN_CHARACTER.to_string(),
        "session_key": KNOWN_SESSION,
        "hash": ro_social::registration_hash(&support::chat_salt(), KNOWN_CHARACTER, KNOWN_SESSION),
    });
    client.emit("pazarItems", claim).await;
    wait_for_log(&[
        "service=\"auction\"",
        &format!("character_id={KNOWN_CHARACTER}"),
        "bound",
    ])
    .await;
    client
}

#[tokio::test]
async fn the_end_of_a_session_closes_the_sockets_of_its_character_and_no_other() {
    let chat = TestChat::of(&[
        ("own", identity(KNOWN_CHARACTER, "Tester")),
        ("other", identity(OTHER, "Bea")),
    ]);
    let server = start_chat(chat, ChatLimits::DEVELOPMENT).await;
    let mut own_chat = bound_chat(&server, "own", KNOWN_CHARACTER).await;
    let mut other_chat = bound_chat(&server, "other", OTHER).await;
    let mut clan = verified_clan(&server).await;
    let mut auction = bound_auction(&server).await;
    // A clan socket without a session names nobody.
    let mut stranger = SioClient::connect(server.clan, CLAN, Some(&server.cert), "").await;

    // Vacuum guard: the end of a session whose character has no socket closes nothing.
    assert_eq!(server.sessions.close(OTHER + 1).await, 0);
    assert!(!clan.closed_within(QUIET).await, "closed by another's end");

    // The clan and the auction socket here, the chat socket in the chat task's turn.
    assert_eq!(server.sessions.close(KNOWN_CHARACTER).await, 2);
    assert!(clan.closed_within(WAIT).await, "the clan socket closed");
    assert!(
        auction.closed_within(WAIT).await,
        "the auction socket closed"
    );
    assert!(own_chat.closed_within(WAIT).await, "the chat socket closed");
    assert!(
        !other_chat.closed_within(QUIET).await,
        "another player's chat"
    );
    assert!(
        !stranger.closed_within(QUIET).await,
        "an unverified clan socket"
    );
}

/// The player's leave reached the chat task before the end of its session (World announces both; they travel
/// apart): the socket lost its binding, and the end still closes it. A socket of another player that left
/// stays open.
#[tokio::test]
async fn a_chat_socket_whose_player_left_first_still_closes() {
    const LEFT: i64 = 202;
    const ALSO_LEFT: i64 = 203;
    let chat = TestChat::of(&[
        ("left", identity(LEFT, "Cem")),
        ("also", identity(ALSO_LEFT, "Dila")),
    ]);
    let server = start_chat(chat, ChatLimits::DEVELOPMENT).await;
    let mut left = bound_chat(&server, "left", LEFT).await;
    let mut also = bound_chat(&server, "also", ALSO_LEFT).await;
    for character in [LEFT, ALSO_LEFT] {
        let offline = PresenceUpdate {
            character,
            presence: Presence::Offline,
        };
        server.presence.update(offline).await;
        wait_for_log(&["chat binding ended", &format!("character_id={character}")]).await;
    }
    assert_eq!(
        server.sessions.close(LEFT).await,
        0,
        "no clan or auction socket"
    );
    assert!(
        left.closed_within(WAIT).await,
        "the unbound chat socket closed"
    );
    assert!(!also.closed_within(QUIET).await, "another player's socket");
}

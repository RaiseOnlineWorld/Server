//! The friend list and the party board on the clan socket (Phase 6 Tasks 8 and 14) end to end on loopback:
//! what the client's windows send, and exactly the keys they read. The test is the desk.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

mod support;

use std::sync::{Arc, Mutex};

use futures::future::BoxFuture;
use ro_social::{
    BoardAnswer, BoardAsk, BoardDraft, BoardEntry, CompanionDesk, FriendEntry, FriendsAnswer,
    FriendsAsk,
};
use serde_json::{Value, json};
use support::{KNOWN_CHARACTER, KNOWN_SESSION, Running, SioClient, start};

const CLAN: &str = "clan.riseonlineworld.com";
/// The most requests a socket may send at once.
const BURST: usize = 8;

/// Answers from its two lists of answers and keeps what was asked.
#[derive(Default)]
struct Desk {
    friends: Mutex<Vec<(i64, FriendsAsk)>>,
    board: Mutex<Vec<(i64, BoardAsk)>>,
    state: i32,
}

fn bea() -> FriendEntry {
    FriendEntry {
        character: 17,
        name: "Bea".to_owned(),
        class: 101,
        level: 60,
        is_online: true,
        since: "2026-12-22T10:00:00Z".to_owned(),
    }
}

impl CompanionDesk for Desk {
    fn friends(&self, by: i64, ask: FriendsAsk) -> BoxFuture<'static, FriendsAnswer> {
        let answer = FriendsAnswer {
            text: (ask != FriendsAsk::List).then(|| "a line".to_owned()),
            list: Some(vec![bea()]),
        };
        self.friends.lock().unwrap().push((by, ask));
        Box::pin(std::future::ready(answer))
    }

    fn board(&self, by: i64, ask: BoardAsk) -> BoxFuture<'static, BoardAnswer> {
        let answer = match &ask {
            BoardAsk::State => BoardAnswer::State(self.state),
            BoardAsk::Leave => BoardAnswer::Left,
            BoardAsk::Enter(draft) if draft.title.is_empty() => {
                BoardAnswer::Refused("a line".to_owned())
            }
            BoardAsk::Enter(_) => BoardAnswer::Entered,
            BoardAsk::List(_) => BoardAnswer::Page(
                vec![BoardEntry {
                    character: 17,
                    name: "Bea".to_owned(),
                    class: 101,
                    level: 60,
                    awake_level: 2,
                    nation: 1,
                    zone_id: 7001,
                    zone: "Dorion".to_owned(),
                    title: "[Leader] farm".to_owned(),
                    is_leader: true,
                    seek_open: 1,
                    purpose: 5,
                    wanted_class: 4,
                    min_level: 50,
                    max_level: 70,
                    members: (2, 8),
                }],
                3,
            ),
        };
        self.board.lock().unwrap().push((by, ask));
        Box::pin(std::future::ready(answer))
    }
}

/// A verified clan socket past its `handshake_login`.
async fn connect(server: &Running) -> SioClient {
    let query = format!("&character_id={KNOWN_CHARACTER}&session_key={KNOWN_SESSION}");
    let mut client = SioClient::connect(server.clan, CLAN, Some(&server.cert), &query).await;
    let (event, data) = client.next_event().await;
    assert_eq!(
        (event.as_str(), &data["sub_type"]),
        ("message", &json!("handshake_login"))
    );
    client
}

fn list_message() -> (String, Value) {
    let entry = json!({
        "id": 17, "target_character_id": 17, "name": "Bea", "class": 101, "level": 60,
        "is_online": 1, "created_at": "2026-12-22T10:00:00Z",
    });
    let message =
        json!({"type": "success", "event": "friends", "action": "list", "results": [entry]});
    ("message".to_owned(), message)
}

// covers: socketio:clan.c2s.friends_request socketio:clan.s2c.friends_list_reply socketio:clan.s2c.friends_invite_reply
#[tokio::test]
async fn friends_are_asked_for_and_answered_with_the_list_last() {
    let server = start().await;
    let desk = Arc::new(Desk::default());
    server.companions.open(desk.clone());
    let mut client = connect(&server).await;
    client.emit("friends", json!({"action": "list"})).await;
    assert_eq!(client.next_event().await, list_message());
    for (payload, action) in [
        (json!({"action": "invite", "name": "Bea"}), "invite"),
        (json!({"action": "accept", "hash": "ab12"}), "accept"),
        (json!({"action": "delete", "id": "17"}), "delete"),
    ] {
        client.emit("friends", payload).await;
        let line = json!({
            "type": "success", "event": "friends", "action": action, "message": "a line",
        });
        assert_eq!(client.next_event().await, ("message".to_owned(), line));
        assert_eq!(client.next_event().await, list_message());
    }
    let asked = desk.friends.lock().unwrap().clone();
    let expected = [
        FriendsAsk::List,
        FriendsAsk::Invite("Bea".to_owned()),
        FriendsAsk::Accept("ab12".to_owned()),
        FriendsAsk::Remove(17),
    ];
    assert_eq!(asked, expected.map(|ask| (KNOWN_CHARACTER, ask)));
}

// covers: socketio:clan.s2c.friend_invitation socketio:clan.s2c.friends_changed
#[tokio::test]
async fn a_push_reaches_the_player_and_nobody_else() {
    let server = start().await;
    assert!(
        !server.companions.invite(KNOWN_CHARACTER, "Bea", "ab12"),
        "no socket yet"
    );
    let mut client = connect(&server).await;
    // A socket that nobody verified.
    let mut stranger = SioClient::connect(server.clan, CLAN, Some(&server.cert), "").await;
    assert!(server.companions.invite(KNOWN_CHARACTER, "Bea", "ab12"));
    assert!(!server.companions.invite(17, "Bea", "ab12"));
    server.companions.list_changed(KNOWN_CHARACTER);
    let invitation = json!({"type": "success", "event": "friend", "name": "Bea", "hash": "ab12"});
    let changed = json!({"type": "success", "event": "friends", "sub_type": "friendlist_changed"});
    for expected in [invitation, changed] {
        assert_eq!(client.next_event().await, ("message".to_owned(), expected));
    }
    stranger.expect_quiet().await;
}

// covers: socketio:clan.c2s.party_seek socketio:clan.s2c.party_seek_list socketio:clan.s2c.party_seek_reply
#[tokio::test]
async fn the_board_is_read_entered_and_left() {
    let server = start().await;
    let desk = Arc::new(Desk::default());
    server.companions.open(desk.clone());
    let mut client = connect(&server).await;
    client.emit("party-seek", json!({"action": "list"})).await;
    let entry = json!({
        "character_id": 17, "character_name": "Bea", "title": "[Leader] farm", "role": 1,
        "jobs": "4", "type": 5, "min_level": 50, "max_level": 70, "level": 60, "awakelevel": 2,
        "class": 101, "nation": 1, "zone_id": 7001, "zone": "Dorion", "current": "2/8",
        // SekkingParty reads it on every entry of the build of 2026-12-23
        // (docs/phase-11/sweep-r1-r8-client-expected-shapes.md R2).
        "seek_open": 1,
    });
    let page = json!({"action": "list", "page_count": 3, "results": [entry]});
    assert_eq!(
        client.next_event().await,
        ("party-message".to_owned(), page)
    );
    // The client puts itself on the board for `new` only, so a refusal has another action.
    for (payload, action, kind, message) in [
        (
            json!({"action": "new", "title": "x", "jobs": ["0"], "type": "0"}),
            "new",
            "success",
            "",
        ),
        (
            json!({"action": "new", "title": ""}),
            "refused",
            "error",
            "a line",
        ),
        (json!({"action": "delete"}), "delete", "success", ""),
    ] {
        client.emit("party-seek", payload).await;
        let reply = json!({"action": action, "type": kind, "message": message});
        assert_eq!(
            client.next_event().await,
            ("party-message".to_owned(), reply)
        );
    }
    let asked = desk.board.lock().unwrap().clone();
    assert_eq!(asked.len(), 5, "the state at the connect, then four");
    assert_eq!(asked[0], (KNOWN_CHARACTER, BoardAsk::State));
    let draft = BoardDraft {
        title: "x".to_owned(),
        ..BoardDraft::default()
    };
    assert_eq!(asked[2], (KNOWN_CHARACTER, BoardAsk::Enter(draft)));
}

// covers: socketio:clan.s2c.party_seek_state
#[tokio::test]
async fn an_entry_that_stands_is_told_at_the_connect() {
    let server = start().await;
    server.companions.open(Arc::new(Desk {
        state: 2,
        ..Desk::default()
    }));
    let mut client = connect(&server).await;
    let state = json!({"action": "my_list", "seek_open": 2});
    assert_eq!(
        client.next_event().await,
        ("party-message".to_owned(), state)
    );
}

/// A socket without a verified character, a payload that makes no sense and a flood have no answer.
#[tokio::test]
async fn what_cannot_be_answered_is_not() {
    let server = start().await;
    let desk = Arc::new(Desk::default());
    server.companions.open(desk.clone());
    let mut stranger = SioClient::connect(server.clan, CLAN, Some(&server.cert), "").await;
    stranger.emit("friends", json!({"action": "list"})).await;
    stranger.emit("party-seek", json!({"action": "list"})).await;
    stranger.expect_quiet().await;
    assert!(desk.friends.lock().unwrap().is_empty());

    let mut client = connect(&server).await;
    for payload in [json!({"action": "block"}), json!([1]), json!({"action": 1})] {
        client.emit("friends", payload).await;
    }
    client.expect_quiet().await;

    let mut client = connect(&server).await;
    for _ in 0..40 {
        client.emit("friends", json!({"action": "list"})).await;
    }
    let mut answers = 0;
    while client
        .next_event_within(std::time::Duration::from_millis(300))
        .await
        .is_some()
    {
        answers += 1;
    }
    assert!((BURST..40).contains(&answers), "{answers}");
}

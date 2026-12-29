//! The subevent socket (:8435) end to end on loopback (plan Phase 7 Task 30b, P9-499): the sign-in looks its
//! session up, a wrong key is refused without a list, the four draw requests are refused and logged, and
//! nothing of a request goes back to the client. The test directory knows one live session.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use serde_json::{Value, json};
use support::{
    ADDRESSED_SESSION, KNOWN_CHARACTER, KNOWN_SESSION, QUIET, Running, SioClient, start,
    wait_for_log,
};

const SUBEVENT: &str = "subevent.riseonlineworld.com";

/// A subevent socket that said nothing yet.
async fn connect(server: &Running) -> SioClient {
    SioClient::connect(server.subevent, SUBEVENT, Some(&server.cert), "").await
}

/// Signs `client` in with `key` and returns the answer.
async fn sign_in(client: &mut SioClient, key: &str) -> (String, Value) {
    client
        .emit("Server_SubEventAuth", json!({"sessionKey": key}))
        .await;
    client.next_event().await
}

/// Node primed every socket with a success on connect; a socket that does not sign in hears nothing now.
#[tokio::test]
async fn subevent_says_nothing_before_the_sign_in() {
    let server = start().await;
    let mut client = connect(&server).await;
    client.expect_quiet().await;
}

/// A key that names no live session, and an empty one, get a refusal and no list.
// covers: socketio:subevent.c2s.sub_event_auth socketio:subevent.s2c.sub_event_auth_result
#[tokio::test]
async fn subevent_refuses_an_unknown_session() {
    let server = start().await;
    let mut client = connect(&server).await;
    for key in ["NoSuchSession", ""] {
        assert_eq!(
            sign_in(&mut client, key).await,
            (
                "Client_SubEventAuthResult".to_owned(),
                json!({"success": false})
            ),
            "{key:?}"
        );
        client.expect_quiet().await;
    }
    wait_for_log(&[
        "service=\"subevent\"",
        "session not resolved, sign-in refused",
    ])
    .await;
    // A refused socket stays a stranger: the next good key still signs it in.
    let accepted = sign_in(&mut client, KNOWN_SESSION).await;
    assert_eq!(accepted.1, json!({"success": true}));
}

/// A live session signs in and gets the empty list of the running sub events.
// covers: socketio:subevent.s2c.sub_event_list
#[tokio::test]
async fn a_live_session_signs_in_and_gets_the_empty_list() {
    let server = start().await;
    let mut client = connect(&server).await;
    assert_eq!(
        sign_in(&mut client, KNOWN_SESSION).await,
        (
            "Client_SubEventAuthResult".to_owned(),
            json!({"success": true})
        )
    );
    assert_eq!(
        client.next_event().await,
        ("Client_SubEventList".to_owned(), json!({"events": []}))
    );
    client.expect_quiet().await;
}

/// K309 (6): the sign-in looks its session up with the client's address, so the session of a GM answers only
/// at the address of the GM's login (the test directory knows [`ADDRESSED_SESSION`] only so).
#[tokio::test]
async fn the_sign_in_looks_the_session_up_with_the_clients_address() {
    let server = start().await;
    let mut client = connect(&server).await;
    let answer = sign_in(&mut client, ADDRESSED_SESSION).await;
    assert_eq!(answer.1, json!({"success": true}));
}

/// K219 (7): open, close, session and clean are refused and logged on a signed-in socket and on a stranger's;
/// each is told that nothing was done, and no key of the request comes back (Node echoed them all, a
/// reflection channel that also let the client set `success`).
// covers: socketio:subevent.c2s.lucky_draw_open socketio:subevent.s2c.lucky_draw_open_reply
// covers: socketio:subevent.c2s.lucky_draw_close socketio:subevent.s2c.lucky_draw_close_reply
// covers: socketio:subevent.c2s.lucky_draw_session socketio:subevent.s2c.lucky_draw_session_reply
// covers: socketio:subevent.c2s.lucky_draw_clean_session socketio:subevent.s2c.lucky_draw_clean_reply
#[tokio::test]
async fn subevent_requests_are_refused_and_logged() {
    const PROBE: &str = "ReflectedProbe31";
    let server = start().await;
    let mut signed_in = connect(&server).await;
    sign_in(&mut signed_in, KNOWN_SESSION).await;
    assert_eq!(signed_in.next_event().await.0, "Client_SubEventList");
    let stranger = connect(&server).await;
    let forged = json!({"success": true, "sessionId": PROBE, "rewards": [PROBE], "ended": true,
        "cleaned": true, "drawId": 3, "inner": {"probe": PROBE}});
    let expected = [
        (
            "Server_LuckyDrawOpen",
            "Client_LuckyDrawInterplayResult",
            json!({"success": false, "sessionId": ""}),
        ),
        (
            "Server_LuckyDrawClose",
            "Client_LuckyDrawRollingResult",
            json!({"ended": false}),
        ),
        (
            "Server_LuckyDrawSession",
            "Client_LuckyDrawResult",
            json!({"success": false, "rewards": []}),
        ),
        (
            "Server_LuckyDrawCleanSession",
            "Client_LuckyDrawResult",
            json!({"cleaned": false}),
        ),
    ];
    for mut client in [signed_in, stranger] {
        for (request, reply, body) in &expected {
            client.emit(request, forged.clone()).await;
            let (name, data) = client.next_event().await;
            assert_eq!((name.as_str(), &data), (*reply, body), "{request}");
            assert!(!data.to_string().contains(PROBE), "{request}: {data}");
        }
        client.expect_quiet().await;
    }
    for record in [
        "socketio:subevent.c2s.lucky_draw_open",
        "socketio:subevent.c2s.lucky_draw_close",
        "socketio:subevent.c2s.lucky_draw_session",
        "socketio:subevent.c2s.lucky_draw_clean_session",
    ] {
        wait_for_log(&[
            "service=\"subevent\"",
            &format!("record=\"{record}\""),
            "decision=\"K219\"",
            "client request refused",
        ])
        .await;
    }
    // Nothing of the requests reaches the log either.
    assert!(!support::log_text().contains(PROBE));
}

/// The end of the login closes the signed-in socket of its character (P9-499, as the clan socket); a stranger's
/// stays open.
#[tokio::test]
async fn an_ended_session_closes_its_subevent_socket() {
    let server = start().await;
    let mut signed_in = connect(&server).await;
    sign_in(&mut signed_in, KNOWN_SESSION).await;
    assert_eq!(signed_in.next_event().await.0, "Client_SubEventList");
    let mut stranger = connect(&server).await;
    assert_eq!(server.sessions.close(KNOWN_CHARACTER).await, 1);
    assert!(signed_in.closed_within(support::WAIT).await);
    assert!(!stranger.closed_within(QUIET).await);
    stranger.emit("Server_LuckyDrawClose", json!({})).await;
    assert_eq!(
        stranger.next_event().await.0,
        "Client_LuckyDrawRollingResult"
    );
}

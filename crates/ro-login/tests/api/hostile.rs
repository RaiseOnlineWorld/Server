//! Strangers at the login API and the web shop (Phase 8 Task 34, R-PROTO-7): bodies, paths, headers and
//! bytes no client sends. Every request gets a refusal that blames the client, never a server error;
//! the listeners go on serving; and what a stranger can repeat at will does not fill the log.

use std::time::Duration;

use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::{RngAlgorithm, TestRng, TestRunner};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpStream;

use super::connections::{LOGIN, SHOP, ask, serve as serve_api};
use super::tokens::Captured;
use super::*;

/// Every path of the login API that takes a body.
const PATHS: [&str; 7] = [
    "/pre-login",
    "/login",
    "/servers",
    "/characters",
    "/create-character",
    "/select-character",
    "/logout",
];
/// The largest body the API reads (`BODY_LIMIT_BYTES`).
const BODY_LIMIT: usize = 16 * 1024;
const WAIT: Duration = Duration::from_secs(30);

fn runner() -> TestRunner {
    TestRunner::new_with_rng(
        ProptestConfig {
            failure_persistence: None,
            ..ProptestConfig::default()
        },
        TestRng::deterministic_rng(RngAlgorithm::ChaCha),
    )
}

/// Bodies that break the parser's or a field's assumptions.
fn nasty_bodies() -> Vec<Vec<u8>> {
    let text = |text: &str| text.as_bytes().to_vec();
    let long = "a".repeat(15_000);
    vec![
        Vec::new(),
        text(" \r\n\t "),
        text("null"),
        text("0"),
        text("[]"),
        text("{}"),
        text("{"),
        text("\"\\ud800\""),
        text("{}{}"),
        text("\u{feff}{}"),
        vec![0xff, 0xfe, b'{', 0],
        vec![0; 1000],
        "[".repeat(BODY_LIMIT).into_bytes(),
        "{\"a\":".repeat(3_000).into_bytes(),
        text(r#"{"username":null,"password":[],"ticket":{}}"#),
        text(r#"{"username":"a","username":"b","secret":"x"}"#),
        text(r#"{"username":1e999,"secret":-1}"#),
        text(r#"{"serverId":99999999999999999999999999}"#),
        text(r#"{"serverId":"\u0000"}"#),
        text(
            r#"{"username":"\u0000\u001b[31m","password":"","ticket":"..","mac":"","motherboard":""}"#,
        ),
        format!(r#"{{"secret":"{long}","username":"{long}"}}"#).into_bytes(),
        format!(
            r#"{{"username":"x","password":"{long}","ticket":"a.b.c","mac":"","motherboard":""}}"#
        )
        .into_bytes(),
    ]
}

/// Sends `body` to `path`, without a session and with a forged token; the answer blames the client.
async fn assert_blames_the_client(f: &Fixture, path: &str, body: &[u8]) {
    for token in [None, Some("a.b.c")] {
        let answer = f
            .send(
                Method::POST,
                path,
                token,
                body.to_vec(),
                PEER.parse().unwrap(),
            )
            .await;
        assert!(
            !answer.status.is_server_error(),
            "{path}: {} for {:?}",
            answer.status,
            String::from_utf8_lossy(&body[..body.len().min(80)])
        );
        // The envelope or a success, always JSON.
        assert!(answer.json().is_object(), "{path}");
    }
}

#[tokio::test]
async fn the_login_routes_survive_hostile_bodies() {
    const GENERATED: usize = 300;
    let f = fixture(auto_register(false));
    let nasty = nasty_bodies();
    for path in PATHS {
        for body in &nasty {
            assert_blames_the_client(&f, path, body).await;
        }
    }
    // Objects with the real keys and any value, and random bytes.
    let key = prop::sample::select(vec![
        "username",
        "password",
        "ticket",
        "mac",
        "motherboard",
        "secret",
        "serverId",
        "server_id",
        "character_id",
        "characterId",
        "name",
        "race",
        "class",
        "nation",
    ]);
    let value = prop_oneof![
        any::<i64>().prop_map(|n| json!(n)),
        any::<f64>().prop_map(|n| json!(n)),
        any::<bool>().prop_map(|b| json!(b)),
        ".{0,40}".prop_map(|s| json!(s)),
        Just(Value::Null),
        Just(json!([[], {}])),
    ];
    let body = prop_oneof![
        3 => prop::collection::vec((key, value), 0..10).prop_map(|pairs| {
            let object: serde_json::Map<String, Value> = pairs
                .into_iter()
                .map(|(key, value)| (key.to_owned(), value))
                .collect();
            serde_json::to_vec(&object).unwrap()
        }),
        1 => prop::collection::vec(any::<u8>(), 0..300),
    ];
    let mut runner = runner();
    for n in 0..GENERATED {
        let body = body.new_tree(&mut runner).unwrap().current();
        assert_blames_the_client(&f, PATHS[n % PATHS.len()], &body).await;
    }
    // It still serves a real client.
    assert!(!f.pre_login("Ali").await.is_empty());
}

#[tokio::test]
async fn a_body_above_the_limit_is_refused_on_every_route() {
    let f = fixture(auto_register(false));
    for path in PATHS {
        let answer = f
            .send(
                Method::POST,
                path,
                None,
                vec![b' '; BODY_LIMIT + 1],
                PEER.parse().unwrap(),
            )
            .await;
        assert_eq!(answer.status, StatusCode::PAYLOAD_TOO_LARGE, "{path}");
    }
}

/// The request heads and bytes a stranger sends instead of a request.
fn nasty_requests() -> Vec<Vec<u8>> {
    let many: String = (0..500).map(|n| format!("h{n}: x\r\n")).collect();
    let mut requests = vec![
        Vec::new(),
        b"\r\n\r\n".to_vec(),
        b"G".to_vec(),
        b"\x16\x03\x01\x02\x00\x01\x00\x01\xfc\x03\x03".to_vec(),
        vec![b'A'; 100 * 1024],
        vec![0; 1000],
        b"GET / HTTP/1.1\r\n\r\n".to_vec(),
        b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n".to_vec(),
        b"CONNECT x:1 HTTP/1.1\r\nHost: x\r\n\r\n".to_vec(),
        b"GET /check HTTP/1.1\r\nHost: \xff\xfe\r\n\r\n".to_vec(),
        b"GET /check HTTP/1.1\r\nHost: a\r\nHost: b\r\n\r\n".to_vec(),
        b"POST /login HTTP/1.1\r\nHost: x\r\nContent-Length: 99999999999999999999999\r\n\r\n"
            .to_vec(),
        b"POST /login HTTP/1.1\r\nHost: x\r\nContent-Length: 5\r\nContent-Length: 6\r\n\r\nhello"
            .to_vec(),
        b"POST /login HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: chunked\r\n\r\nfffffffffffffffff\r\n"
            .to_vec(),
        // A body that ends before its length.
        b"POST /login HTTP/1.1\r\nHost: x\r\nContent-Length: 100\r\n\r\n{".to_vec(),
        format!("GET /check HTTP/1.1\r\nHost: x\r\n{many}\r\n").into_bytes(),
        format!("GET /{} HTTP/1.1\r\nHost: x\r\n\r\n", "a".repeat(60 * 1024)).into_bytes(),
        format!(
            "GET /check HTTP/1.1\r\nHost: x\r\nAuthorization: {}\r\n\r\n",
            "a".repeat(100 * 1024)
        )
        .into_bytes(),
    ];
    // The shop: pages, calls and files, none of them with a session.
    let long = "9".repeat(5_000);
    for path in [
        "/?session_key=&user_id=".to_owned(),
        "/?session_key=a&user_id=99999999999999999999".to_owned(),
        "/?session_key=%00%ff&user_id=-1".to_owned(),
        "/?session_key=a&session_key=b&user_id=1".to_owned(),
        format!("/?token={long}"),
        "/%2e%2e%2f%2e%2e%2f.env".to_owned(),
        "/assets/../../.env".to_owned(),
        "/assets/..%2f..%2f.env".to_owned(),
        "/assets/%5c%5chost%5cshare".to_owned(),
        "/assets/C:%5cWindows%5cwin.ini".to_owned(),
        "/assets/a.png::$DATA".to_owned(),
        "/imgs/%00".to_owned(),
        "/images//".to_owned(),
        format!("/images/{long}.png"),
        "/ajax/buy".to_owned(),
    ] {
        requests.push(format!("GET {path} HTTP/1.1\r\nHost: {SHOP}\r\n\r\n").into_bytes());
    }
    for path in [
        "/ajax/buy",
        "/ajax/orders",
        "/ajax/cart",
        "/ajax/cart/add",
        "/ajax/cart/update",
        "/ajax/cart/delete",
        "/ajax/cart/buy",
        "/ajax/gift",
    ] {
        for (token, body) in [
            ("", "{}"),
            ("0123456789abcdef0123456789abcdef", "["),
            ("\u{e9}", "{\"id\":-1}"),
        ] {
            requests.push(
                format!(
                    "POST {path} HTTP/1.1\r\nHost: {SHOP}\r\ntoken: {token}\r\n\
                     Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                )
                .into_bytes(),
            );
        }
    }
    requests
}

/// What the server writes until it closes, after a client that sent `bytes` and nothing more.
async fn answer_to(addr: SocketAddr, bytes: &[u8]) -> Vec<u8> {
    let mut stream = TcpStream::connect(addr).await.unwrap();
    // The server may refuse and close before it has read everything.
    let _ = stream.write_all(bytes).await;
    let _ = stream.shutdown().await;
    let mut answer = Vec::new();
    let _ = tokio::time::timeout(WAIT, stream.read_to_end(&mut answer))
        .await
        .expect("the connection is held");
    answer
}

#[tokio::test]
async fn the_login_listeners_survive_hostile_requests() {
    let server = serve_api().await;
    let mut requests = nasty_requests();
    let mut runner = runner();
    let random = prop::collection::vec(any::<u8>(), 0..400);
    requests.extend((0..100).map(|_| random.new_tree(&mut runner).unwrap().current()));
    assert!(requests.len() >= 150, "vacuum: {}", requests.len());
    let mut answered = 0;
    for request in &requests {
        let answer = answer_to(server.addr, request).await;
        let start = String::from_utf8_lossy(&answer[..answer.len().min(12)]).into_owned();
        if !answer.is_empty() {
            answered += 1;
            // 503 is the shop's answer to nobody here: it has places enough.
            assert!(!start.starts_with("HTTP/1.1 5"), "{start}");
        }
        // The TLS listener gets the same bytes instead of a handshake.
        answer_to(server.tls, request).await;
    }
    assert!(answered >= 40, "vacuum: {answered} answered");
    let mut honest = TcpStream::connect(server.addr).await.unwrap();
    let answer = ask(&mut honest, LOGIN, "/check").await;
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
}

/// A thousand refusals of a stranger write one line for each reason; the next minute tells how many
/// there were.
#[tokio::test]
async fn a_repeated_refusal_does_not_fill_the_log() {
    const REPEATS: usize = 1_000;
    let captured = Captured::default();
    let writer = captured.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);
    let f = fixture(auto_register(false));
    let forged = Fixture::login_body("Ali", "x", "a.b.c");
    for _ in 0..REPEATS {
        f.post("/login", None, forged.clone()).await;
        f.post("/login", None, json!([1])).await;
        f.post("/logout", Some("a.b.c"), json!({})).await;
    }
    let lines = |text: &str| {
        let log = String::from_utf8(captured.0.lock().unwrap().clone()).unwrap();
        log.lines()
            .filter(|line| line.contains(text))
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let refusals = [
        "login refused",
        "malformed request body refused",
        "session token refused",
    ];
    for refusal in refusals {
        assert_eq!(lines(refusal).len(), 1, "{refusal}");
    }
    f.clock.advance(Duration::from_secs(60));
    f.post("/login", None, forged).await;
    let refused = lines("login refused");
    assert_eq!(refused.len(), 2, "{refused:?}");
    assert!(refused[1].contains("repeats=999"), "{refused:?}");
}

//! Admin API end-to-end tests on loopback. Non-loopback decisions are covered by the pure guard
//! unit tests in `src/guard.rs`. No test installs the global metrics recorder: each builds its own
//! recorder and uses it through `metrics::with_local_recorder`, so the tests pass under both
//! `cargo test` (one process) and nextest (one process per test).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "admin/hostile.rs"]
mod hostile;

use futures::StreamExt;
use metrics_exporter_prometheus::{PrometheusBuilder, PrometheusHandle};
use ro_admin::{
    AdminConfig, AdminError, AdminEvent, AdminHandle, CommandRegistry, View, mark_up, spawn_admin,
};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::broadcast;
use tokio_tungstenite::tungstenite::Error as WsError;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::protocol::Message;

/// A configuration; without a token it runs with the development setting, as before K397 (4).
fn cfg(bind: &str, token: Option<&str>, cidrs: &[&str]) -> AdminConfig {
    AdminConfig {
        bind: bind.parse().unwrap(),
        token: token.map(str::to_owned),
        allowed_cidrs: cidrs.iter().map(|c| c.parse().unwrap()).collect(),
        loopback_without_token: token.is_none_or(|t| t.trim().is_empty()),
    }
}

fn metrics_handle() -> PrometheusHandle {
    let recorder = PrometheusBuilder::new().build_recorder();
    let handle = recorder.handle();
    metrics::with_local_recorder(&recorder, mark_up);
    handle
}

fn start_with(registry: CommandRegistry) -> (AdminHandle, broadcast::Sender<AdminEvent>) {
    let (tx, _rx) = broadcast::channel(16);
    let h = spawn_admin(
        cfg("127.0.0.1:0", None, &[]),
        registry,
        tx.clone(),
        metrics_handle(),
        None,
    )
    .unwrap();
    (h, tx)
}

fn start_loopback() -> (AdminHandle, broadcast::Sender<AdminEvent>) {
    start_with(CommandRegistry::new())
}

fn url(h: &AdminHandle, path: &str) -> String {
    format!("http://{}{path}", h.local_addr())
}

async fn get(h: &AdminHandle, path: &str) -> reqwest::Response {
    reqwest::get(url(h, path)).await.unwrap()
}

async fn post(h: &AdminHandle, path: &str, body: Value) -> reqwest::Response {
    reqwest::Client::new()
        .post(url(h, path))
        .json(&body)
        .send()
        .await
        .unwrap()
}

#[test]
fn public_bind_without_token_is_refused() {
    let (tx, _rx) = broadcast::channel(4);
    for (token, cidrs) in [(None, vec![]), (Some("t"), vec![])] {
        let r = spawn_admin(
            cfg("0.0.0.0:0", token, &cidrs),
            CommandRegistry::new(),
            tx.clone(),
            metrics_handle(),
            None,
        );
        assert!(matches!(r, Err(AdminError::UnsafeBind)));
    }
    // A match-all CIDR is refused even with a token.
    let r = spawn_admin(
        cfg("0.0.0.0:0", Some("t"), &["0.0.0.0/0"]),
        CommandRegistry::new(),
        tx,
        metrics_handle(),
        None,
    );
    assert!(matches!(r, Err(AdminError::UnsafeBind)));
}

#[tokio::test]
async fn health_metrics_and_ping() {
    let (h, _tx) = start_loopback();
    let r = get(&h, "/health").await;
    assert_eq!(r.status(), 200);
    assert_eq!(r.json::<Value>().await.unwrap(), json!({"status":"ok"}));
    assert!(
        get(&h, "/metrics")
            .await
            .text()
            .await
            .unwrap()
            .contains("ro_up 1")
    );
    assert_eq!(
        post(&h, "/cmd/ping", json!({"args":[]}))
            .await
            .json::<Value>()
            .await
            .unwrap(),
        json!("pong")
    );
    assert_eq!(
        post(&h, "/cmd/nope", json!({"args":[]})).await.status(),
        404
    );
    assert_eq!(
        get(&h, "/sessions").await.json::<Value>().await.unwrap(),
        json!([])
    );
    assert_eq!(
        get(&h, "/world/instances")
            .await
            .json::<Value>()
            .await
            .unwrap(),
        json!([])
    );
    assert_eq!(
        get(&h, "/game-servers")
            .await
            .json::<Value>()
            .await
            .unwrap(),
        json!([]),
        "K116 view without a source"
    );
    assert_eq!(get(&h, "/nothing").await.status(), 404);
}

#[tokio::test]
async fn port_in_use_is_returned_as_error() {
    let (h, tx) = start_loopback();
    let r = spawn_admin(
        cfg(&h.local_addr().to_string(), None, &[]),
        CommandRegistry::new(),
        tx,
        metrics_handle(),
        None,
    );
    assert!(matches!(r, Err(AdminError::Bind { .. })));
}

#[tokio::test]
async fn browser_requests_with_origin_are_refused() {
    let (h, _tx) = start_loopback();
    let c = reqwest::Client::new();
    for path in ["/health", "/metrics", "/sessions"] {
        let r = c
            .get(url(&h, path))
            .header("Origin", "http://evil.example")
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 403, "{path}");
    }
    let r = c
        .post(url(&h, "/cmd/ping"))
        .header("Origin", "http://evil.example")
        .json(&json!({"args":[]}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 403);

    let mut req = format!("ws://{}/events", h.local_addr())
        .into_client_request()
        .unwrap();
    req.headers_mut()
        .insert("origin", "http://evil.example".parse().unwrap());
    match tokio_tungstenite::connect_async(req).await {
        Err(WsError::Http(resp)) => assert_eq!(resp.status(), 403),
        other => panic!(
            "expected a 403 handshake refusal, got {:?}",
            other.map(|_| ())
        ),
    }
}

#[tokio::test]
async fn cmd_requires_json_and_limits_body() {
    let (h, _tx) = start_loopback();
    let c = reqwest::Client::new();
    let r = c
        .post(url(&h, "/cmd/ping"))
        .header("content-type", "text/plain")
        .body(r#"{"args":[]}"#)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 415);
    let r = c
        .post(url(&h, "/cmd/ping"))
        .json(&json!({"args": ["x".repeat(70_000)]}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 413);
}

fn custom_registry() -> CommandRegistry {
    let mut reg = CommandRegistry::new().with_timeout(Duration::from_millis(300));
    reg.register(
        "echo",
        Arc::new(|args| Box::pin(async move { Ok(json!(args)) })),
    )
    .unwrap();
    reg.register(
        "fail",
        Arc::new(|_| Box::pin(async { Err("bad things".to_owned()) })),
    )
    .unwrap();
    reg.register(
        "boom",
        Arc::new(|_| Box::pin(async { panic!("handler panic") })),
    )
    .unwrap();
    reg.register(
        "hang",
        Arc::new(|_| Box::pin(std::future::pending::<Result<Value, String>>())),
    )
    .unwrap();
    reg
}

#[test]
fn duplicate_registration_is_an_error() {
    let mut reg = CommandRegistry::new();
    let h: ro_admin::CommandHandler = Arc::new(|_| Box::pin(async { Ok(json!(1)) }));
    assert!(matches!(
        reg.register("ping", Arc::clone(&h)),
        Err(AdminError::DuplicateCommand("ping"))
    ));
    reg.register("a", Arc::clone(&h)).unwrap();
    assert!(matches!(
        reg.register("a", h),
        Err(AdminError::DuplicateCommand("a"))
    ));
}

#[tokio::test]
async fn handler_outcomes_map_to_documented_statuses_and_server_survives() {
    let (h, _tx) = start_with(custom_registry());
    let r = post(&h, "/cmd/echo", json!({"args":["a","b"]})).await;
    assert_eq!(r.status(), 200);
    assert_eq!(r.json::<Value>().await.unwrap(), json!(["a", "b"]));

    let r = post(&h, "/cmd/fail", json!({"args":[]})).await;
    assert_eq!(r.status(), 422);
    assert_eq!(
        r.json::<Value>().await.unwrap(),
        json!({"error":"bad things"})
    );

    let r = post(&h, "/cmd/boom", json!({"args":[]})).await;
    assert_eq!(r.status(), 500);
    assert_eq!(
        r.json::<Value>().await.unwrap(),
        json!({"error":"command panicked"})
    );

    // A hanging command does not block other requests and ends with 504.
    let hang = tokio::spawn({
        let addr = url(&h, "/cmd/hang");
        async move {
            reqwest::Client::new()
                .post(addr)
                .json(&json!({"args":[]}))
                .send()
                .await
                .unwrap()
                .status()
        }
    });
    assert_eq!(get(&h, "/health").await.status(), 200);
    assert_eq!(hang.await.unwrap(), 504);
    assert_eq!(get(&h, "/health").await.status(), 200);
}

#[tokio::test]
async fn events_ws_receives_broadcast() {
    let (h, tx) = start_loopback();
    let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://{}/events", h.local_addr()))
        .await
        .unwrap();
    tx.send(AdminEvent {
        kind: "hello".to_owned(),
        data: json!({"n": 1}),
    })
    .unwrap();
    let msg = tokio::time::timeout(Duration::from_secs(5), ws.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let Message::Text(text) = msg else {
        panic!("expected a text frame")
    };
    assert_eq!(
        serde_json::from_str::<Value>(text.as_str()).unwrap(),
        json!({"kind":"hello","data":{"n":1}})
    );
}

#[tokio::test]
async fn shutdown_closes_websockets_and_returns_in_bounded_time() {
    let (h, _tx) = start_loopback();
    let addr = h.local_addr();
    let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://{addr}/events"))
        .await
        .unwrap();
    let hang = tokio::spawn({
        let u = url(&h, "/cmd/hang");
        async move {
            reqwest::Client::new()
                .post(u)
                .json(&json!({"args":[]}))
                .send()
                .await
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let started = std::time::Instant::now();
    h.shutdown(Duration::from_secs(5)).await.unwrap();
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );

    // The client receives an explicit close frame.
    let end = tokio::time::timeout(Duration::from_secs(10), ws.next())
        .await
        .unwrap();
    assert!(matches!(end, Some(Ok(Message::Close(_)))), "{end:?}");
    // The listener is gone.
    assert!(tokio::net::TcpStream::connect(addr).await.is_err());
    let _ = hang.await;
}

#[tokio::test]
async fn shutdown_does_not_wait_for_a_never_finishing_command() {
    let mut reg = CommandRegistry::new().with_timeout(Duration::from_secs(3600));
    reg.register(
        "hang",
        Arc::new(|_| Box::pin(std::future::pending::<Result<Value, String>>())),
    )
    .unwrap();
    let (h, _tx) = start_with(reg);
    let u = url(&h, "/cmd/hang");
    let pending = tokio::spawn(async move {
        let _ = reqwest::Client::new()
            .post(u)
            .json(&json!({"args":[]}))
            .send()
            .await;
    });
    tokio::time::sleep(Duration::from_millis(100)).await;
    let started = std::time::Instant::now();
    h.shutdown(Duration::from_secs(5)).await.unwrap();
    assert!(started.elapsed() < Duration::from_secs(5));
    let _ = pending.await;
}

#[tokio::test]
async fn dropping_the_handle_does_not_hang_and_stops_the_server() {
    let (h, _tx) = start_loopback();
    let addr = h.local_addr();
    drop(h);
    let mut closed = false;
    for _ in 0..100 {
        if tokio::net::TcpStream::connect(addr).await.is_err() {
            closed = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(
        closed,
        "server still accepting after the handle was dropped"
    );
}

#[tokio::test]
async fn foreign_host_header_is_refused_on_loopback() {
    let (h, _tx) = start_loopback();
    let c = reqwest::Client::new();
    for host in [
        "evil.example:9130",
        "127.0.0.1.evil.example",
        "localhost.evil.example",
    ] {
        let r = c
            .get(url(&h, "/health"))
            .header("Host", host)
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 403, "{host}");
    }
    let r = c
        .get(url(&h, "/health"))
        .header("Host", "localhost:1234")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);

    let mut req = format!("ws://{}/events", h.local_addr())
        .into_client_request()
        .unwrap();
    req.headers_mut()
        .insert("host", "evil.example".parse().unwrap());
    match tokio_tungstenite::connect_async(req).await {
        Err(WsError::Http(resp)) => assert_eq!(resp.status(), 403),
        other => panic!(
            "expected a 403 handshake refusal, got {:?}",
            other.map(|_| ())
        ),
    }
}

// ---- resource limits, fallback/405 guard, client disconnect ----

use ro_admin::{AdminLimits, spawn_admin_with_limits};
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

fn start_limited(limits: AdminLimits) -> AdminHandle {
    let (tx, _rx) = broadcast::channel(16);
    spawn_admin_with_limits(
        cfg("127.0.0.1:0", None, &[]),
        CommandRegistry::new(),
        tx,
        metrics_handle(),
        None,
        limits,
    )
    .unwrap()
}

const HEALTH_REQUEST: &[u8] = b"GET /health HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n";

/// Reads once. `Some(true)` = a 200 response, `Some(false)` = other data, `None` = closed or silent
/// for `wait`.
async fn read_status(stream: &mut TcpStream, wait: Duration) -> Option<bool> {
    let mut buf = [0u8; 1024];
    match tokio::time::timeout(wait, stream.read(&mut buf)).await {
        Ok(Ok(n)) if n > 0 => Some(buf[..n].starts_with(b"HTTP/1.1 200")),
        _ => None,
    }
}

/// True if the server closed the connection within `wait` (read gives EOF or an error).
async fn closed_within(stream: &mut TcpStream, wait: Duration) -> bool {
    let mut buf = [0u8; 1024];
    matches!(
        tokio::time::timeout(wait, stream.read(&mut buf)).await,
        Ok(Ok(0) | Err(_))
    )
}

async fn open_served(addr: std::net::SocketAddr) -> TcpStream {
    let mut s = TcpStream::connect(addr).await.unwrap();
    s.write_all(HEALTH_REQUEST).await.unwrap();
    assert_eq!(
        read_status(&mut s, Duration::from_secs(10)).await,
        Some(true)
    );
    s
}

fn small() -> AdminLimits {
    AdminLimits {
        max_connections: 2,
        max_websockets: 1,
        header_read_timeout: Duration::from_millis(300),
        ws_ping_interval: Duration::from_millis(50),
        ws_pong_timeout: Duration::from_millis(100),
        ws_max_frame: 1024,
        body_timeout: Duration::from_millis(300),
        write_timeout: Duration::from_millis(300),
    }
}

#[tokio::test]
async fn excess_connection_is_closed_and_slot_is_reusable() {
    let h = start_limited(AdminLimits {
        header_read_timeout: Duration::from_secs(30),
        ..small()
    });
    let addr = h.local_addr();
    let a = open_served(addr).await;
    let _b = open_served(addr).await;

    let mut c = TcpStream::connect(addr).await.unwrap();
    let _ = c.write_all(HEALTH_REQUEST).await;
    assert!(
        closed_within(&mut c, Duration::from_secs(10)).await,
        "third connection was served"
    );

    drop(a);
    let mut served = false;
    for _ in 0..200 {
        let mut d = TcpStream::connect(addr).await.unwrap();
        let _ = d.write_all(HEALTH_REQUEST).await;
        if read_status(&mut d, Duration::from_millis(200)).await == Some(true) {
            served = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(served, "slot was not released");
}

#[tokio::test]
async fn slow_header_sender_is_cut_off() {
    let h = start_limited(small());
    let mut s = TcpStream::connect(h.local_addr()).await.unwrap();
    s.write_all(b"GET /health HTTP/1.1\r\nHost: 127.0.0.1\r\n")
        .await
        .unwrap();
    assert!(
        closed_within(&mut s, Duration::from_secs(10)).await,
        "slow header sender kept its socket"
    );
}

#[tokio::test]
async fn idle_keep_alive_connection_is_closed() {
    let h = start_limited(small());
    let mut s = open_served(h.local_addr()).await;
    assert!(
        closed_within(&mut s, Duration::from_secs(10)).await,
        "idle connection kept open"
    );
}

#[tokio::test]
async fn excess_websocket_gets_503_and_slot_is_reusable() {
    let h = start_limited(AdminLimits {
        header_read_timeout: Duration::from_secs(30),
        ws_ping_interval: Duration::from_secs(60),
        ..small()
    });
    let u = format!("ws://{}/events", h.local_addr());
    let (first, _) = tokio_tungstenite::connect_async(&u).await.unwrap();
    match tokio_tungstenite::connect_async(&u).await {
        Err(WsError::Http(resp)) => assert_eq!(resp.status(), 503),
        other => panic!("expected 503, got {:?}", other.map(|_| ())),
    }
    drop(first);
    let mut ok = false;
    for _ in 0..200 {
        if tokio_tungstenite::connect_async(&u).await.is_ok() {
            ok = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(ok, "websocket slot was not released");
}

#[tokio::test]
async fn silent_websocket_is_dropped() {
    let h = start_limited(AdminLimits {
        header_read_timeout: Duration::from_secs(30),
        ws_ping_interval: Duration::from_millis(500),
        ws_pong_timeout: Duration::from_millis(500),
        ..small()
    });
    let u = format!("ws://{}/events", h.local_addr());
    // Never polled, so it never answers pings.
    let (_silent, _) = tokio_tungstenite::connect_async(&u).await.unwrap();
    // Right after connecting the silent client still holds the only slot.
    match tokio_tungstenite::connect_async(&u).await {
        Err(WsError::Http(resp)) => assert_eq!(resp.status(), 503),
        other => panic!("expected 503, got {:?}", other.map(|_| ())),
    }
    let mut ok = false;
    for _ in 0..200 {
        if tokio_tungstenite::connect_async(&u).await.is_ok() {
            ok = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(ok, "silent websocket kept its slot");
}

#[tokio::test]
async fn oversized_websocket_frame_closes_the_connection() {
    let h = start_limited(AdminLimits {
        header_read_timeout: Duration::from_secs(30),
        ws_ping_interval: Duration::from_secs(60),
        ..small()
    });
    let u = format!("ws://{}/events", h.local_addr());
    let (mut ws, _) = tokio_tungstenite::connect_async(&u).await.unwrap();
    futures::SinkExt::send(&mut ws, Message::Binary(vec![0u8; 3000].into()))
        .await
        .unwrap();
    let end = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            match ws.next().await {
                None | Some(Err(_)) | Some(Ok(Message::Close(_))) => return,
                Some(Ok(_)) => {}
            }
        }
    })
    .await;
    assert!(end.is_ok(), "oversized frame was accepted");
}

#[tokio::test]
async fn fallback_and_wrong_method_pass_through_the_guard() {
    let (h, _tx) = start_loopback();
    let c = reqwest::Client::new();
    let r = c
        .get(url(&h, "/nope"))
        .header("Host", "evil.example")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 403);
    let r = c
        .delete(url(&h, "/health"))
        .header("Host", "evil.example")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 403);
    // With a local Host they reach the router: 404 and 405.
    assert_eq!(get(&h, "/nope").await.status(), 404);
    let r = c.delete(url(&h, "/health")).send().await.unwrap();
    assert_eq!(r.status(), 405);
}

struct DropCount(Arc<AtomicUsize>);
impl Drop for DropCount {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

#[tokio::test]
async fn command_of_a_disconnected_client_does_not_run_forever() {
    let dropped = Arc::new(AtomicUsize::new(0));
    // The handler runs in its own task that the command timeout ends even if nobody waits for the answer.
    // G-P0-05: the client leaves only after the handler reported that it started, so the test does not
    // depend on how fast the server accepts and routes the request under load.
    let started = Arc::new(tokio::sync::Notify::new());
    let mut reg = CommandRegistry::new().with_timeout(Duration::from_millis(300));
    let d = Arc::clone(&dropped);
    let s = Arc::clone(&started);
    reg.register(
        "slow",
        Arc::new(move |_| {
            let guard = DropCount(Arc::clone(&d));
            let started = Arc::clone(&s);
            Box::pin(async move {
                let _guard = guard;
                started.notify_one();
                std::future::pending::<Result<Value, String>>().await
            })
        }),
    )
    .unwrap();
    let (h, _tx) = start_with(reg);
    let target = url(&h, "/cmd/slow");
    let request = tokio::spawn(async move {
        reqwest::Client::new()
            .post(target)
            .json(&json!({"args":[]}))
            .send()
            .await
    });
    tokio::time::timeout(Duration::from_secs(30), started.notified())
        .await
        .expect("the command handler never started");
    // the client gives up: the request future is dropped and its connection closes
    request.abort();
    assert!(request.await.unwrap_err().is_cancelled());
    let mut done = false;
    for _ in 0..200 {
        if dropped.load(Ordering::SeqCst) == 1 {
            done = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(done, "command future still alive after its client left");
}

// ---- after the head: body, GET with body, write stall, upgrade ----

#[tokio::test]
async fn stalled_request_body_frees_its_slot() {
    let h = start_limited(AdminLimits {
        max_connections: 1,
        header_read_timeout: Duration::from_secs(30),
        ..small()
    });
    let addr = h.local_addr();
    let mut s = TcpStream::connect(addr).await.unwrap();
    // A complete head announcing 100 bytes, then 10 bytes and silence.
    s.write_all(
        b"POST /cmd/ping HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: 100\r\n\r\n{\"args\":[",
    )
    .await
    .unwrap();
    let mut buf = [0u8; 1024];
    let n = tokio::time::timeout(Duration::from_secs(10), s.read(&mut buf))
        .await
        .expect("no answer to a stalled body")
        .unwrap();
    // 408 (documented) and then the connection is closed.
    assert!(buf[..n].starts_with(b"HTTP/1.1 408"), "{:?}", &buf[..n]);
    assert!(closed_within(&mut s, Duration::from_secs(10)).await);
    assert!(served_eventually(addr).await, "slot was not released");
}

#[tokio::test]
async fn get_with_a_stalled_body_frees_its_slot() {
    let h = start_limited(AdminLimits {
        max_connections: 1,
        header_read_timeout: Duration::from_secs(30),
        ..small()
    });
    let addr = h.local_addr();
    let mut s = TcpStream::connect(addr).await.unwrap();
    s.write_all(b"GET /health HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 100\r\n\r\nabc")
        .await
        .unwrap();
    // Whatever the server answers, the connection must end by itself.
    let ended = tokio::time::timeout(Duration::from_secs(10), async {
        let mut buf = [0u8; 1024];
        loop {
            match s.read(&mut buf).await {
                Ok(0) | Err(_) => return,
                Ok(_) => {}
            }
        }
    })
    .await;
    assert!(ended.is_ok(), "stalled GET body kept its connection");
    assert!(served_eventually(addr).await, "slot was not released");
}

async fn served_eventually(addr: std::net::SocketAddr) -> bool {
    for _ in 0..200 {
        if let Ok(mut d) = TcpStream::connect(addr).await {
            let _ = d.write_all(HEALTH_REQUEST).await;
            if read_status(&mut d, Duration::from_millis(500)).await == Some(true) {
                return true;
            }
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    false
}

#[tokio::test]
async fn slow_handler_is_not_cut_by_the_body_timeout() {
    let mut reg = CommandRegistry::new();
    reg.register(
        "slowok",
        Arc::new(|_| {
            Box::pin(async {
                tokio::time::sleep(Duration::from_millis(900)).await;
                Ok(json!("done"))
            })
        }),
    )
    .unwrap();
    let (tx, _rx) = broadcast::channel(16);
    let h = spawn_admin_with_limits(
        cfg("127.0.0.1:0", None, &[]),
        reg,
        tx,
        metrics_handle(),
        None,
        small(), // body timeout 300 ms
    )
    .unwrap();
    let r = post(&h, "/cmd/slowok", json!({"args":[]})).await;
    assert_eq!(r.status(), 200);
    assert_eq!(r.json::<Value>().await.unwrap(), json!("done"));
}

#[tokio::test]
async fn websocket_does_not_keep_its_connection_slot() {
    // The connection permit is released when the upgrade completes.
    let h = start_limited(AdminLimits {
        max_connections: 1,
        header_read_timeout: Duration::from_secs(30),
        ws_ping_interval: Duration::from_secs(60),
        ..small()
    });
    let u = format!("ws://{}/events", h.local_addr());
    let (_ws, _) = tokio_tungstenite::connect_async(&u).await.unwrap();
    assert!(served_eventually(h.local_addr()).await);
}

#[tokio::test]
async fn malformed_and_wrongly_typed_json_give_400() {
    let (h, _tx) = start_loopback();
    let c = reqwest::Client::new();
    for body in [
        r#"{"args":["#,
        "not json",
        r#"{"args":"x"}"#,
        r#"{"args":[1,2]}"#,
        "[]",
    ] {
        let r = c
            .post(url(&h, "/cmd/ping"))
            .header("content-type", "application/json")
            .body(body)
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 400, "{body}");
    }
}

#[tokio::test]
async fn over_limit_chunked_body_gives_413() {
    let (h, _tx) = start_loopback();
    let mut s = TcpStream::connect(h.local_addr()).await.unwrap();
    s.write_all(
        b"POST /cmd/ping HTTP/1.1
Host: 127.0.0.1
Content-Type: application/json
Transfer-Encoding: chunked

",
    )
    .await
    .unwrap();
    // 80 KiB in 8 chunks of 10 KiB, above the 64 KiB limit and with no Content-Length.
    let chunk = format!("2800{crlf}{}{crlf}", "a".repeat(0x2800), crlf = "\r\n");
    for _ in 0..8 {
        if s.write_all(chunk.as_bytes()).await.is_err() {
            break;
        }
    }
    let _ = s
        .write_all(
            b"0

",
        )
        .await;
    let mut buf = [0u8; 1024];
    let n = tokio::time::timeout(Duration::from_secs(10), s.read(&mut buf))
        .await
        .unwrap()
        .unwrap();
    assert!(
        buf[..n].starts_with(b"HTTP/1.1 413"),
        "{:?}",
        String::from_utf8_lossy(&buf[..n])
    );
}

/// The server answers 413 and closes while the client is still sending. The client keeps writing
/// after the answer (so the server's receive buffer gets input it will never use) and reads only
/// afterwards. Without a lingering close the server's reset destroys the 413 before it is read.
#[tokio::test]
async fn over_limit_body_413_survives_client_writing_after_the_answer() {
    let (h, _tx) = start_loopback();
    let mut s = TcpStream::connect(h.local_addr()).await.unwrap();
    s.write_all(
        b"POST /cmd/ping HTTP/1.1
Host: 127.0.0.1
Content-Type: application/json
Transfer-Encoding: chunked

",
    )
    .await
    .unwrap();
    let chunk = format!("2800{crlf}{}{crlf}", "a".repeat(0x2800), crlf = "\r\n");
    for _ in 0..8 {
        s.write_all(chunk.as_bytes()).await.unwrap();
    }
    // Wait until the server has answered (peek leaves the answer unread), bounded by a deadline,
    // then keep sending without reading.
    let mut peeked = [0u8; 12];
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let n = s.peek(&mut peeked).await.unwrap();
            if n == peeked.len() {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("the server did not answer");
    assert_eq!(
        &peeked, b"HTTP/1.1 413",
        "the answer is on the wire, unread"
    );
    for _ in 0..8 {
        s.write_all(chunk.as_bytes()).await.unwrap();
    }
    let mut buf = [0u8; 1024];
    let n = tokio::time::timeout(Duration::from_secs(10), s.read(&mut buf))
        .await
        .unwrap()
        .unwrap();
    assert!(
        buf[..n].starts_with(b"HTTP/1.1 413"),
        "{:?}",
        String::from_utf8_lossy(&buf[..n])
    );
}

// ---- GET /logs/tail (K95) ----

use ro_admin::{DEFAULT_TAIL_LINES, LogTail, MAX_TAIL_LINES};

/// A ring stand-in: the last `n` of its lines, oldest first.
struct Lines(Vec<String>);

impl LogTail for Lines {
    fn tail(&self, n: usize) -> Vec<String> {
        self.0[self.0.len().saturating_sub(n)..].to_vec()
    }
}

fn start_with_tail(tail: Option<Arc<dyn LogTail>>) -> AdminHandle {
    let (tx, _rx) = broadcast::channel(16);
    spawn_admin(
        cfg("127.0.0.1:0", None, &[]),
        CommandRegistry::new(),
        tx,
        metrics_handle(),
        tail,
    )
    .unwrap()
}

#[tokio::test]
async fn logs_tail_serves_the_newest_lines_oldest_first() {
    let lines = (1..=5).map(|i| format!("line {i}")).collect();
    let h = start_with_tail(Some(Arc::new(Lines(lines))));
    let r = get(&h, "/logs/tail?n=3").await;
    assert_eq!(r.status(), 200);
    assert_eq!(
        r.json::<Value>().await.unwrap(),
        json!({"enabled": true, "count": 3, "lines": ["line 3", "line 4", "line 5"]})
    );
    // Without n: the default (200) covers all five lines.
    let all = get(&h, "/logs/tail").await.json::<Value>().await.unwrap();
    assert_eq!(all["count"], 5, "{all}");
}

#[tokio::test]
async fn logs_tail_caps_n_and_rejects_a_non_number() {
    assert_eq!(DEFAULT_TAIL_LINES, 200);
    let lines = (0..MAX_TAIL_LINES + 10).map(|i| i.to_string()).collect();
    let h = start_with_tail(Some(Arc::new(Lines(lines))));
    let capped = get(&h, "/logs/tail?n=999999")
        .await
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(capped["count"], MAX_TAIL_LINES);
    assert_eq!(capped["lines"][0], "10", "the newest 5000 lines");
    let default = get(&h, "/logs/tail").await.json::<Value>().await.unwrap();
    assert_eq!(default["count"], DEFAULT_TAIL_LINES);
    for bad in ["abc", "-1", "1.5"] {
        assert_eq!(
            get(&h, &format!("/logs/tail?n={bad}")).await.status(),
            400,
            "n={bad}"
        );
    }
}

#[tokio::test]
async fn logs_tail_without_a_ring_says_disabled() {
    let h = start_with_tail(None);
    let r = get(&h, "/logs/tail?n=10").await;
    assert_eq!(r.status(), 200);
    assert_eq!(
        r.json::<Value>().await.unwrap(),
        json!({"enabled": false, "count": 0, "lines": []})
    );
}

#[tokio::test]
async fn registered_views_serve_their_source() {
    let mut registry = CommandRegistry::new();
    registry
        .register_view(
            View::Sessions,
            Arc::new(|args| Box::pin(async move { Ok(json!([{ "args": args.len() }])) })),
        )
        .unwrap();
    registry
        .register_view(
            View::WorldInstances,
            Arc::new(|_| Box::pin(async { Err("world is shut down".to_owned()) })),
        )
        .unwrap();
    registry
        .register_view(
            View::GameServers,
            Arc::new(|_| Box::pin(async { Ok(json!([{ "game_server_id": 1 }])) })),
        )
        .unwrap();
    // One source per view.
    assert!(matches!(
        registry.register_view(
            View::Sessions,
            Arc::new(|_| Box::pin(async { Ok(json!(1)) }))
        ),
        Err(AdminError::DuplicateView("/sessions"))
    ));
    let (h, _tx) = start_with(registry);
    assert_eq!(
        get(&h, "/sessions").await.json::<Value>().await.unwrap(),
        json!([{ "args": 0 }])
    );
    let failed = get(&h, "/world/instances").await;
    assert_eq!(failed.status(), 422);
    assert_eq!(
        failed.json::<Value>().await.unwrap(),
        json!({ "error": "world is shut down" })
    );
    assert_eq!(
        get(&h, "/game-servers")
            .await
            .json::<Value>()
            .await
            .unwrap(),
        json!([{ "game_server_id": 1 }])
    );
    // A view is not a command.
    assert_eq!(
        post(&h, "/cmd/sessions", json!({"args":[]})).await.status(),
        404
    );
    h.shutdown(Duration::from_secs(5)).await.unwrap();
}

// ---- the read-only listener of the monitoring ----

const METRICS_TOKEN: &str = "metrics-token-of-the-admin-tests-1";

async fn metrics_status(h: &AdminHandle, method: reqwest::Method, path: &str, token: &str) -> u16 {
    let mut request = reqwest::Client::new()
        .request(method, url(h, path))
        .json(&json!({ "args": [] }));
    if !token.is_empty() {
        request = request.bearer_auth(token);
    }
    request.send().await.unwrap().status().as_u16()
}

#[tokio::test]
async fn the_metrics_token_runs_no_command() {
    let h = ro_admin::spawn_metrics(
        ro_admin::MetricsConfig {
            bind: "127.0.0.1:0".parse().unwrap(),
            token: METRICS_TOKEN.to_owned(),
        },
        metrics_handle(),
    )
    .unwrap();
    // Vacuum guard: the token reads what it is for.
    let text = reqwest::Client::new()
        .get(url(&h, "/metrics"))
        .bearer_auth(METRICS_TOKEN)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(text.contains("ro_up 1"), "{text}");
    assert_eq!(
        metrics_status(&h, reqwest::Method::GET, "/health", METRICS_TOKEN).await,
        200
    );
    // Every other route of the admin API does not exist here.
    for path in ["/cmd/shutdown", "/cmd/authority", "/cmd/cash_give"] {
        assert_eq!(
            metrics_status(&h, reqwest::Method::POST, path, METRICS_TOKEN).await,
            404,
            "{path}"
        );
    }
    for path in [
        "/sessions",
        "/world/instances",
        "/game-servers",
        "/cmd/players",
        "/logs/tail",
        "/events",
    ] {
        assert_eq!(
            metrics_status(&h, reqwest::Method::GET, path, METRICS_TOKEN).await,
            404,
            "{path}"
        );
    }
    h.shutdown(Duration::from_secs(10)).await.unwrap();
}

#[tokio::test]
async fn the_metrics_listener_asks_a_loopback_peer_for_its_token() {
    let h = ro_admin::spawn_metrics(
        ro_admin::MetricsConfig {
            bind: "127.0.0.1:0".parse().unwrap(),
            token: METRICS_TOKEN.to_owned(),
        },
        metrics_handle(),
    )
    .unwrap();
    for token in ["", "wrong", "metrics-token-of-the-admin-tests-2"] {
        for path in ["/metrics", "/health"] {
            assert_eq!(
                metrics_status(&h, reqwest::Method::GET, path, token).await,
                401,
                "{path} {token:?}"
            );
        }
    }
    h.shutdown(Duration::from_secs(10)).await.unwrap();
}

#[test]
fn the_metrics_listener_needs_loopback_and_a_token() {
    for (bind, token) in [
        ("0.0.0.0:0", METRICS_TOKEN),
        ("10.0.0.5:0", METRICS_TOKEN),
        ("127.0.0.1:0", ""),
        ("127.0.0.1:0", "  "),
    ] {
        let config = ro_admin::MetricsConfig {
            bind: bind.parse().unwrap(),
            token: token.to_owned(),
        };
        let shown = format!("{config:?}");
        assert!(!shown.contains(METRICS_TOKEN), "{shown}");
        assert!(
            matches!(
                ro_admin::spawn_metrics(config, metrics_handle()),
                Err(AdminError::UnsafeMetrics)
            ),
            "{shown}"
        );
    }
}

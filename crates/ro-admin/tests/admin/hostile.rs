//! Bytes nobody should send to the admin port (Phase 8 Task 34, R-PROTO-7). The port is on loopback, so
//! these come from another program on the machine: each connection ends, no command runs, and the
//! server's thread goes on answering.

use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use super::*;

/// Longer than every limit of the server (10 s); only a held connection waits for it.
const WAIT: Duration = Duration::from_secs(30);

/// What the server writes until it closes, after a client that sent `bytes` and nothing more.
async fn answer_to(addr: SocketAddr, bytes: &[u8]) -> String {
    answer_of(addr, bytes, true).await
}

/// The answer to `bytes`; with `half_close` the client says at once that it sends nothing more, which a
/// server may take for a client that has gone before its answer.
async fn answer_of(addr: SocketAddr, bytes: &[u8], half_close: bool) -> String {
    let mut stream = TcpStream::connect(addr).await.unwrap();
    let _ = stream.write_all(bytes).await;
    if half_close {
        let _ = stream.shutdown().await;
    }
    let mut answer = Vec::new();
    let _ = tokio::time::timeout(WAIT, stream.read_to_end(&mut answer))
        .await
        .expect("the connection is held");
    String::from_utf8_lossy(&answer).into_owned()
}

#[tokio::test]
async fn the_admin_port_survives_hostile_requests() {
    let runs = Arc::new(AtomicUsize::new(0));
    let mut registry = CommandRegistry::new();
    let counted = Arc::clone(&runs);
    registry
        .register(
            "count",
            Arc::new(move |_| {
                counted.fetch_add(1, Ordering::SeqCst);
                Box::pin(async { Ok(json!(1)) })
            }),
        )
        .unwrap();
    let (h, _tx) = start_with(registry);
    let addr = h.local_addr();
    let post = |head: &str, body: &str| {
        format!(
            "POST /cmd/count HTTP/1.1\r\nHost: 127.0.0.1\r\n{head}Content-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .into_bytes()
    };
    let json_type = "Content-Type: application/json\r\n";
    let good = r#"{"args":[]}"#;
    let requests: Vec<Vec<u8>> = vec![
        Vec::new(),
        b"\r\n\r\n".to_vec(),
        b"\x16\x03\x01\x02\x00\x01".to_vec(),
        vec![0; 1000],
        vec![b'A'; 600 * 1024],
        b"GET /health HTTP/1.1\r\n\r\n".to_vec(),
        b"GET /health HTTP/1.1\r\nHost: evil.example\r\n\r\n".to_vec(),
        b"GET /health HTTP/1.1\r\nHost: 127.0.0.1\r\nHost: evil.example\r\n\r\n".to_vec(),
        b"GET http://evil.example/health HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n".to_vec(),
        b"GET /logs/tail?n=99999999999999999999 HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n".to_vec(),
        b"GET /events HTTP/1.1\r\nHost: 127.0.0.1\r\nUpgrade: websocket\r\n\r\n".to_vec(),
        // A command as a page in a browser could send it, and with bodies of another shape.
        post(
            "Origin: http://evil.example\r\nContent-Type: application/json\r\n",
            good,
        ),
        post("Content-Type: text/plain\r\n", good),
        post(json_type, ""),
        post(json_type, "{"),
        post(json_type, "[]"),
        post(json_type, r#"{"args":[1]}"#),
        post(json_type, &"[".repeat(60_000)),
        post(json_type, &" ".repeat(70_000)),
        // A body that ends before its length.
        format!(
            "POST /cmd/count HTTP/1.1\r\nHost: 127.0.0.1\r\n{json_type}Content-Length: 50\r\n\r\n{{"
        )
        .into_bytes(),
    ];
    for request in &requests {
        let answer = answer_to(addr, request).await;
        let start = String::from_utf8_lossy(&request[..request.len().min(60)]).into_owned();
        assert!(!answer.starts_with("HTTP/1.1 2"), "{start:?}: {answer}");
        assert!(!answer.starts_with("HTTP/1.1 5"), "{start:?}: {answer}");
    }
    assert_eq!(runs.load(Ordering::SeqCst), 0, "a refused request ran");
    // Vacuum guard: the same command in its right form runs.
    let closing = format!("{json_type}Connection: close\r\n");
    let answer = answer_of(addr, &post(&closing, good), false).await;
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer:?}");
    assert_eq!(runs.load(Ordering::SeqCst), 1);
    assert_eq!(get(&h, "/health").await.status(), 200);
}

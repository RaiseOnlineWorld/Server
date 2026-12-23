//! The connections of the login listeners (Phase 4 area review, C-1 and M-1), over real sockets: the
//! web shop has places of its own, and no connection outlives the listeners.

use std::net::SocketAddr;
use std::time::Duration;

use ro_login::config::{ConnectionLimits, MAX_CONNECTIONS, SHOP_MAX_CONNECTIONS};
use ro_login::serve_listeners_with;
use ro_login::tls::server_config;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

use super::{TlsConfig, auto_register, fixture};

const SHOP: &str = "shop.riseonlineworld.com";
const LOGIN: &str = "login.riseonlineworld.com";
/// Longer than any of these steps takes; only a failure waits for it.
const WAIT: Duration = Duration::from_secs(30);

struct Served {
    addr: SocketAddr,
    stop: oneshot::Sender<()>,
    task: JoinHandle<()>,
}

/// The login API with the shop on loopback; the tests use the plain-HTTP listener.
async fn serve() -> Served {
    serve_with(ConnectionLimits::default()).await
}

async fn serve_with(limits: ConnectionLimits) -> Served {
    let dir = tempfile::tempdir().unwrap();
    let key = rcgen::KeyPair::generate().unwrap();
    let cert = rcgen::CertificateParams::new(vec!["localhost".to_owned()])
        .unwrap()
        .self_signed(&key)
        .unwrap();
    let write = |name: &str, text: String| {
        let path = dir.path().join(name);
        std::fs::write(&path, text).unwrap();
        path
    };
    let tls = server_config(&TlsConfig {
        cert_path: write("cert.pem", cert.pem()),
        key_path: write("key.pem", key.serialize_pem()),
        ca_path: None,
    })
    .unwrap();
    let tls_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let dev_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = dev_listener.local_addr().unwrap();
    let state = fixture(auto_register(true)).state;
    let (shop, _) = super::webshop::shop(0);
    let (stop, stopped) = oneshot::channel::<()>();
    let task = tokio::spawn(serve_listeners_with(
        tls_listener,
        Some(dev_listener),
        tls,
        (state, Some(shop)),
        limits,
        async {
            let _ = stopped.await;
        },
    ));
    Served { addr, stop, task }
}

/// Sends one request over `stream` and reads the head of its answer with the body it announces.
async fn ask(stream: &mut TcpStream, host: &str, path: &str) -> String {
    let request = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\n\r\n");
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut answer = Vec::new();
    loop {
        let text = String::from_utf8_lossy(&answer).into_owned();
        if let Some((head, body)) = text.split_once("\r\n\r\n") {
            let length: usize = head
                .to_ascii_lowercase()
                .lines()
                .find_map(|l| l.strip_prefix("content-length: ").map(str::to_owned))
                .map_or(0, |v| v.parse().unwrap());
            if body.len() >= length {
                return text;
            }
        }
        let read = tokio::time::timeout(WAIT, stream.read_buf(&mut answer))
            .await
            .expect("no answer")
            .unwrap();
        assert_ne!(read, 0, "closed without an answer");
    }
}

#[tokio::test]
async fn the_shop_has_its_own_connections_and_the_login_answers_when_they_are_taken() {
    const PLACES: usize = 3;
    let server = serve_with(ConnectionLimits {
        shop: PLACES,
        ..ConnectionLimits::default()
    })
    .await;
    let mut held = Vec::new();
    for at in 0..PLACES {
        let mut stream = TcpStream::connect(server.addr).await.unwrap();
        let answer = ask(&mut stream, SHOP, "/").await;
        assert!(answer.starts_with("HTTP/1.1 403"), "{at}: {answer}");
        held.push(stream);
    }
    let mut one_more = TcpStream::connect(server.addr).await.unwrap();
    let answer = ask(&mut one_more, SHOP, "/").await;
    assert!(answer.starts_with("HTTP/1.1 503"), "{answer}");
    assert!(answer.contains("connection: close"), "{answer}");
    // Re-review N-3: a call of the page gets a refusal its script reads, so it never tells the player
    // that a purchase nobody asked for was not confirmed.
    let mut call = TcpStream::connect(server.addr).await.unwrap();
    let answer = ask(&mut call, SHOP, "/ajax/buy").await;
    let (head, body) = answer.split_once("\r\n\r\n").unwrap();
    assert!(head.starts_with("HTTP/1.1 503"), "{head}");
    assert!(head.contains("content-type: application/json"), "{head}");
    let refusal: serde_json::Value = serde_json::from_str(body).unwrap();
    assert_eq!(refusal["type"], "error");
    let text = refusal["message"].as_str().unwrap();
    assert!(text.contains("Hiçbir şey satın alınmadı"), "{text}");
    let mut login = TcpStream::connect(server.addr).await.unwrap();
    let answer = ask(&mut login, LOGIN, "/check").await;
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    // A connection that has its place keeps it for its next request.
    let answer = ask(&mut held[0], SHOP, "/").await;
    assert!(answer.starts_with("HTTP/1.1 403"), "{answer}");
}

#[tokio::test]
async fn a_connection_left_open_ends_with_the_listeners() {
    let server = serve().await;
    let mut kept = TcpStream::connect(server.addr).await.unwrap();
    let answer = ask(&mut kept, LOGIN, "/check").await;
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    server.stop.send(()).unwrap();
    tokio::time::timeout(WAIT, server.task)
        .await
        .expect("the listeners did not stop")
        .unwrap();
    // The listeners' task is over, so nothing is left that could answer.
    let _ = kept
        .write_all(b"GET /check HTTP/1.1\r\nHost: login\r\n\r\n")
        .await;
    let mut rest = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(5), kept.read_to_end(&mut rest))
        .await
        .expect("the connection is still open");
    assert_eq!(String::from_utf8_lossy(&rest), "", "a request was answered");
}

/// Re-review N-3: two hundred players may open the shop within the ten seconds an idle connection
/// lives, with the six connections a browser opens each.
#[test]
fn two_hundred_players_can_open_the_shop_at_once() {
    const PLAYERS: usize = 200;
    const BROWSER_CONNECTIONS: usize = 6;
    let limits = ConnectionLimits::default();
    assert_eq!(limits.shop, SHOP_MAX_CONNECTIONS);
    assert!(limits.shop >= PLAYERS * BROWSER_CONNECTIONS);
    // One address holds no more than a quarter of the login's places, and forty players behind it fit.
    assert!(limits.per_address * 4 <= MAX_CONNECTIONS);
    assert!(limits.per_address >= 40 * BROWSER_CONNECTIONS);
}

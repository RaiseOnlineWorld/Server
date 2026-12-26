//! The connections of the login listeners (Phase 4 area review, C-1 and M-1), over real sockets: the
//! web shop has places of its own, and no connection outlives the listeners.

use std::net::SocketAddr;
use std::time::Duration;

use ro_login::config::ConnectionLimits;
use ro_login::tls::server_config;
use ro_login::{LoginLimits, serve_listeners_with};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

use super::{TlsConfig, auto_register, fixture};

pub(super) const SHOP: &str = "shop.riseonlineworld.com";
pub(super) const LOGIN: &str = "login.riseonlineworld.com";
/// Longer than any of these steps takes; only a failure waits for it.
const WAIT: Duration = Duration::from_secs(30);

pub(super) struct Served {
    /// The plain-HTTP listener.
    pub(super) addr: SocketAddr,
    /// The TLS listener.
    pub(super) tls: SocketAddr,
    stop: oneshot::Sender<()>,
    task: JoinHandle<()>,
}

/// The login API with the shop on loopback; the tests use the plain-HTTP listener.
pub(super) async fn serve() -> Served {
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
    let tls_addr = tls_listener.local_addr().unwrap();
    let state = fixture(auto_register(true)).state;
    let (shop, _) = super::webshop::shop(0);
    let (stop, stopped) = oneshot::channel::<()>();
    let task = tokio::spawn(serve_listeners_with(
        tls_listener,
        Some(dev_listener),
        tls,
        (state, Some(shop)),
        LoginLimits {
            connections: limits,
            ..LoginLimits::default()
        },
        async {
            let _ = stopped.await;
        },
    ));
    Served {
        addr,
        tls: tls_addr,
        stop,
        task,
    }
}

/// Sends one request over `stream` and reads the head of its answer with the body it announces.
pub(super) async fn ask(stream: &mut TcpStream, host: &str, path: &str) -> String {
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

/// G-P4-98: a connection above the login's places is told so before anything is asked; the shop's page
/// reads that nothing was bought.
#[tokio::test]
async fn a_refused_shop_connection_gets_an_answer() {
    let server = serve_with(ConnectionLimits {
        login: 1,
        refusals: 3,
        ..ConnectionLimits::default()
    })
    .await;
    let mut held = TcpStream::connect(server.addr).await.unwrap();
    let answer = ask(&mut held, LOGIN, "/check").await;
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    for (host, path, says) in [
        // A call without a `lang` header is answered in Turkish, the page's first language.
        (SHOP, "/ajax/buy", "Hiçbir şey satın alınmadı."),
        (SHOP, "/", "the shop is busy"),
        (
            LOGIN,
            "/check",
            ro_protocol::facts::HTTP_REFUSAL_SERVER_ERROR,
        ),
    ] {
        let mut refused = TcpStream::connect(server.addr).await.unwrap();
        let answer = ask(&mut refused, host, path).await;
        assert!(answer.starts_with("HTTP/1.1 503"), "{answer}");
        assert!(answer.contains("connection: close"), "{answer}");
        assert!(answer.contains(says), "{answer}");
        // The server closes it.
        let mut rest = Vec::new();
        let _ = tokio::time::timeout(WAIT, refused.read_to_end(&mut rest))
            .await
            .expect("the refused connection is still open");
    }
    // The connection that has its place keeps it.
    let answer = ask(&mut held, LOGIN, "/check").await;
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
}

/// The committed limits against the players they are for (re-review N-3, G-P4-99): two hundred open the
/// shop within the ten seconds an idle connection lives, with the six connections a browser opens each;
/// forty behind one address open the shop and log in, also while the login is crowded.
#[test]
fn the_default_limits_hold_the_players_they_are_made_for() {
    const BROWSER_CONNECTIONS: usize = 6;
    const CAFE: usize = 40;
    let limits = LoginLimits::default();
    let c = limits.connections;
    assert_eq!(limits.check(), Ok(()));
    assert!(c.shop >= 200 * BROWSER_CONNECTIONS);
    assert!(c.shop_per_source >= CAFE * BROWSER_CONNECTIONS);
    assert!(c.login_per_source_crowded >= CAFE);
    for of_logins in [
        limits.new_accounts,
        limits.failed_logins,
        limits.running_logins_crowded,
    ] {
        assert!(usize::try_from(of_logins).unwrap() >= CAFE);
    }
    // One address never holds more than a fifth of the login's places.
    assert!(c.login_per_source * 5 <= c.login);
}

#[test]
fn too_few_places_for_the_assumed_players_are_refused() {
    let mut limits = LoginLimits::for_players(200);
    let refused = limits.check().unwrap_err();
    assert!(refused.contains("at least 3200 are needed"), "{refused}");
    limits.connections.login = 3200;
    let refused = limits.check().unwrap_err();
    assert!(refused.contains("at least 2400 are needed"), "{refused}");
    limits.connections.shop = 2400;
    assert_eq!(limits.check(), Ok(()));
}

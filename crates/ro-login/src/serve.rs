//! The listeners of the login API: TLS on `bind` and, optionally, plain HTTP on `dev_bind`.
//!
//! Per connection, in this order: connection cap (one above it is answered with 503 while there is a
//! place for that, else closed right after accept), TLS handshake with a
//! timeout, then HTTP/1.1 with a header-read timeout and a write timeout (a client that does not read
//! its answer is cut off). The peer address is added to every request as `ConnectInfo<SocketAddr>`
//! (`ip` of `/login`, K94 P2).
//!
//! **Places** ([`Slots`]). A connection starts in the login's places; a TLS handshake that names the web
//! shop's host, or its first request for that host, moves it to the shop's own places
//! ([`ConnectionSlot::move_to_shop`]), so the shop cannot take the login's. One client address holds a
//! bounded number of each.
//!
//! **Stop.** The listeners close first; each connection then finishes the request it is at and ends.
//! What is still open after [`CONNECTION_STOP_LIMIT`] is closed. No connection outlives
//! [`serve_listeners_with`]: dropping its future closes them all.

use std::future::Future;
use std::net::SocketAddr;
use std::pin::pin;
use std::sync::Arc;
use std::time::Duration;

use axum::Extension;
use axum::Router;
use axum::extract::{ConnectInfo, Request};
use axum::http::{HeaderValue, header};
use axum::response::{IntoResponse, Response};
use hyper_util::rt::{TokioExecutor, TokioIo, TokioTimer};
use hyper_util::server::conn::auto;
use hyper_util::service::TowerToHyperService;
use ro_util::Clock;
use ro_util::stream::WriteTimeout;
use rustls::ServerConfig;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpListener;
use tokio::sync::watch;
use tokio::task::{JoinError, JoinSet};
use tokio_rustls::TlsAcceptor;

use crate::config::{
    CONNECTION_BUFFER_BYTES, CONNECTION_STOP_LIMIT, HEADER_READ_TIMEOUT, LoginConfig, LoginLimits,
    TLS_HANDSHAKE_TIMEOUT, WRITE_TIMEOUT,
};
use crate::error::{LoginError, Refusal};
use crate::places::{ConnectionSlot, RefusalPlace, Slots};
use crate::request_rate::{self, RequestRate};
use crate::router::router;
use crate::state::LoginState;
use crate::tls;
use crate::webshop::{self, ShopState};

mod panel;

pub use panel::PanelListener;

/// Pause after a failed accept (typically file-descriptor exhaustion), so the loop does not spin.
const ACCEPT_BACKOFF: Duration = Duration::from_millis(50);

async fn bind(addr: SocketAddr) -> Result<TcpListener, LoginError> {
    TcpListener::bind(addr)
        .await
        .map_err(|source| LoginError::Bind { addr, source })
}

/// The login API's listeners, bound and not yet serving: [`LoginListeners::bind`] reads the TLS
/// files and binds every listener, so a taken port is reported before anything is served;
/// [`LoginListeners::serve`] serves them.
#[derive(Debug)]
pub struct LoginListeners {
    tls_listener: TcpListener,
    dev_listener: Option<TcpListener>,
    tls: Arc<ServerConfig>,
    shop: Option<Arc<ShopState>>,
    limits: LoginLimits,
}

impl LoginListeners {
    /// Reads the TLS files and binds the configured listeners. A `dev_bind` outside loopback is
    /// refused before anything is bound (plain HTTP carries passwords).
    pub async fn bind(cfg: &LoginConfig) -> Result<Self, LoginError> {
        if let Some(addr) = cfg.dev_bind
            && !addr.ip().to_canonical().is_loopback()
        {
            return Err(LoginError::DevBindNotLoopback { addr });
        }
        let tls = tls::server_config(&cfg.tls)?;
        let tls_listener = bind(cfg.bind).await?;
        let dev_listener = match cfg.dev_bind {
            Some(addr) => Some(bind(addr).await?),
            None => None,
        };
        Ok(Self {
            tls_listener,
            dev_listener,
            tls,
            shop: None,
            limits: cfg.limits.clone(),
        })
    }

    /// The listeners, which also serve the web shop for its host (Phase 4 Task 28).
    #[must_use]
    pub fn with_shop(self, shop: Arc<ShopState>) -> Self {
        Self {
            shop: Some(shop),
            ..self
        }
    }

    /// The bound address of the TLS listener.
    pub fn local_addr(&self) -> std::io::Result<SocketAddr> {
        self.tls_listener.local_addr()
    }

    /// The bound address of the development listener, if there is one.
    pub fn dev_local_addr(&self) -> Option<std::io::Result<SocketAddr>> {
        self.dev_listener.as_ref().map(TcpListener::local_addr)
    }

    /// Serves until `shutdown` resolves (see [`serve_listeners`]).
    pub async fn serve(self, state: LoginState, shutdown: impl Future<Output = ()> + Send) {
        serve_listeners_with(
            self.tls_listener,
            self.dev_listener,
            self.tls,
            (state, self.shop),
            self.limits,
            shutdown,
        )
        .await;
    }
}

/// Reads the TLS files, binds the configured listeners and serves until `shutdown` resolves. A
/// `dev_bind` outside loopback is refused before anything is bound (plain HTTP carries passwords).
pub async fn serve(
    cfg: LoginConfig,
    state: LoginState,
    shutdown: impl Future<Output = ()> + Send,
) -> Result<(), LoginError> {
    LoginListeners::bind(&cfg)
        .await?
        .serve(state, shutdown)
        .await;
    Ok(())
}

/// Serves on listeners that are already bound (the tests bind port 0) until `shutdown` resolves.
/// Stops accepting then; the open connections finish their request within
/// [`CONNECTION_STOP_LIMIT`].
pub async fn serve_listeners(
    tls_listener: TcpListener,
    dev_listener: Option<TcpListener>,
    tls: Arc<ServerConfig>,
    state: LoginState,
    shutdown: impl Future<Output = ()> + Send,
) {
    serve_listeners_with(
        tls_listener,
        dev_listener,
        tls,
        (state, None),
        LoginLimits::default(),
        shutdown,
    )
    .await;
}

/// [`serve_listeners`], also serving the web shop `shop` for its host (Phase 4 Task 28).
pub async fn serve_listeners_with(
    tls_listener: TcpListener,
    dev_listener: Option<TcpListener>,
    tls: Arc<ServerConfig>,
    (state, shop): (LoginState, Option<Arc<ShopState>>),
    limits: LoginLimits,
    shutdown: impl Future<Output = ()> + Send,
) {
    let clock = Arc::clone(&state.inner().clock);
    let requests = RequestRate::new(&limits, Arc::clone(&clock));
    let login = router(state).layer(axum::middleware::from_fn_with_state(
        requests,
        request_rate::limit,
    ));
    let app = App {
        busy: busy_router(shop.clone()),
        served: match &shop {
            Some(shop) => {
                let shop_router = webshop::router(Arc::clone(shop));
                login.layer(axum::middleware::from_fn_with_state(
                    (Arc::clone(shop), shop_router),
                    webshop::by_host,
                ))
            }
            None => login,
        },
        shop,
        clock,
    };
    if let Ok(addr) = tls_listener.local_addr() {
        tracing::info!(%addr, "login API listening (TLS)");
    }
    let slots = Slots::new(&limits);
    let dev_slots = slots.another_listener();
    let (stop, stop_rx) = watch::channel(false);
    let tls_loop = accept_loop(
        tls_listener,
        Some(TlsAcceptor::from(tls)),
        app.clone(),
        slots,
        stop_rx.clone(),
    );
    let dev_loop = async {
        if let Some(listener) = dev_listener {
            if let Ok(addr) = listener.local_addr() {
                tracing::info!(%addr, "login API listening (plain HTTP, development)");
            }
            accept_loop(listener, None, app.clone(), dev_slots, stop_rx).await;
        }
    };
    let mut loops = pin!(async { tokio::join!(tls_loop, dev_loop) });
    tokio::select! {
        () = shutdown => {
            tracing::info!("login API stopped accepting");
            stop.send_replace(true);
            loops.await;
        }
        _ = loops.as_mut() => {}
    }
}

/// What the listeners serve.
#[derive(Clone)]
struct App {
    /// The login API, with the web shop on its host.
    served: Router,
    /// The answer to a connection without a place.
    busy: Router,
    shop: Option<Arc<ShopState>>,
    clock: Arc<dyn Clock>,
}

/// Answers every request with 503 and closes its connection: nothing was asked of World or the
/// database, and the client can tell that from a lost answer (G-P4-98).
fn busy_router(shop: Option<Arc<ShopState>>) -> Router {
    Router::new().fallback(move |request: Request| {
        let is_shop = shop.as_ref().is_some_and(|shop| {
            shop.serves(
                request
                    .headers()
                    .get(header::HOST)
                    .and_then(|value| value.to_str().ok()),
            )
        });
        let answer = if is_shop {
            webshop::busy(
                webshop::texts::Lang::of_call(request.headers()),
                request.uri().path(),
            )
        } else {
            closing(Refusal::SERVER_ERROR.into_response())
        };
        std::future::ready(answer)
    })
}

/// `response`, after which the connection closes.
fn closing(mut response: Response) -> Response {
    response
        .headers_mut()
        .insert(header::CONNECTION, HeaderValue::from_static("close"));
    response
}

/// What a connection holds until it ends.
enum Place {
    /// A place among the login's or the shop's.
    Served(Arc<ConnectionSlot>),
    /// A place to be refused in.
    Refused(#[expect(dead_code, reason = "held until the connection ends")] RefusalPlace),
}

/// Resolves when the listeners stop (or their owner is gone).
async fn stopped(stop: &mut watch::Receiver<bool>) {
    let _ = stop.wait_for(|stop| *stop).await;
}

/// Accepts until `stop`, then waits for the open connections (module documentation).
async fn accept_loop(
    listener: TcpListener,
    acceptor: Option<TlsAcceptor>,
    app: App,
    slots: Slots,
    mut stop: watch::Receiver<bool>,
) {
    let mut connections = JoinSet::new();
    loop {
        let accepted = tokio::select! {
            biased;
            () = stopped(&mut stop) => break,
            Some(ended) = connections.join_next() => {
                log_panic(ended);
                continue;
            }
            accepted = listener.accept() => accepted,
        };
        let (stream, peer) = match accepted {
            Ok(pair) => pair,
            Err(error) => {
                tracing::warn!(%error, "login accept failed");
                tokio::time::sleep(ACCEPT_BACKOFF).await;
                continue;
            }
        };
        let now = app.clock.now();
        let place = match slots.connection(peer.ip(), now) {
            Ok(slot) => Place::Served(slot),
            Err(no_place) => {
                if let Some(refused_since_last_line) = no_place.log {
                    tracing::warn!(peer = %peer.ip(), limit = no_place.limit, refused_since_last_line, "login connection limit reached, connection refused");
                }
                match slots.refusal(peer.ip(), now) {
                    Some(place) => Place::Refused(place),
                    None => continue,
                }
            }
        };
        connections.spawn(serve_accepted(
            stream,
            peer,
            acceptor.clone(),
            app.clone(),
            place,
            stop.clone(),
        ));
    }
    drop(listener);
    let all_ended = async {
        while let Some(ended) = connections.join_next().await {
            log_panic(ended);
        }
    };
    if tokio::time::timeout(CONNECTION_STOP_LIMIT, all_ended)
        .await
        .is_err()
    {
        tracing::info!(
            open = connections.len(),
            "login connections closed at the stop limit"
        );
        connections.shutdown().await;
    }
}

/// A connection task ends without a result; only its panic is worth a line.
fn log_panic(ended: Result<(), JoinError>) {
    if let Err(error) = ended
        && error.is_panic()
    {
        tracing::error!(%error, "login connection task panicked");
    }
}

/// One accepted connection: the TLS handshake, if the listener has TLS, then HTTP.
async fn serve_accepted<S>(
    stream: S,
    peer: SocketAddr,
    acceptor: Option<TlsAcceptor>,
    app: App,
    place: Place,
    mut stop: watch::Receiver<bool>,
) where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    // Below the TLS layer, where every byte that leaves counts as progress: TLS holds more than a
    // slow line takes within the limit (re-review N-4).
    let stream = WriteTimeout::new(stream, WRITE_TIMEOUT);
    let Some(acceptor) = acceptor else {
        return serve_connection(stream, peer, app, place, stop).await;
    };
    let handshake = tokio::select! {
        () = stopped(&mut stop) => return,
        handshake = tokio::time::timeout(TLS_HANDSHAKE_TIMEOUT, acceptor.accept(stream)) => handshake,
    };
    match handshake {
        Ok(Ok(stream)) => {
            // A browser opens connections ahead of their first request: the name in the handshake
            // already tells whose place such a one takes. Without a free place of the shop it keeps
            // the login's until its first request is refused ([`webshop::by_host`]).
            if let (Place::Served(slot), Some(shop)) = (&place, &app.shop)
                && shop.serves(stream.get_ref().1.server_name())
            {
                let _ = slot.move_to_shop(app.clock.now());
            }
            serve_connection(stream, peer, app, place, stop).await;
        }
        Ok(Err(error)) => {
            tracing::debug!(peer = %peer.ip(), %error, "TLS handshake failed");
        }
        Err(_) => tracing::debug!(peer = %peer.ip(), "TLS handshake timed out"),
    }
}

/// Serves HTTP/1.1 on `stream` (whose writes time out, [`serve_accepted`]) until the client closes it, a timeout, or `stop`, which lets the
/// request in progress finish.
async fn serve_connection<S>(
    stream: S,
    peer: SocketAddr,
    app: App,
    place: Place,
    mut stop: watch::Receiver<bool>,
) where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let router = match &place {
        Place::Served(slot) => app.served.layer(Extension(Arc::clone(slot))),
        Place::Refused(_) => app.busy,
    };
    let router = router.layer(Extension(ConnectInfo(peer)));
    let mut builder = auto::Builder::new(TokioExecutor::new());
    builder
        .http1()
        .timer(TokioTimer::new())
        .header_read_timeout(HEADER_READ_TIMEOUT)
        .max_buf_size(CONNECTION_BUFFER_BYTES);
    let builder = builder.http1_only();
    let mut connection =
        pin!(builder.serve_connection(TokioIo::new(stream), TowerToHyperService::new(router)));
    let served = tokio::select! {
        served = connection.as_mut() => served,
        () = stopped(&mut stop) => {
            connection.as_mut().graceful_shutdown();
            connection.await
        }
    };
    if let Err(error) = served {
        tracing::debug!(peer = %peer.ip(), %error, "login connection ended with an error");
    }
    drop(place);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ConnectionLimits;
    use ro_util::ManualClock;
    use std::net::{IpAddr, Ipv4Addr};
    use std::time::Instant;
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

    const PEER: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

    /// One place.
    fn slots() -> Slots {
        Slots::new(&LoginLimits {
            connections: ConnectionLimits {
                login: 1,
                shop: 1,
                ..ConnectionLimits::default()
            },
            ..LoginLimits::default()
        })
    }

    /// A place of `slots`, which has one.
    fn place(slots: &Slots) -> Place {
        Place::Served(slots.connection(PEER, Instant::now()).unwrap())
    }

    fn app(served: Router) -> App {
        App {
            served,
            busy: busy_router(None),
            shop: None,
            clock: Arc::new(ManualClock::new(0)),
        }
    }

    /// C-1: a client that asks for a large answer and does not read it is cut off, and its place is
    /// free again.
    #[tokio::test(start_paused = true)]
    async fn a_client_that_does_not_read_is_cut_off_and_frees_its_place() {
        let slots = slots();
        let held = place(&slots);
        assert!(
            slots.connection(PEER, Instant::now()).is_err(),
            "vacuum guard: one place"
        );
        let (server_side, mut client) = tokio::io::duplex(1024);
        let served = Router::new().fallback(|| async { vec![b'x'; 1 << 20] });
        let (_stop_tx, stop) = watch::channel(false);
        let started = tokio::time::Instant::now();
        let connection = tokio::spawn(serve_accepted(
            server_side,
            "127.0.0.1:4000".parse().unwrap(),
            None,
            app(served),
            held,
            stop,
        ));
        client
            .write_all(b"GET / HTTP/1.1\r\nHost: x\r\n\r\n")
            .await
            .unwrap();
        tokio::time::timeout(WRITE_TIMEOUT * 6, connection)
            .await
            .expect("the connection is still held")
            .unwrap();
        assert!(started.elapsed() >= WRITE_TIMEOUT);
        assert!(slots.connection(PEER, Instant::now()).is_ok());
    }

    /// A client that reads slowly but steadily gets the whole answer.
    #[tokio::test(start_paused = true)]
    async fn a_slow_reader_gets_its_whole_answer() {
        const ANSWER: usize = 64 * 1024;
        let slots = slots();
        let (server_side, mut client) = tokio::io::duplex(4096);
        let served = Router::new().fallback(|| async { vec![b'x'; ANSWER] });
        let (_stop_tx, stop) = watch::channel(false);
        tokio::spawn(serve_accepted(
            server_side,
            "127.0.0.1:4000".parse().unwrap(),
            None,
            app(served),
            place(&slots),
            stop,
        ));
        client
            .write_all(b"GET / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
            .await
            .unwrap();
        let started = tokio::time::Instant::now();
        let (mut got, mut part) = (0, [0_u8; 4096]);
        loop {
            // Paused time: the wait of a slow reader, not of the test.
            tokio::time::sleep(WRITE_TIMEOUT / 2).await;
            match client.read(&mut part).await.unwrap() {
                0 => break,
                read => got += read,
            }
        }
        assert!(got > ANSWER, "{got}: the head and the body");
        assert!(started.elapsed() > WRITE_TIMEOUT, "vacuum guard");
    }

    /// A certificate for `localhost` with the server's and a client's configuration for it.
    fn tls_pair() -> (TlsAcceptor, tokio_rustls::TlsConnector) {
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let key = rcgen::KeyPair::generate().unwrap();
        let cert = rcgen::CertificateParams::new(vec!["localhost".to_owned()])
            .unwrap()
            .self_signed(&key)
            .unwrap();
        let server = ServerConfig::builder_with_provider(Arc::clone(&provider))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(
                vec![cert.der().clone()],
                rustls::pki_types::PrivateKeyDer::try_from(key.serialize_der()).unwrap(),
            )
            .unwrap();
        let mut roots = rustls::RootCertStore::empty();
        roots.add(cert.der().clone()).unwrap();
        let client = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth();
        (
            TlsAcceptor::from(Arc::new(server)),
            tokio_rustls::TlsConnector::from(Arc::new(client)),
        )
    }

    /// Re-review N-4: over TLS too, a line that takes a few bytes every five seconds is slow, not
    /// stalled: the TLS layer holds far more than leaves within the write timeout.
    #[tokio::test(start_paused = true)]
    async fn a_slow_line_gets_its_whole_answer_over_tls() {
        const ANSWER: usize = 256 * 1024;
        const STEP: usize = 4096;
        let slots = slots();
        let (acceptor, connector) = tls_pair();
        let (server_side, line_in) = tokio::io::duplex(STEP);
        let (line_out, client_side) = tokio::io::duplex(ANSWER * 2);
        let (mut from_server, mut to_server) = tokio::io::split(line_in);
        let (mut from_client, mut to_client) = tokio::io::split(line_out);
        tokio::spawn(async move { tokio::io::copy(&mut from_client, &mut to_server).await });
        tokio::spawn(async move {
            let mut part = [0_u8; STEP];
            while let Ok(read @ 1..) = from_server.read(&mut part).await {
                to_client.write_all(&part[..read]).await.unwrap();
                tokio::time::sleep(WRITE_TIMEOUT / 2).await;
            }
            to_client.shutdown().await.unwrap();
        });
        let served = Router::new().fallback(|| async { vec![b'x'; ANSWER] });
        let (_stop_tx, stop) = watch::channel(false);
        tokio::spawn(serve_accepted(
            server_side,
            "127.0.0.1:4000".parse().unwrap(),
            Some(acceptor),
            app(served),
            place(&slots),
            stop,
        ));
        let mut client = connector
            .connect("localhost".try_into().unwrap(), client_side)
            .await
            .unwrap();
        client
            .write_all(b"GET / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
            .await
            .unwrap();
        let mut answer = Vec::new();
        // The error of a line that was cut off is the assertion below.
        let _ = client.read_to_end(&mut answer).await;
        assert!(answer.len() > ANSWER, "cut off after {}", answer.len());
    }

    /// A connection without a place is told so and closed; the login API is not asked.
    #[tokio::test]
    async fn a_refused_connection_gets_an_answer_and_is_closed() {
        let slots = slots();
        let refused = Place::Refused(slots.refusal(PEER, Instant::now()).unwrap());
        let (server_side, mut client) = tokio::io::duplex(4096);
        let served = Router::new().fallback(|| async { "served" });
        let (_stop_tx, stop) = watch::channel(false);
        tokio::spawn(serve_accepted(
            server_side,
            "127.0.0.1:4000".parse().unwrap(),
            None,
            app(served),
            refused,
            stop,
        ));
        client
            .write_all(b"POST /login HTTP/1.1\r\nHost: x\r\nContent-Length: 0\r\n\r\n")
            .await
            .unwrap();
        let mut answer = String::new();
        client.read_to_string(&mut answer).await.unwrap();
        assert!(answer.starts_with("HTTP/1.1 503"), "{answer}");
        assert!(answer.contains("connection: close"), "{answer}");
        assert!(answer.contains(r#""type":"error""#), "{answer}");
        assert!(!answer.contains("served"), "{answer}");
    }
}

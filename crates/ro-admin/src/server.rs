//! The HTTP/WebSocket server and its thread.
//!
//! Lock order: none; the only shared state is read-only config, a watch channel for shutdown and
//! an atomic counter of open WebSockets.

use crate::commands::{CommandOutcome, CommandRegistry, View};
use crate::exposition::without_ended_instances;
use crate::guard::{
    AdminConfig, MetricsConfig, accept_allowed, check_metrics_request, check_request,
    plain_http_warning, validate_exposure,
};
use crate::logs::{LogTail, TailQuery, tail_response};
use crate::{AdminError, AdminEvent};
use axum::Router;
use axum::extract::ws::{Message, WebSocketUpgrade};
use axum::extract::{ConnectInfo, Path, Query, Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Extension, Json};
use futures::{Sink, SinkExt, Stream, StreamExt};
use hyper_util::rt::{TokioExecutor, TokioIo, TokioTimer};
use hyper_util::server::conn::auto;
use hyper_util::service::TowerToHyperService;
use metrics_exporter_prometheus::PrometheusHandle;
use ro_util::stream::WriteTimeout;
use serde::Deserialize;
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, broadcast, oneshot, watch};

/// Largest accepted request body.
const MAX_BODY_BYTES: usize = 64 * 1024;
/// A WebSocket client that cannot take one frame within this time is disconnected.
const WS_SEND_TIMEOUT: Duration = Duration::from_secs(5);
/// How long shutdown waits for WebSockets to send their close frame.
const WS_CLOSE_GRACE: Duration = Duration::from_secs(1);
/// How long the runtime waits for leftover tasks when it is torn down.
const RUNTIME_TEARDOWN: Duration = Duration::from_millis(500);
/// After the server closes a connection it keeps reading and discarding the client's input for
/// at most this long, so an early answer (413, 408, ...) is not lost to a TCP reset.
const LINGER_TIMEOUT: Duration = Duration::from_secs(2);
/// Upper bound on the input discarded during the lingering close.
const LINGER_MAX_BYTES: usize = 1024 * 1024;
/// At most this many connections linger at once; further ones are closed immediately.
const MAX_LINGERING: usize = 64;
/// Size of the scratch buffer used to discard input during the lingering close.
const LINGER_READ_CHUNK: usize = 8 * 1024;

/// Resolves when shutdown was requested or the handle is gone.
async fn stopped(rx: &mut watch::Receiver<bool>) {
    // Err means the sender was dropped, which also means stop.
    let _ = rx.wait_for(|stop| *stop).await;
}

/// A counter has to be quiet this long before it starts over.
const LOG_QUIET_RESET_MS: u64 = 60_000;

/// Limits repeated log lines of one kind: the 1st, 2nd, 4th, 8th ... event is logged, so a flood
/// costs O(log n) lines. After `LOG_QUIET_RESET_MS` without events the count starts over, so a
/// later attack is logged again. `now_ms` is a monotonic millisecond reading supplied by the
/// caller (the server's start-relative clock; tests pass plain numbers).
struct LogLimiter {
    count: AtomicU64,
    last_event_ms: AtomicU64,
}

impl LogLimiter {
    fn new() -> Self {
        Self {
            count: AtomicU64::new(0),
            last_event_ms: AtomicU64::new(0),
        }
    }

    fn should_log(&self, now_ms: u64) -> bool {
        let last = self.last_event_ms.swap(now_ms, Ordering::Relaxed);
        if now_ms.saturating_sub(last) >= LOG_QUIET_RESET_MS {
            self.count.store(0, Ordering::Relaxed);
        }
        self.count
            .fetch_add(1, Ordering::Relaxed)
            .saturating_add(1)
            .is_power_of_two()
    }
}

/// What a listener offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Surface {
    /// The whole admin API.
    Admin,
    /// `/health` and `/metrics` only ([`spawn_metrics`]).
    Metrics,
}

impl Surface {
    /// The name of the listener's thread.
    const fn thread_name(self) -> &'static str {
        match self {
            Self::Admin => "ro-admin",
            Self::Metrics => "ro-metrics-api",
        }
    }
}

struct AppState {
    surface: Surface,
    cfg: AdminConfig,
    registry: CommandRegistry,
    events: broadcast::Sender<AdminEvent>,
    metrics: PrometheusHandle,
    /// Source of `GET /logs/tail`; `None` when the server runs without a log ring.
    log_tail: Option<Arc<dyn LogTail>>,
    shutdown: watch::Receiver<bool>,
    limits: AdminLimits,
    /// One permit per open connection. A permit is held by the connection task, so it is released
    /// when the task ends, panics or is cancelled.
    connection_slots: Arc<Semaphore>,
    /// One permit per open WebSocket; same RAII rule. Also tells shutdown when all sockets closed.
    ws_slots: Arc<Semaphore>,
    started: tokio::time::Instant,
    /// Separate limiters, so one noisy kind cannot hide another.
    guard_refusals: LogLimiter,
    filter_refusals: LogLimiter,
    cap_refusals: LogLimiter,
    accept_errors: LogLimiter,
}

impl AppState {
    fn now_ms(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }
}

/// Handle to the running admin server. Dropping it requests shutdown without waiting.
pub struct AdminHandle {
    local_addr: SocketAddr,
    stop: watch::Sender<bool>,
    done: Option<oneshot::Receiver<()>>,
    thread: Option<JoinHandle<()>>,
}

impl AdminHandle {
    /// The address the server actually listens on (resolves port 0).
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Stops accepting, closes open WebSockets, and waits for the admin thread to end, at most
    /// `limit`. Never blocks a tokio worker. Requests that are still running are cut. Teardown
    /// takes up to 1 s (WebSocket close grace) plus 0.5 s (runtime), so a `limit` below about 2 s
    /// can report [`AdminError::ShutdownTimeout`] although the thread is stopping. On [`AdminError::ShutdownTimeout`] the thread is
    /// detached and keeps shutting down on its own.
    pub async fn shutdown(mut self, limit: Duration) -> Result<(), AdminError> {
        self.stop.send_replace(true);
        let (Some(done), Some(thread)) = (self.done.take(), self.thread.take()) else {
            return Ok(());
        };
        // `done` resolves (Ok or Err when the thread died) once the thread is past its last step.
        if tokio::time::timeout(limit, done).await.is_err() {
            return Err(AdminError::ShutdownTimeout);
        }
        // The thread is already returning, so this join is immediate; it runs off the worker anyway.
        match tokio::task::spawn_blocking(move || thread.join()).await {
            Ok(Ok(())) => Ok(()),
            _ => {
                tracing::error!("admin thread ended abnormally");
                Ok(())
            }
        }
    }
}

impl Drop for AdminHandle {
    fn drop(&mut self) {
        // Request shutdown and detach; never wait here.
        self.stop.send_replace(true);
    }
}

/// Shuts a runtime down in the background if it is dropped before it was moved to its thread.
struct RuntimeGuard(Option<tokio::runtime::Runtime>);

impl Drop for RuntimeGuard {
    fn drop(&mut self) {
        if let Some(rt) = self.0.take() {
            rt.shutdown_background();
        }
    }
}

/// Resource limits of the admin server (defaults in [`AdminLimits::default`]):
///
/// - 64 connections: the 65th is closed right after accept. Peers that are neither loopback nor
///   inside an allowed CIDR are closed even earlier, before any HTTP is read.
/// - 16 WebSockets: the 17th gets 503. A connection slot is released when the WebSocket upgrade
///   completes, so up to 64 + 16 sockets can be open (64 plain connections plus 16 WebSockets).
/// - 10 s to send a request head; the same limit applies to an idle keep-alive connection.
/// - 10 s to read a request body of `POST /cmd/<name>` (answered with 408 and the connection is
///   closed); this does not limit how long a command may run.
/// - 10 s without write progress (a client that stops reading its response): the connection is closed.
///   Residual: a peer that drains its response a little at a time (each gap under 10 s) can still
///   hold a connection slot while keep-alive lasts. This is contained by the connection cap and
///   by the allow-list (only loopback and allowed CIDRs reach this point).
/// - WebSockets: ping every 30 s; a client silent for 1 + ceil(10 s / 30 s) = 2 pings is dropped;
///   frames and messages are limited to 4096 bytes.
///
/// HTTP/1.1 only: HTTP/2 is not served, so every limit above applies to every connection.
#[derive(Debug, Clone, Copy)]
pub struct AdminLimits {
    /// Concurrent connections; one more is closed right after accept.
    pub max_connections: usize,
    /// Concurrent WebSockets; one more gets 503.
    pub max_websockets: usize,
    /// Time a peer has to send a complete request head; also bounds idle keep-alive connections.
    pub header_read_timeout: Duration,
    /// Interval of WebSocket pings.
    pub ws_ping_interval: Duration,
    /// Extra time after a ping interval before a silent WebSocket client is dropped.
    pub ws_pong_timeout: Duration,
    /// Largest WebSocket frame and message accepted from a client, in bytes.
    pub ws_max_frame: usize,
    /// Time allowed to read a request body, from the end of the head to the last body byte.
    pub body_timeout: Duration,
    /// A write that makes no progress for this long closes the connection.
    pub write_timeout: Duration,
}

impl Default for AdminLimits {
    fn default() -> Self {
        Self {
            max_connections: 64,
            max_websockets: 16,
            header_read_timeout: Duration::from_secs(10),
            ws_ping_interval: Duration::from_secs(30),
            ws_pong_timeout: Duration::from_secs(10),
            ws_max_frame: 4096,
            body_timeout: Duration::from_secs(10),
            write_timeout: Duration::from_secs(10),
        }
    }
}

/// [`spawn_admin_with_limits`] with the default [`AdminLimits`].
pub fn spawn_admin(
    cfg: AdminConfig,
    registry: CommandRegistry,
    events: broadcast::Sender<AdminEvent>,
    metrics: PrometheusHandle,
    log_tail: Option<Arc<dyn LogTail>>,
) -> Result<AdminHandle, AdminError> {
    spawn_admin_with_limits(
        cfg,
        registry,
        events,
        metrics,
        log_tail,
        AdminLimits::default(),
    )
}

/// Validates the exposure, binds the socket and starts the admin server on its own thread with
/// its own current-thread runtime. Bind errors are returned here. `log_tail` serves
/// `GET /logs/tail` (loopback only); `None` answers it with `"enabled": false`.
pub fn spawn_admin_with_limits(
    cfg: AdminConfig,
    registry: CommandRegistry,
    events: broadcast::Sender<AdminEvent>,
    metrics: PrometheusHandle,
    log_tail: Option<Arc<dyn LogTail>>,
    limits: AdminLimits,
) -> Result<AdminHandle, AdminError> {
    validate_exposure(&cfg)?;
    if let Some(warning) = plain_http_warning(&cfg) {
        tracing::warn!(bind = %cfg.bind, "{warning}");
    }
    start(
        Surface::Admin,
        cfg,
        registry,
        events,
        metrics,
        log_tail,
        limits,
    )
}

/// Starts the read-only listener of the monitoring: `GET /health` and `GET /metrics`, nothing else, and
/// neither without the token. It holds no command, so its token can run none.
///
/// # Errors
/// [`AdminError::UnsafeMetrics`] for an address outside loopback or a blank token; the bind and runtime
/// errors of [`spawn_admin_with_limits`].
pub fn spawn_metrics(
    cfg: MetricsConfig,
    metrics: PrometheusHandle,
) -> Result<AdminHandle, AdminError> {
    let (events, _) = broadcast::channel(1);
    start(
        Surface::Metrics,
        cfg.guarded()?,
        CommandRegistry::new(),
        events,
        metrics,
        None,
        AdminLimits::default(),
    )
}

fn start(
    surface: Surface,
    cfg: AdminConfig,
    registry: CommandRegistry,
    events: broadcast::Sender<AdminEvent>,
    metrics: PrometheusHandle,
    log_tail: Option<Arc<dyn LogTail>>,
    limits: AdminLimits,
) -> Result<AdminHandle, AdminError> {
    let bind = cfg.bind;
    let listener = std::net::TcpListener::bind(bind)
        .map_err(|source| AdminError::Bind { addr: bind, source })?;
    listener
        .set_nonblocking(true)
        .map_err(|source| AdminError::Bind { addr: bind, source })?;
    let local_addr = listener
        .local_addr()
        .map_err(|source| AdminError::Bind { addr: bind, source })?;

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(AdminError::Runtime)?;
    let mut rt_guard = RuntimeGuard(Some(rt));

    let (stop_tx, stop_rx) = watch::channel(false);
    let (done_tx, done_rx) = oneshot::channel();
    let state = Arc::new(AppState {
        surface,
        cfg,
        registry,
        events,
        metrics,
        log_tail,
        shutdown: stop_rx,
        connection_slots: Arc::new(Semaphore::new(limits.max_connections)),
        ws_slots: Arc::new(Semaphore::new(limits.max_websockets)),
        limits,
        started: tokio::time::Instant::now(),
        guard_refusals: LogLimiter::new(),
        filter_refusals: LogLimiter::new(),
        cap_refusals: LogLimiter::new(),
        accept_errors: LogLimiter::new(),
    });

    let thread = std::thread::Builder::new()
        .name(surface.thread_name().to_owned())
        .spawn(move || {
            if let Some(rt) = rt_guard.0.take() {
                rt.block_on(serve(listener, state));
                rt.shutdown_timeout(RUNTIME_TEARDOWN);
            }
            // The handle may be gone already; nobody to tell then.
            let _ = done_tx.send(());
        })
        .map_err(AdminError::Runtime)?;

    match surface {
        Surface::Admin => tracing::info!(addr = %local_addr, "admin API listening"),
        Surface::Metrics => tracing::info!(addr = %local_addr, "metrics listening (read-only)"),
    }
    Ok(AdminHandle {
        local_addr,
        stop: stop_tx,
        done: Some(done_rx),
        thread: Some(thread),
    })
}

async fn serve(listener: std::net::TcpListener, state: Arc<AppState>) {
    let listener = match tokio::net::TcpListener::from_std(listener) {
        Ok(l) => l,
        Err(error) => {
            tracing::error!(%error, "admin listener could not be registered");
            return;
        }
    };
    accept_loop(listener, Arc::clone(&state), |peer| peer).await;
    // The listener is closed now. Give open WebSockets time to send their close frame.
    let deadline = tokio::time::Instant::now() + WS_CLOSE_GRACE;
    while state.ws_slots.available_permits() < state.limits.max_websockets
        && tokio::time::Instant::now() < deadline
    {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// Accepts connections until shutdown. `map_peer` is the identity in production; tests use it to
/// make a loopback client look like a foreign peer, which cannot be produced on one machine.
///
/// Per connection, in this order: peer filter (closed before any HTTP is read), connection cap
/// (closed), then a task with a header-read timeout. HTTP/1.1 only, so every limit applies.
async fn accept_loop(
    listener: tokio::net::TcpListener,
    state: Arc<AppState>,
    map_peer: impl Fn(SocketAddr) -> SocketAddr,
) {
    let app = router(Arc::clone(&state));
    let linger_slots = Arc::new(Semaphore::new(MAX_LINGERING));
    let mut stop = state.shutdown.clone();
    loop {
        let (stream, peer) = tokio::select! {
            accepted = listener.accept() => match accepted {
                Ok(pair) => pair,
                Err(error) => {
                    // Typically file-descriptor exhaustion; back off instead of spinning.
                    if state.accept_errors.should_log(state.now_ms()) {
                        tracing::warn!(%error, "admin accept failed (logged at powers of two)");
                    }
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    continue;
                }
            },
            // Ok: shutdown requested. Err: the handle is gone, which also means stop.
            _ = stopped(&mut stop) => return,
        };
        let peer = map_peer(peer);
        if !accept_allowed(peer.ip(), &state.cfg) {
            if state.filter_refusals.should_log(state.now_ms()) {
                tracing::warn!(peer = %peer.ip(), "admin connection from a peer outside the allow-list closed");
            }
            continue; // dropping the stream closes it
        }
        let Ok(permit) = Arc::clone(&state.connection_slots).try_acquire_owned() else {
            if state.cap_refusals.should_log(state.now_ms()) {
                tracing::warn!(peer = %peer.ip(), "admin connection limit reached, connection closed");
            }
            continue;
        };
        tokio::spawn(serve_connection(
            stream,
            peer,
            app.clone(),
            state.limits,
            permit,
            Arc::clone(&linger_slots),
        ));
    }
}

/// Owns a connection's stream. When hyper drops it, the connection is closed lingeringly: the
/// write half is shut down (FIN, after the response was flushed), then the client's remaining
/// input is read and discarded for a bounded time and size before the socket is dropped.
/// Closing a socket that still has unread input makes the OS send a reset, and a reset can
/// destroy a response the client has not read yet (seen on Windows as `ConnectionAborted`).
/// Lingering sockets do not hold a connection slot; their number is bounded separately by
/// `MAX_LINGERING` (a connection that finds no free linger slot is closed at once).
struct LingerClose<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static> {
    inner: Option<S>,
    linger_slots: Arc<Semaphore>,
}

impl<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static> LingerClose<S> {
    fn new(inner: S, linger_slots: Arc<Semaphore>) -> Self {
        Self {
            inner: Some(inner),
            linger_slots,
        }
    }

    fn stream(&mut self) -> Option<&mut S> {
        self.inner.as_mut()
    }
}

fn closed<T>() -> std::task::Poll<std::io::Result<T>> {
    std::task::Poll::Ready(Err(std::io::ErrorKind::NotConnected.into()))
}

impl<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static> tokio::io::AsyncRead
    for LingerClose<S>
{
    fn poll_read(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        match self.stream() {
            Some(s) => std::pin::Pin::new(s).poll_read(cx, buf),
            None => closed(),
        }
    }
}

impl<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static> tokio::io::AsyncWrite
    for LingerClose<S>
{
    fn poll_write(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &[u8],
    ) -> std::task::Poll<std::io::Result<usize>> {
        match self.stream() {
            Some(s) => std::pin::Pin::new(s).poll_write(cx, buf),
            None => closed(),
        }
    }

    fn poll_write_vectored(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        bufs: &[std::io::IoSlice<'_>],
    ) -> std::task::Poll<std::io::Result<usize>> {
        match self.stream() {
            Some(s) => std::pin::Pin::new(s).poll_write_vectored(cx, bufs),
            None => closed(),
        }
    }

    fn is_write_vectored(&self) -> bool {
        self.inner.as_ref().is_some_and(|s| s.is_write_vectored())
    }

    fn poll_flush(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        match self.stream() {
            Some(s) => std::pin::Pin::new(s).poll_flush(cx),
            None => closed(),
        }
    }

    fn poll_shutdown(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        match self.stream() {
            Some(s) => std::pin::Pin::new(s).poll_shutdown(cx),
            None => closed(),
        }
    }
}

impl<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static> Drop
    for LingerClose<S>
{
    fn drop(&mut self) {
        let Some(stream) = self.inner.take() else {
            return;
        };
        let Ok(permit) = Arc::clone(&self.linger_slots).try_acquire_owned() else {
            return; // too many lingering sockets: plain close
        };
        // Without a runtime (teardown) the stream is simply closed.
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(linger_close(stream, permit));
        }
    }
}

/// Shuts the write half down, then discards the client's remaining input until it closes, the
/// byte cap is reached or `LINGER_TIMEOUT` passes. Errors end the lingering; they are expected.
async fn linger_close<S>(mut stream: S, _permit: OwnedSemaphorePermit)
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let drain = async {
        let _ = stream.shutdown().await;
        let mut scratch = [0u8; LINGER_READ_CHUNK];
        let mut discarded = 0usize;
        while discarded < LINGER_MAX_BYTES {
            match stream.read(&mut scratch).await {
                Ok(0) | Err(_) => break,
                Ok(n) => discarded = discarded.saturating_add(n),
            }
        }
    };
    let _ = tokio::time::timeout(LINGER_TIMEOUT, drain).await;
}

async fn serve_connection<S>(
    stream: S,
    peer: SocketAddr,
    app: Router,
    limits: AdminLimits,
    permit: OwnedSemaphorePermit,
    linger_slots: Arc<Semaphore>,
) where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
{
    let _permit = permit; // released on every exit path, including panic and cancellation
    let app = app.layer(Extension(axum::extract::ConnectInfo(peer)));
    let mut builder = auto::Builder::new(TokioExecutor::new());
    builder
        .http1()
        .timer(TokioTimer::new())
        // Also bounds how long an idle keep-alive connection waits for its next request.
        .header_read_timeout(limits.header_read_timeout);
    let builder = builder.http1_only();
    let result = builder
        .serve_connection_with_upgrades(
            TokioIo::new(LingerClose::new(
                WriteTimeout::new(stream, limits.write_timeout),
                linger_slots,
            )),
            TowerToHyperService::new(app),
        )
        .await;
    if let Err(error) = result {
        tracing::debug!(%error, "admin connection ended with an error");
    }
}

fn router(state: Arc<AppState>) -> Router {
    let readable = Router::new()
        .route("/health", get(health))
        .route("/metrics", get(metrics_text));
    let routes = match state.surface {
        Surface::Metrics => readable,
        Surface::Admin => readable
            .route("/sessions", get(sessions_view))
            .route("/world/instances", get(instances_view))
            .route("/game-servers", get(game_servers_view))
            .route("/cmd/players", get(players_view))
            .route("/logs/tail", get(logs_tail))
            .route("/events", get(events_ws))
            .route("/cmd/{name}", post(run_command)),
    };
    routes
        .layer(middleware::from_fn_with_state(Arc::clone(&state), guard))
        .with_state(state)
}

/// Runs before every route, the fallback included.
async fn guard(
    State(state): State<Arc<AppState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    request: Request,
    next: Next,
) -> Response {
    let check = match state.surface {
        Surface::Admin => check_request,
        Surface::Metrics => check_metrics_request,
    };
    match check(
        peer.ip(),
        request.headers(),
        request.uri().authority().map(|a| a.as_str()),
        &state.cfg,
    ) {
        Ok(()) => next.run(request).await,
        Err(denial) => {
            if state.guard_refusals.should_log(state.now_ms()) {
                tracing::warn!(peer = %peer.ip(), reason = denial.message(), "admin request refused (logged at powers of two)");
            }
            (denial.status(), Json(json!({ "error": denial.message() }))).into_response()
        }
    }
}

async fn health() -> Json<Value> {
    Json(json!({ "status": "ok" }))
}

async fn metrics_text(State(state): State<Arc<AppState>>) -> Response {
    (
        [(header::CONTENT_TYPE, "text/plain; version=0.0.4")],
        without_ended_instances(state.metrics.render()),
    )
        .into_response()
}

/// `GET /sessions`: the [`View::Sessions`] source, `[]` without one.
async fn sessions_view(State(state): State<Arc<AppState>>) -> Response {
    outcome_response(state.registry.run_view(View::Sessions).await)
}

/// `GET /world/instances`: the [`View::WorldInstances`] source, `[]` without one.
async fn instances_view(State(state): State<Arc<AppState>>) -> Response {
    outcome_response(state.registry.run_view(View::WorldInstances).await)
}

/// `GET /game-servers`: the [`View::GameServers`] source, `[]` without one.
async fn game_servers_view(State(state): State<Arc<AppState>>) -> Response {
    outcome_response(state.registry.run_view(View::GameServers).await)
}

/// `GET /cmd/players`: the [`View::Players`] source (the GM command `players`, Phase 2 Task 29),
/// `[]` without one.
async fn players_view(State(state): State<Arc<AppState>>) -> Response {
    outcome_response(state.registry.run_view(View::Players).await)
}

/// `GET /logs/tail?n=` (rules in [`crate::logs`]). A non-numeric `n` is rejected with 400 by the
/// query extractor.
async fn logs_tail(
    State(state): State<Arc<AppState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Query(query): Query<TailQuery>,
) -> Response {
    tail_response(peer.ip(), &query, state.log_tail.as_deref())
}

#[derive(Deserialize)]
struct CommandBody {
    #[serde(default)]
    args: Vec<String>,
}

/// `POST /cmd/<name>`; the body must be JSON (`Content-Type: application/json`, else 415) of at
/// most `MAX_BODY_BYTES` (413). Reading the body is bounded by `AdminLimits::body_timeout`
/// (default 10 s, answered with `408` and `Connection: close`); this is separate from the command
/// timeout, so a slow handler is never cut by it. Outcome mapping is on [`CommandOutcome`].
async fn run_command(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    request: Request,
) -> Response {
    let (parts, body) = request.into_parts();
    if !is_json(&parts.headers) {
        return error_response(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "expected application/json",
        );
    }
    let declared = parts
        .headers
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<usize>().ok());
    if declared.is_some_and(|n| n > MAX_BODY_BYTES) {
        return error_response(StatusCode::PAYLOAD_TOO_LARGE, "body too large");
    }
    let bytes = match tokio::time::timeout(
        state.limits.body_timeout,
        read_limited(body, MAX_BODY_BYTES),
    )
    .await
    {
        Ok(Ok(bytes)) => bytes,
        Ok(Err(BodyError::TooLarge)) => {
            return error_response(StatusCode::PAYLOAD_TOO_LARGE, "body too large");
        }
        Ok(Err(BodyError::Unreadable)) => {
            return error_response(StatusCode::BAD_REQUEST, "unreadable body");
        }
        Err(_elapsed) => {
            return (
                StatusCode::REQUEST_TIMEOUT,
                [(header::CONNECTION, "close")],
                Json(json!({ "error": "request body timed out" })),
            )
                .into_response();
        }
    };
    // Must be a JSON object `{"args":[...]}`; a bare array would otherwise deserialize as an
    // empty struct.
    let body = match serde_json::from_slice::<Value>(&bytes) {
        Ok(value @ Value::Object(_)) => serde_json::from_value::<CommandBody>(value),
        _ => return error_response(StatusCode::BAD_REQUEST, "invalid json"),
    };
    let Ok(body) = body else {
        return error_response(StatusCode::BAD_REQUEST, "invalid json");
    };
    outcome_response(state.registry.run(&name, body.args).await)
}

/// The HTTP answer of a command or view outcome (table on [`CommandOutcome`]).
fn outcome_response(outcome: CommandOutcome) -> Response {
    match outcome {
        CommandOutcome::Ok(value) => Json(value).into_response(),
        CommandOutcome::Failed(message) => {
            error_response(StatusCode::UNPROCESSABLE_ENTITY, &message)
        }
        CommandOutcome::Panicked => {
            error_response(StatusCode::INTERNAL_SERVER_ERROR, "command panicked")
        }
        CommandOutcome::TimedOut => error_response(
            StatusCode::GATEWAY_TIMEOUT,
            "command timed out; it may have been carried out, check before you repeat it",
        ),
        CommandOutcome::Unknown => error_response(StatusCode::NOT_FOUND, "unknown command"),
    }
}

enum BodyError {
    TooLarge,
    Unreadable,
}

/// Reads a body of at most `limit` bytes, counting as it goes, so a chunked body without
/// Content-Length is cut off at the limit (413) as well.
async fn read_limited(body: axum::body::Body, limit: usize) -> Result<Vec<u8>, BodyError> {
    let mut stream = body.into_data_stream();
    let mut out = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| BodyError::Unreadable)?;
        if out.len().saturating_add(chunk.len()) > limit {
            return Err(BodyError::TooLarge);
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

fn is_json(headers: &axum::http::HeaderMap) -> bool {
    headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|v| {
            v.split(';')
                .next()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase()
        })
        .is_some_and(|m| m == "application/json" || m.ends_with("+json"))
}

fn error_response(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

async fn events_ws(State(state): State<Arc<AppState>>, upgrade: WebSocketUpgrade) -> Response {
    let Ok(permit) = Arc::clone(&state.ws_slots).try_acquire_owned() else {
        return error_response(StatusCode::SERVICE_UNAVAILABLE, "too many websockets");
    };
    // Subscribe before the upgrade completes, so no event sent after the handshake is missed.
    let rx = state.events.subscribe();
    let shutdown = state.shutdown.clone();
    let timing = WsTiming {
        ping_interval: state.limits.ws_ping_interval,
        pong_timeout: state.limits.ws_pong_timeout,
    };
    upgrade
        .max_frame_size(state.limits.ws_max_frame)
        .max_message_size(state.limits.ws_max_frame)
        .on_upgrade(move |socket| async move {
            let _permit = permit; // released when the socket task ends, panics or is cancelled
            let (sink, incoming) = socket.split();
            pump_events(rx, sink, incoming, shutdown, timing).await;
        })
}

/// WebSocket liveness timing.
#[derive(Clone, Copy)]
struct WsTiming {
    ping_interval: Duration,
    pong_timeout: Duration,
}

/// Why a send did not complete.
enum SendStop {
    Shutdown,
    Failed,
}

async fn send_or_stop<S>(
    sink: &mut S,
    message: Message,
    shutdown: &mut watch::Receiver<bool>,
) -> Result<(), SendStop>
where
    S: Sink<Message> + Unpin,
{
    tokio::select! {
        sent = tokio::time::timeout(WS_SEND_TIMEOUT, sink.send(message)) => match sent {
            Ok(Ok(())) => Ok(()),
            // A closed sink or a client that cannot keep up for WS_SEND_TIMEOUT.
            _ => Err(SendStop::Failed),
        },
        _ = stopped(shutdown) => Err(SendStop::Shutdown),
    }
}

/// Forwards broadcast events to one WebSocket client as JSON text frames.
///
/// Slow clients: the broadcast buffer is bounded and the sender never waits, so a slow client
/// cannot block the game. When this client falls behind the buffer, it receives
/// `{"kind":"lagged","missed":N}` (N = events lost) and then continues with the newest events.
/// A client that cannot accept a single frame for `WS_SEND_TIMEOUT` is disconnected.
///
/// Liveness: a ping goes out every `ping_interval`; any frame from the client counts as a sign of
/// life. A client silent for more than `1 + ceil(pong_timeout / ping_interval)` pings is dropped.
async fn pump_events<S, I, E>(
    mut rx: broadcast::Receiver<AdminEvent>,
    mut sink: S,
    mut incoming: I,
    mut shutdown: watch::Receiver<bool>,
    timing: WsTiming,
) where
    S: Sink<Message> + Unpin,
    I: Stream<Item = Result<Message, E>> + Unpin,
{
    let mut ping = tokio::time::interval(timing.ping_interval.max(Duration::from_millis(1)));
    ping.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    ping.tick().await; // the first tick is immediate
    let allowed_silent_pings = 1u128
        + timing
            .pong_timeout
            .as_nanos()
            .div_ceil(timing.ping_interval.as_nanos().max(1));
    let mut silent_pings: u128 = 0;
    loop {
        let text = tokio::select! {
            _ = stopped(&mut shutdown) => {
                // Best effort; the runtime teardown ends whatever does not finish.
                let _ = tokio::time::timeout(Duration::from_millis(200), sink.send(Message::Close(None))).await;
                return;
            }
            frame = incoming.next() => match frame {
                // Client messages carry no commands (those go through POST); ignore, stop on close.
                Some(Ok(Message::Close(_)) | Err(_)) | None => return,
                Some(Ok(_)) => {
                    silent_pings = 0;
                    continue;
                }
            },
            _ = ping.tick() => {
                silent_pings += 1;
                if silent_pings > allowed_silent_pings {
                    return;
                }
                if send_or_stop(&mut sink, Message::Ping(Vec::new().into()), &mut shutdown).await.is_err() {
                    return;
                }
                continue;
            },
            event = rx.recv() => match event {
                Ok(event) => match serde_json::to_string(&event) {
                    Ok(text) => text,
                    Err(error) => {
                        tracing::error!(%error, "admin event could not be serialized");
                        continue;
                    }
                },
                Err(broadcast::error::RecvError::Lagged(missed)) => {
                    json!({ "kind": "lagged", "missed": missed }).to_string()
                }
                Err(broadcast::error::RecvError::Closed) => return,
            },
        };
        if send_or_stop(&mut sink, Message::Text(text.into()), &mut shutdown)
            .await
            .is_err()
        {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::stream;
    use std::sync::Mutex;
    use tokio::sync::Notify;

    fn event(n: u64) -> AdminEvent {
        AdminEvent {
            kind: "t".to_owned(),
            data: json!(n),
        }
    }

    /// A sink that records texts and holds back every send until `gate` is notified.
    fn gated_sink(
        gate: Arc<Notify>,
        out: Arc<Mutex<Vec<String>>>,
    ) -> impl Sink<Message, Error = ()> + Unpin {
        Box::pin(futures::sink::unfold((), move |(), message: Message| {
            let gate = Arc::clone(&gate);
            let out = Arc::clone(&out);
            async move {
                gate.notified().await;
                if let Message::Text(text) = message {
                    out.lock().map_err(|_| ())?.push(text.as_str().to_owned());
                }
                Ok(())
            }
        }))
    }

    #[test]
    fn log_limiter_logs_at_powers_of_two_and_starts_over_after_a_quiet_period() {
        let l = LogLimiter::new();
        let logged: Vec<u64> = (1..=9u64).filter(|i| l.should_log(*i)).collect();
        assert_eq!(logged, vec![1, 2, 4, 8]);
        // Quiet for a minute: the next event is logged again.
        let later = 9 + LOG_QUIET_RESET_MS;
        assert!(l.should_log(later));
        assert!(l.should_log(later + 1)); // 2nd after the reset
        assert!(!l.should_log(later + 2)); // 3rd
        // A steady trickle below the quiet period never resets.
        let t = LogLimiter::new();
        let mut now = 0;
        let mut count = 0;
        for _ in 0..100 {
            now += LOG_QUIET_RESET_MS - 1;
            count += u32::from(t.should_log(now));
        }
        assert_eq!(count, 7); // 1, 2, 4, 8, 16, 32, 64
    }

    #[tokio::test]
    async fn lagging_client_is_told_how_many_events_it_missed_and_continues() {
        let (tx, rx) = broadcast::channel(2);
        let (stop_tx, stop_rx) = watch::channel(false);
        let gate = Arc::new(Notify::new());
        let out = Arc::new(Mutex::new(Vec::new()));
        let sink = gated_sink(Arc::clone(&gate), Arc::clone(&out));
        let pump = tokio::spawn(pump_events(
            rx,
            sink,
            stream::pending::<Result<Message, ()>>(),
            stop_rx,
            WsTiming {
                ping_interval: Duration::from_secs(60),
                pong_timeout: Duration::from_secs(60),
            },
        ));

        // The pump takes event 0 and blocks in the gated send; the sender never blocks.
        tx.send(event(0)).unwrap();
        tokio::time::sleep(Duration::from_millis(50)).await;
        for n in 1..=10 {
            tx.send(event(n)).unwrap();
        }
        // Capacity 2: events 9 and 10 remain, 1..=8 are lost.
        for _ in 0..4 {
            gate.notify_one();
            tokio::task::yield_now().await;
        }
        let _ = tokio::time::timeout(Duration::from_secs(2), async {
            while out.lock().unwrap().len() < 4 {
                gate.notify_one();
                tokio::task::yield_now().await;
            }
        })
        .await;
        stop_tx.send_replace(true);
        let _ = tokio::time::timeout(Duration::from_secs(2), pump).await;

        let got = out.lock().unwrap().clone();
        assert_eq!(got.len(), 4, "{got:?}");
        assert_eq!(got[0], r#"{"kind":"t","data":0}"#);
        assert_eq!(got[1], r#"{"kind":"lagged","missed":8}"#);
        assert_eq!(got[2], r#"{"kind":"t","data":9}"#);
        assert_eq!(got[3], r#"{"kind":"t","data":10}"#);
    }

    // ---- accept filter wiring ----

    fn foreign_state(cidrs: &[&str]) -> Arc<AppState> {
        // Keep the sender alive for the whole test process: a dropped sender would count as stop.
        let (stop_tx, stop_rx) = watch::channel(false);
        std::mem::forget(stop_tx);
        let limits = AdminLimits::default();
        Arc::new(AppState {
            surface: Surface::Admin,
            cfg: AdminConfig {
                bind: "0.0.0.0:0".parse().unwrap(),
                token: Some("tok".to_owned()),
                allowed_cidrs: cidrs.iter().map(|c| c.parse().unwrap()).collect(),
                loopback_without_token: false,
            },
            registry: CommandRegistry::new(),
            events: broadcast::channel(4).0,
            metrics: metrics_exporter_prometheus::PrometheusBuilder::new()
                .build_recorder()
                .handle(),
            log_tail: None,
            shutdown: stop_rx,
            connection_slots: Arc::new(Semaphore::new(limits.max_connections)),
            ws_slots: Arc::new(Semaphore::new(limits.max_websockets)),
            limits,
            started: tokio::time::Instant::now(),
            guard_refusals: LogLimiter::new(),
            filter_refusals: LogLimiter::new(),
            cap_refusals: LogLimiter::new(),
            accept_errors: LogLimiter::new(),
        })
    }

    /// Serves with every client appearing as 203.0.113.9, and returns the loopback address.
    async fn serve_as_foreign(state: Arc<AppState>) -> (SocketAddr, tokio::task::JoinHandle<()>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let task = tokio::spawn(accept_loop(listener, state, |_| {
            "203.0.113.9:4000".parse().unwrap()
        }));
        (addr, task)
    }

    async fn exchange(addr: SocketAddr, request: &str) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
        let _ = s.write_all(request.as_bytes()).await;
        let mut buf = vec![0u8; 2048];
        let n = tokio::time::timeout(Duration::from_secs(2), s.read(&mut buf))
            .await
            .unwrap_or(Ok(usize::MAX))
            .unwrap_or(0);
        if n == usize::MAX {
            return "<timeout>".to_owned();
        }
        String::from_utf8_lossy(&buf[..n]).into_owned()
    }

    #[tokio::test]
    async fn peer_outside_the_allow_list_is_closed_before_any_http() {
        let (addr, task) = serve_as_foreign(foreign_state(&["10.0.0.0/8"])).await;
        // Closed without a single response byte, even for a valid request with the token.
        let reply = exchange(
            addr,
            "GET /health HTTP/1.1
Host: x
Authorization: Bearer tok

",
        )
        .await;
        assert_eq!(reply, "");
        task.abort();
    }

    #[tokio::test]
    async fn peer_inside_the_allow_list_reaches_the_request_guard() {
        let (addr, task) = serve_as_foreign(foreign_state(&["203.0.113.0/24"])).await;
        let no_token = exchange(
            addr,
            "GET /health HTTP/1.1
Host: x

",
        )
        .await;
        assert!(no_token.starts_with("HTTP/1.1 401"), "{no_token}");
        let with_token = exchange(
            addr,
            "GET /health HTTP/1.1
Host: x
Authorization: Bearer tok

",
        )
        .await;
        assert!(with_token.starts_with("HTTP/1.1 200"), "{with_token}");
        task.abort();
    }

    #[tokio::test]
    async fn log_tail_refuses_a_peer_inside_the_allow_list_even_with_the_token() {
        let (addr, task) = serve_as_foreign(foreign_state(&["203.0.113.0/24"])).await;
        let reply = exchange(
            addr,
            "GET /logs/tail?n=5 HTTP/1.1
Host: x
Authorization: Bearer tok

",
        )
        .await;
        assert!(reply.starts_with("HTTP/1.1 403"), "{reply}");
        // Vacuum guard: the same peer and token reach /health.
        let health = exchange(
            addr,
            "GET /health HTTP/1.1
Host: x
Authorization: Bearer tok

",
        )
        .await;
        assert!(health.starts_with("HTTP/1.1 200"), "{health}");
        task.abort();
    }

    // ---- write stall ----

    #[tokio::test]
    async fn connection_with_a_client_that_never_reads_ends_and_releases_its_permit() {
        use tokio::io::AsyncWriteExt;
        let state = foreign_state(&[]);
        // About 200 KB of /metrics: far more than the 1 KB pipe below holds.
        let recorder = metrics_exporter_prometheus::PrometheusBuilder::new().build_recorder();
        let handle = recorder.handle();
        metrics::with_local_recorder(&recorder, || {
            metrics::gauge!("ro_pad", "k" => "x".repeat(200_000)).set(1.0);
        });
        let state = Arc::new(AppState {
            metrics: handle,
            ..Arc::try_unwrap(state).unwrap_or_else(|_| unreachable!())
        });
        let permit = Arc::clone(&state.connection_slots)
            .try_acquire_owned()
            .unwrap();
        assert_eq!(
            state.connection_slots.available_permits(),
            state.limits.max_connections - 1
        );
        let (server_side, mut client) = tokio::io::duplex(1024);
        let limits = AdminLimits {
            header_read_timeout: Duration::from_secs(30),
            write_timeout: Duration::from_millis(300),
            ..AdminLimits::default()
        };
        let conn = tokio::spawn(serve_connection(
            server_side,
            "127.0.0.1:4000".parse().unwrap(),
            router(Arc::clone(&state)),
            limits,
            permit,
            Arc::new(Semaphore::new(MAX_LINGERING)),
        ));
        client
            .write_all(
                b"GET /metrics HTTP/1.1
Host: 127.0.0.1
Authorization: Bearer tok

",
            )
            .await
            .unwrap();
        tokio::time::timeout(Duration::from_secs(10), conn)
            .await
            .expect("connection of a non-reading client did not end")
            .unwrap();
        assert_eq!(
            state.connection_slots.available_permits(),
            state.limits.max_connections
        );
    }

    // ---- lingering close bounds (paused time, in-memory streams) ----

    use tokio::io::AsyncWriteExt;

    /// Drops a `LingerClose` around `server_side` with `linger_slots` and returns the semaphore.
    fn drop_lingering(server_side: tokio::io::DuplexStream, linger_slots: &Arc<Semaphore>) {
        drop(LingerClose::new(server_side, Arc::clone(linger_slots)));
    }

    #[tokio::test(start_paused = true)]
    async fn close_without_a_free_linger_slot_is_immediate() {
        let (server_side, mut client) = tokio::io::duplex(1024);
        let slots = Arc::new(Semaphore::new(0));
        drop_lingering(server_side, &slots);
        // A plain close: the peer's write fails at once instead of being drained.
        assert!(client.write_all(b"late input").await.is_err());
        assert_eq!(slots.available_permits(), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn lingering_ends_when_the_drain_byte_cap_is_reached() {
        let (server_side, mut client) = tokio::io::duplex(64 * 1024);
        let slots = Arc::new(Semaphore::new(1));
        let start = tokio::time::Instant::now();
        drop_lingering(server_side, &slots);
        assert_eq!(slots.available_permits(), 0, "the linger slot is taken");
        // Send twice the cap; the server must stop reading and release the slot.
        let chunk = vec![0u8; LINGER_READ_CHUNK];
        let mut sent = 0usize;
        while sent < 2 * LINGER_MAX_BYTES {
            if client.write_all(&chunk).await.is_err() {
                break;
            }
            sent += chunk.len();
        }
        let _slot = slots.acquire().await.unwrap();
        assert!(
            start.elapsed() < LINGER_TIMEOUT,
            "the byte cap, not the timeout, ended the lingering"
        );
        assert!(
            sent < 2 * LINGER_MAX_BYTES,
            "the peer was cut off at the cap"
        );
        drop(client);
    }

    #[tokio::test(start_paused = true)]
    async fn lingering_ends_at_the_timeout_and_frees_the_slot() {
        let (server_side, client) = tokio::io::duplex(1024);
        let slots = Arc::new(Semaphore::new(1));
        let start = tokio::time::Instant::now();
        drop_lingering(server_side, &slots);
        // A silent client that stays connected holds the slot until just before the timeout.
        tokio::time::sleep(LINGER_TIMEOUT - Duration::from_millis(1)).await;
        assert_eq!(slots.available_permits(), 0);
        let _slot = slots.acquire().await.unwrap();
        assert!(start.elapsed() >= LINGER_TIMEOUT);
        assert!(start.elapsed() < LINGER_TIMEOUT + Duration::from_millis(100));
        drop(client);
    }
}

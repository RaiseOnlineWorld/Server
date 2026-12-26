//! The zone TCP endpoint: one listener on the endpoint's TCP port (ZonePort + `tcp.port_offset`).
//!
//! Per connection (one task each):
//! 1. the cipher handshake (`TcpConn::accept`: c2s 0x79, s2c 0x78 nonce frame), bounded by
//!    `tcp_handshake_timeout_ms`;
//! 2. the first message, bounded by the same timeout, must be c2s 0x01 (catalog
//!    `tcp/opcodes/login.toml#0x01`) with `LoginType` = `tcp.login.first_login_type` (after the
//!    character selection) or `tcp.teleport_token.login_type` (after a zone transfer, Phase 2
//!    Task 27); anything else is a violation and closes the connection;
//! 3. `SessionKey` and `MyCharacterId` (and, after a transfer, `TeleportHash`) are resolved with
//!    World at this endpoint; `MyUserId` and, after the selection, `MyAccountName` must name the
//!    credential's account, which World checks before it does anything (K94 P6). A refused login is
//!    answered with s2c 0x01 `tcp.login.result_refused` and `tcp.login.refusal_rejected`, then closed; a transfer's login
//!    that comes while the old zone still holds the player gets `tcp.login.refusal_teleport_wait`
//!    instead, and the client logs in again with the same hash;
//! 4. the admission goes to the instance as [`InstanceInput::PlayerJoin`] with the connection's
//!    [`TcpSender`]; the task then decodes every further message into [`InstanceInput::Tcp`]
//!    and, when the connection ends, reports [`InstanceInput::PlayerLeave`] (`Disconnected`).
//!
//! An admission that never reaches the instance (it has ended) is dropped here, and its guard reports `SaveCommitted::NotLoaded` to World, so it never leaks.
//!
//! Inputs to the instance are sent with `send().await` outside any tick: a full inbound queue makes
//! this connection's reader wait (TCP flow control), it never drops a reliable command (spec 10).
//!
//! **Limits per client address (Phase 8 Task 4, `source_gate.rs`).** Before the handshake the listener
//! asks whether the address opened too many connections in the last ten seconds and whether it already
//! holds its share of the places; a refused connection is closed at once, like one over
//! `tcp_max_connections`.

mod connection;
mod login;

use super::counted_stream::CountedStream;
use super::metrics::TcpMetrics;
use super::source_gate::{SourceRate, SourceShares};
use super::{EndpointError, EndpointLimits, ZoneEndpointConfig};
use crate::violation::ViolationCounters;
use crate::violation_log::{VIOLATION_LOG_INTERVAL, ViolationLog};
use crate::world::{EndpointId, WorldHandle};
use rand::CryptoRng;
use ro_net_tcp::{Framing, TcpConn};
use ro_protocol::tcp::LoginResult;
use ro_protocol::text::AnsiString;
use ro_protocol::wire_dump::WireDump;
use ro_protocol::{TcpMessage, constants, facts};
use ro_util::Clock;
use ro_util::source_limit::Sources;
use ro_util::source_places::{NoPlaceReason, RepeatedLines, SourcePlaces};
use std::io;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::TcpListener;
use tracing::Instrument;

use connection::Connection;

/// Framing of s2c 0x01 (K94 P3).
const LOGIN_RESULT_FRAMING: Framing = Framing::from_fact(constants::TCP_FRAME_TYPE_LOGIN_RESULT);
/// `result_code` of a refused login.
const RESULT_REFUSED: u8 = super::fact_u8(facts::TCP_LOGIN_RESULT_REFUSED);
/// After a failed accept that is not about one connection (for example no file descriptors), the
/// listener waits this long before it accepts again, instead of spinning.
const ACCEPT_ERROR_BACKOFF: Duration = Duration::from_millis(100);

/// What the TCP endpoint needs from outside (R-ARCH-8).
pub struct TcpEndpointDeps {
    /// Cipher key and connection limits of the server.
    pub conn: TcpConn,
    /// Source of the connection nonces.
    pub rng: Box<dyn CryptoRng + Send>,
    /// The clock the log rate limits are measured with.
    pub clock: Arc<dyn Clock>,
    /// The development wire log (plan Task 41): every c2s message of a logged-in connection whose
    /// matrix record is not `implemented`, and every c2s frame of it that is refused because it
    /// does not decode (G-Q-63). [`WireDump::off`] in production.
    pub wire: WireDump,
}

/// A bound zone TCP listener.
pub struct TcpEndpoint {
    listener: TcpListener,
    sources: Sources,
    shared: Arc<Shared>,
}

impl std::fmt::Debug for TcpEndpoint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TcpEndpoint")
            .field("endpoint", &self.shared.endpoint)
            .field("listener", &self.listener)
            .finish_non_exhaustive()
    }
}

/// What every connection task of an endpoint shares.
struct Shared {
    endpoint: EndpointId,
    limits: EndpointLimits,
    metrics: TcpMetrics,
    violations: ViolationCounters,
    /// One place per open connection (`tcp_max_connections`), with a share per client address.
    places: Arc<SourcePlaces>,
    /// The log of the violations of connections that have not logged in, together: a stranger may open
    /// many. Locked for one line, never across an `await`.
    strangers: Mutex<ViolationLog>,
    /// The lines about refusals a stranger can repeat.
    lines: RepeatedLines,
}

impl TcpEndpoint {
    /// Binds the listener of `cfg` and registers the endpoint's metrics. Must be called inside a
    /// tokio runtime.
    ///
    /// # Errors
    /// [`EndpointError`] when the TCP port is out of range or cannot be bound.
    pub fn bind(cfg: &ZoneEndpointConfig) -> Result<Self, EndpointError> {
        let addr = cfg.tcp_bind_addr()?;
        let bind_error = |source| EndpointError::Bind { addr, source };
        let std_listener = std::net::TcpListener::bind(addr).map_err(bind_error)?;
        std_listener.set_nonblocking(true).map_err(bind_error)?;
        let listener = TcpListener::from_std(std_listener).map_err(bind_error)?;
        let limits = &cfg.limits;
        let shares = SourceShares::for_players(limits.players_per_address);
        Ok(Self {
            listener,
            sources: cfg.sources.clone(),
            shared: Arc::new(Shared {
                endpoint: cfg.endpoint,
                limits: cfg.limits,
                metrics: TcpMetrics::register(cfg.endpoint),
                violations: ViolationCounters::register(),
                places: SourcePlaces::new(
                    shares.tcp_connections(limits.tcp_max_connections.get()),
                    cfg.sources.clone(),
                    VIOLATION_LOG_INTERVAL,
                ),
                strangers: Mutex::default(),
                lines: RepeatedLines::new(VIOLATION_LOG_INTERVAL),
            }),
        })
    }

    /// The bound address.
    ///
    /// # Errors
    /// What the system reports.
    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.listener.local_addr()
    }

    /// Accepts connections until the task is cancelled; each runs in its own task.
    pub async fn run(self, world: WorldHandle, mut deps: TcpEndpointDeps) {
        tracing::info!(
            endpoint_id = self.shared.endpoint.0,
            "zone tcp endpoint started"
        );
        let mut new_connections = SourceRate::new(
            SourceShares::for_players(self.shared.limits.players_per_address).new_connections(),
            self.sources.clone(),
            deps.clock.now(),
            self.shared.metrics.source_new.clone(),
        );
        loop {
            match self.listener.accept().await {
                Ok((stream, peer)) => {
                    // Over a limit the stream is dropped (closed) before any handshake.
                    let now = deps.clock.now();
                    if !new_connections.admit(peer.ip(), now) {
                        tracing::debug!(%peer, "too many new connections of the address; closed");
                        continue;
                    }
                    let place = match self.shared.places.enter(peer.ip(), now) {
                        Ok(place) => place,
                        Err(no_place) => {
                            let (counter, reason) = match no_place.reason {
                                NoPlaceReason::Full => {
                                    (&self.shared.metrics.over_limit, "the endpoint is full")
                                }
                                NoPlaceReason::Source => (
                                    &self.shared.metrics.source_connections,
                                    "the address holds its share",
                                ),
                            };
                            counter.increment(1);
                            if let Some(repeats) = no_place.log {
                                tracing::warn!(%peer, reason, repeats, "zone tcp connection closed at accept");
                            }
                            continue;
                        }
                    };
                    // Small frames, latency matters: no Nagle delay.
                    if let Err(error) = stream.set_nodelay(true) {
                        tracing::debug!(%peer, %error, "nodelay not set");
                    }
                    let stream = CountedStream::new(stream, self.shared.metrics.net.clone());
                    let accept = deps.conn.accept(stream, &mut deps.rng);
                    let span = tracing::info_span!(
                        "zone_tcp",
                        endpoint_id = self.shared.endpoint.0,
                        %peer
                    );
                    let connection = Connection {
                        shared: Arc::clone(&self.shared),
                        world: world.clone(),
                        clock: Arc::clone(&deps.clock),
                        wire: deps.wire.clone(),
                        peer: peer.ip().to_canonical(),
                    };
                    tokio::spawn(
                        async move {
                            connection.serve(accept).await;
                            drop(place);
                        }
                        .instrument(span),
                    );
                }
                Err(error) => {
                    // A reset or aborted connection concerns that connection only.
                    let transient = matches!(
                        error.kind(),
                        io::ErrorKind::ConnectionReset | io::ErrorKind::ConnectionAborted
                    );
                    if let Some(repeats) = self.shared.lines.due("accept", deps.clock.now()) {
                        tracing::warn!(%error, repeats, "accept failed");
                    }
                    if !transient {
                        tokio::time::sleep(ACCEPT_ERROR_BACKOFF).await;
                    }
                }
            }
        }
    }
}

/// Binds the TCP endpoint of `cfg` and runs it (see [`TcpEndpoint`]).
///
/// # Errors
/// [`EndpointError`] when the listener cannot be bound; afterwards it runs until cancelled.
pub async fn run_tcp_endpoint(
    cfg: &ZoneEndpointConfig,
    world: WorldHandle,
    deps: TcpEndpointDeps,
) -> Result<(), EndpointError> {
    TcpEndpoint::bind(cfg)?.run(world, deps).await;
    Ok(())
}

/// s2c 0x01 refused with the refusal reason `tcp.login.refusal_rejected`: the answer to a zone
/// login this server does not take (here, and in the instance when it cannot take an admitted
/// login, `zone::tcp_session`).
pub(crate) fn login_refused() -> TcpMessage {
    refusal(facts::TCP_LOGIN_REFUSAL_REJECTED)
}

/// s2c 0x01 refused with the reason `tcp.login.refusal_teleport_wait` (Phase 2 Task 27): a
/// transfer's login that came while the old zone still holds the player. The client logs in again
/// with the same TeleportHash (`ReLogin=1`).
pub(crate) fn login_teleport_wait() -> TcpMessage {
    refusal(facts::TCP_LOGIN_REFUSAL_TELEPORT_WAIT)
}

fn refusal(reason: &str) -> TcpMessage {
    TcpMessage::LoginResult(LoginResult {
        result_code: RESULT_REFUSED,
        session_guid: AnsiString::from_bytes(reason.as_bytes().to_vec()),
    })
}

//! The zone UDP endpoint: one socket on the ZonePort, shared by every client and every instance
//! the endpoint serves (spec 8 "Network routing").
//!
//! One task owns the socket and the link table; nothing else touches them (R-ARCH-3). It waits on
//! four things: a datagram, an outbound datagram of an instance, a World answer, and the poll
//! timer.
//!
//! - A datagram from an address without link goes to the [`StatelessHandshake`] (K107: also a
//!   non-handshake datagram, which gets a rate-limited RestartHandshake; only an address whose link
//!   closed within `udp_recently_closed_ms` is dropped instead). An accepted handshake opens a link
//!   with a fresh connection from the [`UdpConnector`]; an accepted restart moves the link with
//!   the original cookie to the new address.
//! - A datagram of a link in its login runs the NMT login (`udp_login.rs`); its GuidHash is resolved
//!   by World in a spawned task whose answer comes back as an event, so the socket never waits for
//!   World. The connection then moves to the instance as [`InstanceInput::UdpAttach`].
//! - A datagram of an attached link goes to its instance with `try_submit`: UDP input may be dropped
//!   when the queue is full (spec 10), the connection's reliability layer recovers it.
//! - **A flood hurts only its sender (Phase 8 Task 4).** Every datagram of a link first passes the link's
//!   own limit (`flood.rs`), so one client cannot fill the queue all players of its instance share.
//!   A client address has a share of the links in their login, of the new links and of the
//!   RestartHandshakes (`source_gate.rs`). Only the handshake proves an address, so the limits on links
//!   count after it: nobody can use up another address's share with forged packets, except that of the
//!   RestartHandshakes, which the address then misses for at most ten seconds.
//! - **A panic costs one datagram (Phase 8 Task 4).** Strangers' bytes are read in this task, and its end
//!   would stop the whole server. So a panic while a datagram is worked on is caught: the datagram is
//!   dropped, and the link in its login that it belonged to is closed.
//! - A player whose link has ended leaves the game after `udp_idle_timeout_ms` (`links.rs`).
//! - On Windows a datagram sent to a client that has gone answers with ICMP port unreachable, and
//!   the next `recv_from` of the shared socket fails with `WSAECONNRESET`. That error concerns one
//!   client only: it is counted and the loop goes on (Review Focus 2). Turning the report off with
//!   `SIO_UDP_CONNRESET` would need `unsafe` (R-RUST-9), so the endpoint relies on ignoring it.

mod attach;
mod flood;
mod handshake;
mod links;

use self::attach::Event;
use self::links::{Closed, Link, LinkState, LostPlayer};
use super::latency::Latency;
use super::metrics::{UdpMetrics, as_f64};
use super::source_gate::{SourceRate, SourceShares};
use super::udp_conn::{OutboundDatagram, UdpConnector, UdpLinkId};
use super::udp_login::{LinkViolation, LoginStep};
use super::{EndpointError, EndpointLimits, ZoneEndpointConfig};
use crate::instance::{Delivery, InstanceInput};
use crate::violation::{Violation, ViolationContext, ViolationCounters, ViolationRecorder};
use crate::violation_log::{VIOLATION_LOG_INTERVAL, ViolationLog};
use crate::world::{AdmissionId, EndpointId, WorldHandle};
use bytes::Bytes;
use futures::FutureExt as _;
use rand::CryptoRng;
use ro_net_ue::{Datagram, StatelessHandshake, read_datagram};
use ro_protocol::Dir;
use ro_protocol::packet::MAX_PACKET_BYTES;
use ro_protocol::wire_dump::WireDump;
use ro_util::Clock;
use ro_util::source_limit::Sources;
use ro_util::source_places::{RepeatedLines, SourcePlaces};
use std::collections::{HashMap, HashSet};
use std::io;
use std::net::SocketAddr;
use std::panic::AssertUnwindSafe;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use tokio::time::MissedTickBehavior;
use tracing::Instrument;

/// The receive buffer: one byte more than the largest datagram, so a larger one is seen as such.
const RECV_BUF_LEN: usize = MAX_PACKET_BYTES as usize + 1;
/// A receive error other than a connection reset is logged at most once per this interval.
const RECV_ERROR_LOG_INTERVAL: Duration = Duration::from_secs(1);
/// Most addresses of closed links remembered (`udp_recently_closed_ms`); one client can open and lose
/// links from many ports. Beyond it a late datagram is answered with a RestartHandshake instead of
/// being dropped, which harms nobody. Guessed.
const MAX_RECENTLY_CLOSED: usize = 16_384;

/// What the UDP endpoint needs from outside (R-ARCH-8).
pub struct UdpEndpointDeps<C> {
    /// Opens the connection of an accepted handshake ([`UeConnector`](super::UeConnector) in
    /// production).
    pub connector: C,
    /// The CSPRNG of the handshake secrets, cookies' padding and rotation.
    pub handshake_rng: Box<dyn CryptoRng + Send>,
    /// Source of the NMT challenge texts.
    pub rng: Box<dyn CryptoRng + Send>,
    /// The clock of the handshake and of the link timeouts.
    pub clock: Arc<dyn Clock>,
    /// The development wire log of the links in their login (Task 41, G-Q-64; off in
    /// production). An attached link writes through its instance's.
    pub wire: WireDump,
}

/// A bound zone UDP socket.
#[derive(Debug)]
pub struct UdpEndpoint {
    socket: UdpSocket,
    endpoint: EndpointId,
    limits: EndpointLimits,
    sources: Sources,
    metrics: UdpMetrics,
    violations: ViolationCounters,
}

impl UdpEndpoint {
    /// Binds the socket of `cfg` and registers the endpoint's metrics. Must be called inside a
    /// tokio runtime.
    ///
    /// # Errors
    /// [`EndpointError::Bind`] when the port cannot be bound.
    pub fn bind(cfg: &ZoneEndpointConfig) -> Result<Self, EndpointError> {
        let addr = cfg.udp_bind_addr();
        let bind_error = |source| EndpointError::Bind { addr, source };
        let std_socket = std::net::UdpSocket::bind(addr).map_err(bind_error)?;
        std_socket.set_nonblocking(true).map_err(bind_error)?;
        let socket = UdpSocket::from_std(std_socket).map_err(bind_error)?;
        Ok(Self {
            socket,
            endpoint: cfg.endpoint,
            limits: cfg.limits,
            sources: cfg.sources.clone(),
            metrics: UdpMetrics::register(cfg.endpoint),
            violations: ViolationCounters::register(),
        })
    }

    /// The bound address.
    ///
    /// # Errors
    /// What the system reports.
    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.socket.local_addr()
    }

    /// Serves the socket until the task is cancelled.
    pub async fn run<C: UdpConnector>(self, world: WorldHandle, deps: UdpEndpointDeps<C>) {
        let span = tracing::info_span!("zone_udp", endpoint_id = self.endpoint.0);
        let (out_tx, out_rx) = mpsc::channel(self.limits.udp_outbound_queue.get());
        let (events_tx, events_rx) = mpsc::channel(self.limits.udp_max_pending.get());
        let shares = SourceShares::for_players(self.limits.players_per_address);
        let started = deps.clock.now();
        let state = Endpoint {
            logins: SourcePlaces::new(
                shares.udp_logins(self.limits.udp_max_pending.get()),
                self.sources.clone(),
                VIOLATION_LOG_INTERVAL,
            ),
            new_links: SourceRate::new(
                shares.new_connections(),
                self.sources.clone(),
                started,
                self.metrics.source_new.clone(),
            ),
            restarts: SourceRate::new(
                shares.restarts(),
                self.sources.clone(),
                started,
                self.metrics.source_restarts.clone(),
            ),
            handshakes: SourceRate::new(
                shares.handshakes(),
                self.sources,
                started,
                self.metrics.source_handshakes.clone(),
            ),
            strangers: ViolationLog::default(),
            lines: RepeatedLines::new(VIOLATION_LOG_INTERVAL),
            lost: HashMap::new(),
            handshake: StatelessHandshake::new(deps.handshake_rng, Arc::clone(&deps.clock)),
            socket: self.socket,
            endpoint: self.endpoint,
            limits: self.limits,
            metrics: self.metrics,
            floods: ViolationRecorder::new(self.violations.clone()),
            violations: self.violations,
            connector: deps.connector,
            rng: deps.rng,
            clock: deps.clock,
            wire: deps.wire,
            world,
            links: HashMap::new(),
            by_addr: HashMap::new(),
            by_cookie: HashMap::new(),
            awaited: HashSet::new(),
            next_link: 0,
            recently_closed: HashMap::new(),
            out_tx,
            events_tx,
            last_recv_error_log: None,
            latency: Latency::default(),
        };
        state.run(out_rx, events_rx).instrument(span).await;
    }
}

/// Binds the UDP endpoint of `cfg` and runs it (see [`UdpEndpoint`]).
///
/// # Errors
/// [`EndpointError`] when the socket cannot be bound; afterwards it runs until cancelled.
pub async fn run_udp_endpoint<C: UdpConnector>(
    cfg: &ZoneEndpointConfig,
    world: WorldHandle,
    deps: UdpEndpointDeps<C>,
) -> Result<(), EndpointError> {
    UdpEndpoint::bind(cfg)?.run(world, deps).await;
    Ok(())
}

/// The state of the socket task.
struct Endpoint<C> {
    socket: UdpSocket,
    endpoint: EndpointId,
    limits: EndpointLimits,
    metrics: UdpMetrics,
    /// The violations of links in their login, one per link.
    violations: ViolationCounters,
    /// The datagrams over the links' limits.
    floods: ViolationRecorder,
    handshake: StatelessHandshake,
    connector: C,
    rng: Box<dyn CryptoRng + Send>,
    clock: Arc<dyn Clock>,
    /// The development wire log; each link in its login gets a tap of it.
    wire: WireDump,
    world: WorldHandle,
    links: HashMap<UdpLinkId, Link>,
    by_addr: HashMap<SocketAddr, UdpLinkId>,
    /// The links by their original cookie, which a restarted handshake names (P9-596): found without a look
    /// at every link. Kept with `links` (`handshake.rs` inserts, `close_link` removes).
    by_cookie: HashMap<[u8; 20], UdpLinkId>,
    /// The client ids of the attached links whose address has been quiet for [`handshake::RESTART_QUIET`]
    /// (P9-597): a connection packet of another address with such an id may be the client whose address
    /// changed, so its RestartHandshake has a budget of its own. Refreshed by every poll.
    awaited: HashSet<u8>,
    next_link: u64,
    /// Addresses of links closed recently, with the time they closed.
    recently_closed: HashMap<SocketAddr, Instant>,
    /// The places of the links in their login.
    logins: Arc<SourcePlaces>,
    /// The new links of each client address.
    new_links: SourceRate,
    /// The RestartHandshakes of each client address.
    restarts: SourceRate,
    /// The handshake datagrams of each client address without a link (P9-596): each costs a keyed hash and
    /// an answer, a RestartResponse a look at every link.
    handshakes: SourceRate,
    /// The violations of links that have not logged in, together.
    strangers: ViolationLog,
    /// The lines about refusals a stranger can repeat.
    lines: RepeatedLines,
    /// The players whose link has ended ([`LostPlayer`]).
    lost: HashMap<AdmissionId, LostPlayer>,
    out_tx: mpsc::Sender<OutboundDatagram>,
    events_tx: mpsc::Sender<Event>,
    last_recv_error_log: Option<Instant>,
    latency: Latency,
}

/// Sends one datagram; a failure concerns that client only and is logged at debug. Takes the
/// socket, not the endpoint, so the awaiting future stays `Send`.
async fn send(socket: &UdpSocket, to: SocketAddr, bytes: &[u8]) {
    if let Err(error) = socket.send_to(bytes, to).await {
        tracing::debug!(%to, %error, "udp send failed");
    }
}

/// Whether a datagram is a stateless handshake packet.
fn is_handshake(bytes: &[u8]) -> bool {
    matches!(
        read_datagram(bytes, Dir::C2S),
        Ok(Datagram::Handshake { .. })
    )
}

impl<C: UdpConnector> Endpoint<C> {
    async fn run(
        mut self,
        mut out_rx: mpsc::Receiver<OutboundDatagram>,
        mut events_rx: mpsc::Receiver<Event>,
    ) {
        tracing::info!("zone udp endpoint started");
        let mut buf = vec![0u8; RECV_BUF_LEN];
        let mut poll = tokio::time::interval(self.limits.udp_poll_interval());
        poll.set_missed_tick_behavior(MissedTickBehavior::Skip);
        loop {
            // The endpoint keeps a sender of both queues, so they never close.
            tokio::select! {
                received = self.socket.recv_from(&mut buf) => match received {
                    Ok((len, from)) => {
                        self.metrics.net.received(len);
                        let bytes = buf.get(..len).unwrap_or_default();
                        let handled = AssertUnwindSafe(self.on_datagram(from, bytes));
                        if handled.catch_unwind().await.is_err() {
                            self.on_panic(from);
                        }
                    }
                    Err(error) => self.on_recv_error(&error),
                },
                Some(out) = out_rx.recv() => {
                    self.metrics.outbound_depth.record(as_f64(out_rx.len()));
                    self.on_outbound(out).await;
                }
                Some(event) = events_rx.recv() => self.on_event(event).await,
                _ = poll.tick() => self.on_poll().await,
            }
        }
    }

    fn on_recv_error(&mut self, error: &io::Error) {
        if recv_error_kind(error) == RecvErrorKind::ConnectionReset {
            // WSAECONNRESET: an earlier datagram reached a closed client port. Only that client
            // is affected; the socket keeps serving the others.
            self.metrics.recv_connection_reset.increment(1);
            tracing::debug!("a client port was unreachable; receive goes on");
            return;
        }
        self.metrics.recv_other.increment(1);
        let now = self.clock.now();
        let recent = self
            .last_recv_error_log
            .is_some_and(|last| now.saturating_duration_since(last) < RECV_ERROR_LOG_INTERVAL);
        if !recent {
            self.last_recv_error_log = Some(now);
            tracing::warn!(%error, "udp receive failed; receive goes on");
        }
    }

    /// A panic while a datagram of `from` was worked on. What the endpoint holds is whole: a login's own
    /// connection may not be, so its link ends. An attached connection is the instance's, untouched.
    fn on_panic(&mut self, from: SocketAddr) {
        let now = self.clock.now();
        self.metrics.panics.increment(1);
        if let Some(repeats) = self.lines.due("panic", now) {
            tracing::error!(repeats, "a udp datagram caused a panic; it was dropped");
        }
        let link = self.by_addr.get(&from).copied();
        let is_login = link
            .and_then(|id| self.links.get(&id))
            .is_some_and(|link| matches!(link.state, LinkState::Login(_)));
        if let Some(id) = link
            && is_login
        {
            self.close_link(id, now, Closed::ByEndpoint("panic"));
        }
    }

    async fn on_datagram(&mut self, from: SocketAddr, bytes: &[u8]) {
        let now = self.clock.now();
        let link = self.by_addr.get(&from).copied();
        // Before anything is read: what is over the limit costs next to nothing.
        if let Some(id) = link
            && !self.within_limit(id, bytes.len(), now)
        {
            return;
        }
        let handshake = is_handshake(bytes);
        match link {
            Some(link) if !handshake => self.on_link_datagram(link, bytes, now).await,
            Some(_) => self.on_handshake(from, bytes, now).await,
            None => {
                let closed_recently = self.recently_closed.get(&from).is_some_and(|at| {
                    now.saturating_duration_since(*at) < self.limits.udp_recently_closed()
                });
                if !handshake && closed_recently {
                    self.metrics.dropped_recently_closed.increment(1);
                    return;
                }
                if !handshake && !self.restarts.admit(from.ip(), now) {
                    return;
                }
                if handshake && !self.handshakes.admit(from.ip(), now) {
                    return;
                }
                self.on_handshake(from, bytes, now).await;
            }
        }
    }

    async fn on_link_datagram(&mut self, id: UdpLinkId, bytes: &[u8], now: Instant) {
        let Some(link) = self.links.get_mut(&id) else {
            return;
        };
        link.last_seen = now;
        let addr = link.addr;
        let (step, transmit) = match &mut link.state {
            LinkState::Login(login) => {
                let step = login.on_datagram(bytes, now, self.rng.as_mut());
                (step, login.conn.poll_transmit(now))
            }
            LinkState::Attaching { .. } => {
                self.metrics.dropped_attaching.increment(1);
                return;
            }
            LinkState::Attached {
                instance,
                character,
                ..
            } => {
                let input = InstanceInput::Udp {
                    character: *character,
                    link: id,
                    client_id: link.client_id,
                    datagram: Bytes::copy_from_slice(bytes),
                };
                // A full queue drops the datagram and counts it (try_submit).
                match instance.try_submit(input) {
                    Delivery::Sent => self.latency.follow(instance, now, &self.out_tx),
                    Delivery::Full => {}
                    Delivery::Closed => {
                        self.close_link(id, now, Closed::ByInstance("instance has ended"));
                    }
                }
                return;
            }
        };
        for datagram in &transmit {
            send(&self.socket, addr, datagram).await;
        }
        match step {
            LoginStep::Continue => {}
            LoginStep::Close(violation) => {
                if let Some(violation) = violation {
                    self.record(id, violation, now);
                }
                self.close_link(id, now, Closed::ByEndpoint("login refused"));
            }
            LoginStep::WrongVersion { version, features } => {
                if let Some(repeats) = self.lines.due("version", now) {
                    tracing::info!(
                        client_version = version,
                        client_features = features,
                        repeats,
                        "client of another network version; NMT_Upgrade sent"
                    );
                }
                self.close_link(id, now, Closed::ByEndpoint("another network version"));
            }
            LoginStep::Resolve(credential) => self.resolve(id, credential),
        }
    }

    /// Records a violation of a link: in its own log once a player owns it, else in that of all
    /// strangers.
    fn record(&mut self, id: UdpLinkId, (kind, severity, detail): LinkViolation, now: Instant) {
        let link = self.links.get_mut(&id);
        let character = link.as_ref().and_then(|link| link.state.character());
        let violation = Violation {
            kind,
            severity,
            context: ViolationContext {
                character,
                opcode: None,
                detail,
            },
        };
        let log = match link {
            Some(link) if character.is_some() => {
                if let Some((instance, who)) = link.state.owner() {
                    link.reports.send(&instance.tx, who, &violation, now);
                }
                &mut link.violations
            }
            _ => &mut self.strangers,
        };
        log.record(&violation, now, &self.violations);
    }

    async fn on_outbound(&mut self, out: OutboundDatagram) {
        match out {
            OutboundDatagram::Send { link, bytes } => match self.links.get(&link) {
                Some(entry) => {
                    let addr = entry.addr;
                    self.metrics.net.sent(bytes.len());
                    send(&self.socket, addr, &bytes).await;
                }
                None => self.metrics.dropped_unknown_link.increment(1),
            },
            OutboundDatagram::Close { link } => {
                let now = self.clock.now();
                self.close_link(link, now, Closed::ByInstance("closed by the instance"));
            }
            OutboundDatagram::ShortTimeout { link } => {
                if let Some(entry) = self.links.get_mut(&link) {
                    entry.short_timeout = true;
                }
            }
            OutboundDatagram::LatencyMark { instance, arrived } => {
                self.latency.record(instance, arrived, self.clock.now());
            }
        }
    }
}

/// What a receive error means for the shared socket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RecvErrorKind {
    /// An ICMP port unreachable for an earlier datagram (`WSAECONNRESET` on Windows): one
    /// client is gone, the socket is fine.
    ConnectionReset,
    /// Anything else; counted and logged at most once per interval, the loop goes on.
    Other,
}

fn recv_error_kind(error: &io::Error) -> RecvErrorKind {
    if error.kind() == io::ErrorKind::ConnectionReset {
        RecvErrorKind::ConnectionReset
    } else {
        RecvErrorKind::Other
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_connection_reset_is_told_apart_from_other_receive_errors() {
        // Review Focus 2 on every platform: the classification behind "count and go on".
        assert_eq!(
            recv_error_kind(&io::Error::from(io::ErrorKind::ConnectionReset)),
            RecvErrorKind::ConnectionReset
        );
        assert_eq!(
            recv_error_kind(&io::Error::from(io::ErrorKind::InvalidData)),
            RecvErrorKind::Other
        );
    }
}

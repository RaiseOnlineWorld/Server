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
//! - On Windows a datagram sent to a client that has gone answers with ICMP port unreachable, and
//!   the next `recv_from` of the shared socket fails with `WSAECONNRESET`. That error concerns one
//!   client only: it is counted and the loop goes on (Review Focus 2). Turning the report off with
//!   `SIO_UDP_CONNRESET` would need `unsafe` (R-RUST-9), so the endpoint relies on ignoring it.

mod attach;
mod flood;

use self::attach::Event;
use super::metrics::{UdpMetrics, as_f64};
use super::udp_conn::{OutboundDatagram, UdpConnector, UdpLinkId};
use super::udp_login::{LinkViolation, LoginLink, LoginStep};
use super::{EndpointError, EndpointLimits, ZoneEndpointConfig};
use crate::instance::{Delivery, InstanceHandle, InstanceInput};
use crate::violation::{Violation, ViolationContext, ViolationCounters, ViolationRecorder};
use crate::world::{EndpointId, WorldHandle};
use bytes::Bytes;
use rand::CryptoRng;
use ro_net_ue::{Datagram, HandshakeOutcome, StatelessHandshake, read_datagram};
use ro_protocol::Dir;
use ro_protocol::packet::MAX_PACKET_BYTES;
use ro_util::{CharacterId, Clock, TrafficBucket};
use std::collections::HashMap;
use std::io;
use std::net::SocketAddr;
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
}

/// A bound zone UDP socket.
#[derive(Debug)]
pub struct UdpEndpoint {
    socket: UdpSocket,
    endpoint: EndpointId,
    limits: EndpointLimits,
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
        let state = Endpoint {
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
            world,
            links: HashMap::new(),
            by_addr: HashMap::new(),
            next_link: 0,
            recently_closed: HashMap::new(),
            out_tx,
            events_tx,
            last_recv_error_log: None,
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

/// Where a link stands.
#[derive(Debug)]
enum LinkState {
    /// The NMT login runs at the endpoint.
    Login(LoginLink),
    /// The attach waits for room in a full instance queue; datagrams are dropped meanwhile.
    Attaching {
        instance: InstanceHandle,
        character: CharacterId,
    },
    /// The connection belongs to the instance; datagrams go there.
    Attached {
        instance: InstanceHandle,
        character: CharacterId,
    },
}

/// One accepted handshake.
#[derive(Debug)]
struct Link {
    addr: SocketAddr,
    /// The authorised cookie; a restarted handshake names it to move the link.
    cookie: [u8; 20],
    last_seen: Instant,
    /// The client's PlayerController asked for the short connect timeout (`ServerShortTimeout`):
    /// the link idles out after `udp_idle_timeout_ms` (ConnectionTimeout) instead of
    /// `udp_login_timeout_ms` (InitialConnectTimeout), as `UNetConnection::GetTimeoutValue` does.
    short_timeout: bool,
    /// What the client may still send ([`EndpointLimits::udp_inbound`]).
    inbound: TrafficBucket,
    state: LinkState,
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
    world: WorldHandle,
    links: HashMap<UdpLinkId, Link>,
    by_addr: HashMap<SocketAddr, UdpLinkId>,
    next_link: u64,
    /// Addresses of links closed recently, with the time they closed.
    recently_closed: HashMap<SocketAddr, Instant>,
    out_tx: mpsc::Sender<OutboundDatagram>,
    events_tx: mpsc::Sender<Event>,
    last_recv_error_log: Option<Instant>,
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
                        let bytes = buf.get(..len).unwrap_or_default();
                        self.on_datagram(from, bytes).await;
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

    async fn on_datagram(&mut self, from: SocketAddr, bytes: &[u8]) {
        let now = self.clock.now();
        let handshake = is_handshake(bytes);
        match self.by_addr.get(&from).copied() {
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
                self.on_handshake(from, bytes, now).await;
            }
        }
    }

    /// A handshake datagram, or a connection datagram of an address without link (K107).
    async fn on_handshake(&mut self, from: SocketAddr, bytes: &[u8], now: Instant) {
        match self.handshake.on_packet(from, bytes) {
            HandshakeOutcome::Reply(reply) => send(&self.socket, from, &reply).await,
            HandshakeOutcome::Ignore => self.metrics.dropped_unknown.increment(1),
            HandshakeOutcome::Accepted {
                client_id,
                sequences,
                cookie,
                restarted,
                ack,
            } => {
                if restarted {
                    if !self.on_restart(from, cookie, now) {
                        // No connection to move: no Ack, the client starts over.
                        return;
                    }
                } else {
                    if let Some(id) = self.by_addr.get(&from).copied() {
                        if self.links.get(&id).is_some_and(|l| l.cookie == cookie) {
                            // The client repeated its Response: our Ack was lost.
                            send(&self.socket, from, &ack).await;
                            return;
                        }
                        // A new connection from the same address replaces the old one.
                        self.close_link(id, now, Closed::ByEndpoint("replaced by a new handshake"));
                    }
                    let Some(sequences) = sequences else {
                        return;
                    };
                    let logging_in = self
                        .links
                        .values()
                        .filter(|l| matches!(l.state, LinkState::Login(_)))
                        .count();
                    if logging_in >= self.limits.udp_max_pending.get() {
                        self.metrics.dropped_pending_full.increment(1);
                        tracing::debug!(%from, "too many links in their login; handshake dropped");
                        return;
                    }
                    let conn = self.connector.open(client_id, sequences, now);
                    let id = UdpLinkId(self.next_link);
                    self.next_link = self.next_link.wrapping_add(1);
                    self.links.insert(
                        id,
                        Link {
                            addr: from,
                            cookie,
                            last_seen: now,
                            short_timeout: false,
                            inbound: self.limits.udp_inbound.bucket(),
                            state: LinkState::Login(LoginLink::new(Box::new(conn), now)),
                        },
                    );
                    self.by_addr.insert(from, id);
                    self.recently_closed.remove(&from);
                    tracing::debug!(%from, link = id.0, "udp link opened");
                }
                send(&self.socket, from, &ack).await;
            }
        }
    }

    /// A restarted handshake: the client's address changed; its link moves to `from`. `false` when
    /// no link has the cookie.
    fn on_restart(&mut self, from: SocketAddr, cookie: [u8; 20], now: Instant) -> bool {
        let Some(id) = self
            .links
            .iter()
            .find(|(_, l)| l.cookie == cookie)
            .map(|(id, _)| *id)
        else {
            tracing::debug!(%from, "restart for a connection that no longer exists");
            return false;
        };
        if let Some(other) = self.by_addr.get(&from).copied().filter(|o| *o != id) {
            self.close_link(other, now, Closed::ByEndpoint("replaced by a moved link"));
        }
        if let Some(link) = self.links.get_mut(&id) {
            let old = link.addr;
            self.by_addr.remove(&old);
            link.addr = from;
            link.last_seen = now;
            self.by_addr.insert(from, id);
            tracing::info!(link = id.0, %old, new = %from, "udp link moved to a new address");
        }
        true
    }

    async fn on_link_datagram(&mut self, id: UdpLinkId, bytes: &[u8], now: Instant) {
        let Some(link) = self.links.get_mut(&id) else {
            return;
        };
        link.last_seen = now;
        if !link.inbound.admit(now, bytes.len()) {
            self.on_flood(id, now);
            return;
        }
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
            } => {
                let input = InstanceInput::Udp {
                    character: *character,
                    link: id,
                    datagram: Bytes::copy_from_slice(bytes),
                };
                // A full queue drops the datagram and counts it (try_submit).
                if instance.try_submit(input) == Delivery::Closed {
                    self.close_link(id, now, Closed::ByInstance("instance has ended"));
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
                    self.record(violation);
                }
                self.close_link(id, now, Closed::ByEndpoint("login refused"));
            }
            LoginStep::Resolve(guid_hash) => self.resolve(id, guid_hash),
        }
    }

    fn record(&self, (kind, severity, detail): LinkViolation) {
        Violation {
            kind,
            severity,
            context: ViolationContext {
                character: None,
                opcode: None,
                detail,
            },
        }
        .record(&self.violations);
    }

    async fn on_outbound(&mut self, out: OutboundDatagram) {
        match out {
            OutboundDatagram::Send { link, bytes } => match self.links.get(&link) {
                Some(entry) => {
                    let addr = entry.addr;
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
        }
    }

    /// Polls the connections of links in their login, ends links that timed out, forgets old
    /// closed addresses and publishes the link gauges.
    async fn on_poll(&mut self) {
        let now = self.clock.now();
        self.floods.flush(now);
        let login_timeout = self.limits.udp_login_timeout();
        let idle_timeout = self.limits.udp_idle_timeout();
        let mut expired = Vec::new();
        let mut transmit = Vec::new();
        let (mut logging_in, mut attached) = (0usize, 0usize);
        for (id, link) in &mut self.links {
            let idle_limit = if link.short_timeout {
                idle_timeout
            } else {
                login_timeout
            };
            if now.saturating_duration_since(link.last_seen) >= idle_limit {
                expired.push((*id, "idle"));
                continue;
            }
            match &mut link.state {
                LinkState::Login(login) => {
                    if now.saturating_duration_since(login.since) >= login_timeout {
                        expired.push((*id, "login timed out"));
                        continue;
                    }
                    logging_in = logging_in.saturating_add(1);
                    for datagram in login.conn.poll_transmit(now) {
                        transmit.push((link.addr, datagram));
                    }
                }
                LinkState::Attaching { .. } | LinkState::Attached { .. } => {
                    attached = attached.saturating_add(1);
                }
            }
        }
        for (addr, datagram) in &transmit {
            send(&self.socket, *addr, datagram).await;
        }
        for (id, why) in expired {
            self.close_link(id, now, Closed::ByEndpoint(why));
        }
        let window = self.limits.udp_recently_closed();
        self.recently_closed
            .retain(|_, at| now.saturating_duration_since(*at) < window);
        self.metrics.login_links.set(as_f64(logging_in));
        self.metrics.attached_links.set(as_f64(attached));
    }

    /// Forgets a link; late datagrams from its address are dropped for a while. A link the
    /// endpoint closes while an instance owns (or is about to own) its connection is reported to
    /// that instance as [`InstanceInput::UdpDetached`].
    fn close_link(&mut self, id: UdpLinkId, now: Instant, closed: Closed) {
        let Some(link) = self.links.remove(&id) else {
            return;
        };
        if self.by_addr.get(&link.addr) == Some(&id) {
            self.by_addr.remove(&link.addr);
        }
        self.recently_closed.insert(link.addr, now);
        let why = match closed {
            Closed::ByEndpoint(why) | Closed::ByInstance(why) => why,
        };
        tracing::debug!(link = id.0, addr = %link.addr, why, "udp link closed");
        if let (
            Closed::ByEndpoint(_),
            LinkState::Attaching {
                instance,
                character,
            }
            | LinkState::Attached {
                instance,
                character,
            },
        ) = (closed, link.state)
        {
            detach(instance, character, id);
        }
    }
}

/// Who ended a link.
#[derive(Debug, Clone, Copy)]
enum Closed {
    /// The endpoint (timeout, replacement, refused login): the owning instance is told.
    ByEndpoint(&'static str),
    /// The instance itself (outbound `Close`) or its end (closed queue): nobody to tell.
    ByInstance(&'static str),
}

/// Tells `instance` that the link of `character` is gone. A lifecycle message: it is sent with
/// `send().await` in its own task, so a full queue delays it but never drops it, and the socket
/// task never waits for it.
fn detach(instance: InstanceHandle, character: CharacterId, link: UdpLinkId) {
    tokio::spawn(
        async move {
            // A closed queue means the instance has ended: nobody owns the connection any more.
            let _ = instance
                .tx
                .send(InstanceInput::UdpDetached { character, link })
                .await;
        }
        .in_current_span(),
    );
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

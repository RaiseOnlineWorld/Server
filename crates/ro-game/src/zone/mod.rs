//! Zone endpoints (spec 8 "Network routing", K12): the sockets of one ZonePort pair. Each client
//! connection runs its handshake and its login at the endpoint; the credential it presents is
//! resolved by World, and the connection is then handed to the instance the credential is bound
//! to. The socket belongs to the endpoint, never to an instance, and one endpoint serves every
//! instance (channel) registered with its [`EndpointId`].
//!
//! - **TCP** ([`run_tcp_endpoint`]): the 0x79/0x78 cipher handshake (`ro-net-tcp`), then the
//!   first message must be c2s 0x01 with `LoginType=1`. Its `SessionKey` and `MyCharacterId`
//!   are resolved with [`WorldHandle::resolve_tcp_login_as`]; `MyUserId` and `MyAccountName` must
//!   name the account the session key was issued to (K94 P6). The admission goes to the
//!   instance as [`InstanceInput::PlayerJoin`]; a reader task then decodes the connection's
//!   messages into [`InstanceInput::Tcp`] (spec 10: I/O tasks decode, the tick only drains).
//! - **UDP** ([`run_udp_endpoint`]): one socket. Datagrams of an unknown address go to the
//!   stateless handshake (`ro-net-ue`), including non-handshake ones, which get a rate-limited
//!   RestartHandshake (K107). An accepted handshake opens a link whose connection runs the NMT
//!   login (Hello → Challenge → Login) at the endpoint; the NMT_Login's `GuidHash` is resolved with
//!   [`WorldHandle::resolve_udp_login_as`] and the connection moves to the instance as
//!   [`InstanceInput::UdpAttach`]. Later datagrams of the link go to the instance's inbound queue;
//!   its outbound datagrams come back through one bounded queue to the socket task.
//!
//! The endpoint never trusts the client (R-PROTO-7): every refusal is recorded as a typed
//! violation where the client did something a real client does not (R-SEC-3), and no credential
//! or account value from the client is ever logged (R-SEC-1).
//!
//! A UDP link the endpoint closes while an instance owns its connection (idle timeout, a new
//! handshake from the same address, a moved link replacing it) is reported to that instance as
//! [`InstanceInput::UdpDetached`], delivered with `send().await` so it is never dropped.
//!
//! **Notes for the tasks that consume these inputs.**
//! - *Task 33:* `UdpAttach.conn` is the `ro_net_ue::UeConnection` the login ran on; the instance
//!   drives it every tick ([`udp_join`]).
//! - *Task 32 (done, `tcp_session`):* a `PlayerJoin` and its `PlayerLeave { Disconnected }` can
//!   arrive in the same tick (the client left while World resolved the login); the instance applies
//!   joins and leaves in queue order.
//! - *K94 P6:* `MyUserId` and `MyAccountName` travel to World with the credential, and World compares
//!   them before it uses the ticket up or touches an in-game player of the account (Phase 8 Task 4,
//!   G-P8-15 (b)); the UDP login's `MyUserId` likewise (G-P8-11 (a)).
//!
//! **Limits (Phase 8 Task 4).** A flood hurts only whoever sends it: each UDP link has its own rate in
//! front of the instance's shared queue (`endpoint_udp/flood.rs`), and each client address its share of the
//! places and of the answers (`source_gate.rs`).
//!
//! [`EndpointId`]: crate::world::EndpointId
//! [`WorldHandle::resolve_tcp_login_as`]: crate::world::WorldHandle::resolve_tcp_login_as
//! [`WorldHandle::resolve_udp_login_as`]: crate::world::WorldHandle::resolve_udp_login_as
//! [`InstanceInput::PlayerJoin`]: crate::instance::InstanceInput::PlayerJoin
//! [`InstanceInput::Tcp`]: crate::instance::InstanceInput::Tcp
//! [`InstanceInput::UdpAttach`]: crate::instance::InstanceInput::UdpAttach
//! [`InstanceInput::UdpDetached`]: crate::instance::InstanceInput::UdpDetached

mod anvils;
pub mod channel_info;
mod counted_stream;
pub mod dynamic_actors;
mod endpoint_tcp;
mod endpoint_udp;
mod latency;
pub mod level_actors;
mod metrics;
mod options;
pub mod remote_actors;
mod source_gate;
mod streaming;
pub(crate) mod tcp_session;
mod udp_conn;
pub mod udp_join;
mod udp_login;
mod violation_report;
pub mod world_actors;

pub(crate) use endpoint_tcp::login_refused;
pub use endpoint_tcp::{TcpEndpoint, TcpEndpointDeps, run_tcp_endpoint};
pub use endpoint_udp::{UdpEndpoint, UdpEndpointDeps, run_udp_endpoint};
pub use latency::LatencyProbe;
pub use tcp_session::{TcpSessionDeps, inbound as inbound_tcp};
pub use udp_conn::{OutboundDatagram, UdpConnector, UdpLinkId, UeConnector};
pub(crate) use udp_login::conn_violation;

use crate::world::EndpointId;
use ro_protocol::facts;
use ro_util::source_limit::Sources;
use ro_util::{TrafficBucket, ZoneId};
use serde::Deserialize;
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::num::{NonZeroU32, NonZeroU64, NonZeroUsize};
use std::time::Duration;

/// One zone endpoint: a ZonePort pair. The server wiring builds it from a
/// `game.game_server_zone_endpoint` row and its zones (K116, R-ARCH-9 as amended).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ZoneEndpointConfig {
    /// The endpoint id the instances it serves are registered with.
    pub endpoint: EndpointId,
    /// The local address both sockets bind to.
    pub bind_ip: IpAddr,
    /// The address the login API hands to the client for this endpoint (it differs from
    /// `bind_ip` behind NAT). Read by the server wiring, not by the endpoint.
    pub public_ip: IpAddr,
    /// The ZonePort: the UDP port. The TCP port is `udp_port + tcp.port_offset`
    /// ([`ZoneEndpointConfig::tcp_port`]).
    pub udp_port: u16,
    /// The zones whose instances the server wiring registers with this endpoint.
    pub zone_ids: Vec<ZoneId>,
    /// Timeouts and queue sizes.
    #[serde(default)]
    pub limits: EndpointLimits,
    /// Which client addresses are limited (Phase 8 Task 4): every one but loopback and those of a load
    /// test (the configuration section `[limits]`).
    #[serde(skip)]
    pub sources: Sources,
}

impl ZoneEndpointConfig {
    /// The TCP port: the ZonePort plus `tcp.port_offset` (the client adds it, catalog
    /// `tcp.port_offset`).
    ///
    /// # Errors
    /// [`EndpointError::PortOutOfRange`] when the sum is above 65535.
    pub fn tcp_port(&self) -> Result<u16, EndpointError> {
        i64::from(self.udp_port)
            .checked_add(facts::TCP_PORT_OFFSET)
            .and_then(|port| u16::try_from(port).ok())
            .ok_or(EndpointError::PortOutOfRange {
                udp_port: self.udp_port,
            })
    }

    /// The local address of the UDP socket.
    pub fn udp_bind_addr(&self) -> SocketAddr {
        SocketAddr::new(self.bind_ip, self.udp_port)
    }

    /// The local address of the TCP listener.
    ///
    /// # Errors
    /// As [`ZoneEndpointConfig::tcp_port`].
    pub fn tcp_bind_addr(&self) -> Result<SocketAddr, EndpointError> {
        Ok(SocketAddr::new(self.bind_ip, self.tcp_port()?))
    }
}

/// Timeouts and queue sizes of an endpoint. The UDP timeouts default to the engine's net driver
/// settings (catalog `udp.net_driver.*`); the other defaults are guessed (R-PROTO-10,
/// docs/phase-1/guessed-values.md): the official server's values are not observable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct EndpointLimits {
    /// TCP: the most the 0x79 → 0x78 handshake may take, and separately the most the client may
    /// take to send its first message (c2s 0x01) after it. Below the client's 5 s 0x79 retry.
    pub tcp_handshake_timeout_ms: NonZeroU64,
    /// TCP: most open connections of the endpoint; a connection over the limit is closed at once
    /// and counted (`ro_zone_tcp_refused_total`).
    pub tcp_max_connections: NonZeroUsize,
    /// UDP: the idle limit of a link until its PlayerController asks for the short timeout, as
    /// `UNetConnection::GetTimeoutValue` uses `InitialConnectTimeout`. Our own cap: the official
    /// server's value is not observable, so the default is the client build's `InitialConnectTimeout`
    /// (360 s, catalog `udp.net_driver.initial_connect_timeout_ms`; guessed,
    /// docs/phase-1/guessed-values.md).
    pub udp_login_timeout_ms: NonZeroU64,
    /// UDP: the most a link may take from its accepted handshake until World has answered its NMT_Login.
    /// Ours: `udp_login_timeout_ms` is 360 s, and a stranger could keep a place that long without a
    /// word.
    pub udp_login_deadline_ms: NonZeroU64,
    /// UDP: a link whose PlayerController asked for the short timeout (`ServerShortTimeout`) is
    /// forgotten after this long without any datagram: the engine's `ConnectionTimeout`.
    pub udp_idle_timeout_ms: NonZeroU64,
    /// UDP: how long a player whose link was lost stays in the world (K275): a reconnect within it
    /// continues where it was, after it the player leaves with its final save (`links.rs`).
    pub udp_lost_player_ms: NonZeroU64,
    /// UDP: late datagrams from the address of a closed link are dropped for this long instead of
    /// being answered with a RestartHandshake: the engine's `RecentlyDisconnectedTrackingTime`
    /// (`StatelessHandshake::on_packet`).
    pub udp_recently_closed_ms: NonZeroU64,
    /// The players that may share one client address; every limit per address of the endpoint follows
    /// from it (`source_gate.rs`). The server sets `limits.players_per_address` here.
    pub players_per_address: NonZeroU32,
    /// UDP: the memory the received bunches of one connection may take while they wait for a missing
    /// one or for their last piece (`UeConnection::receive_bytes`); above it the connection closes.
    pub udp_receive_bytes_per_connection: NonZeroUsize,
    /// UDP: most links in their NMT login at the same time; further accepted handshakes are
    /// dropped until one finishes.
    pub udp_max_pending: NonZeroUsize,
    /// UDP: how often the connections of links in their NMT login are polled (resends,
    /// keep-alives) and the link table is swept for timeouts.
    pub udp_poll_interval_ms: NonZeroU64,
    /// UDP: capacity of the endpoint's outbound datagram queue, shared by its instances.
    pub udp_outbound_queue: NonZeroUsize,
    /// UDP: what one link may send.
    pub udp_inbound: UdpInboundLimit,
}

/// What one UDP link may send. A datagram over it is dropped, which the engine treats as a lost packet; the
/// link is never closed for it.
///
/// The engine's client sends at most one datagram per frame and only when it has something to say: queued
/// content, an acknowledgement, or after its keep-alive time (UE 5.8.2 `UNetConnection::Tick`,
/// `NetConnection.cpp:4808-4825` and `:5058`). `MaxNetTickRate` caps that at 120 a second however fast the
/// game draws (`BaseEngine.ini`), but this client's own value was never read, so the rate of a client that
/// draws several hundred frames a second is not proven. Hence no close.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct UdpInboundLimit {
    /// Datagrams per second, sustained.
    pub packets_per_s: NonZeroU32,
    /// Bytes per second, sustained; also what may come at once.
    pub bytes_per_s: NonZeroU32,
    /// Datagrams at once.
    pub burst: NonZeroU32,
}

impl Default for UdpInboundLimit {
    /// Ours, from the measured rates (docs/phase-3/guessed-values.md, `crate::pace`).
    fn default() -> Self {
        Self {
            packets_per_s: non_zero_u32(300),
            bytes_per_s: non_zero_u32(128 * 1024),
            burst: non_zero_u32(600),
        }
    }
}

impl UdpInboundLimit {
    /// The buckets of one link, full.
    pub fn bucket(&self) -> TrafficBucket {
        TrafficBucket::full(self.packets_per_s, self.burst, self.bytes_per_s)
    }
}

/// A `NonZeroU64` constant.
const fn non_zero_u64(value: u64) -> NonZeroU64 {
    match NonZeroU64::new(value) {
        Some(v) => v,
        None => NonZeroU64::MIN,
    }
}

/// A positive millisecond fact as `NonZeroU64`; out of range fails the build.
#[allow(
    clippy::cast_sign_loss,
    reason = "range checked by the assert above the cast"
)]
const fn fact_ms(value: i64) -> NonZeroU64 {
    assert!(value > 0, "millisecond fact must be positive");
    non_zero_u64(value as u64)
}

/// A `NonZeroU32` constant.
const fn non_zero_u32(value: u32) -> NonZeroU32 {
    match NonZeroU32::new(value) {
        Some(v) => v,
        None => NonZeroU32::MIN,
    }
}

/// A `NonZeroUsize` constant.
const fn non_zero_usize(value: usize) -> NonZeroUsize {
    match NonZeroUsize::new(value) {
        Some(v) => v,
        None => NonZeroUsize::MIN,
    }
}

/// How long a player without a UDP link stays in the world, in ms: the user's decision K275.
pub const LOST_PLAYER_MS: u64 = 30_000;

impl Default for EndpointLimits {
    fn default() -> Self {
        Self {
            // Guessed: well under the client's 5 s 0x79 retry (prototype
            // docs/pcap-c2s-parser-spec.md, 0x79 at 0x145653970); a real client answers at once.
            tcp_handshake_timeout_ms: non_zero_u64(3_000),
            // Guessed: far above the players of the instances one endpoint serves (K34).
            tcp_max_connections: non_zero_usize(4_096),
            // The client build's net driver values (catalog udp.net_driver.*, verified on the
            // client); the server's own are not observable, so this one is our cap (guessed).
            udp_login_timeout_ms: fact_ms(facts::UDP_NET_DRIVER_INITIAL_CONNECT_TIMEOUT_MS),
            // Guessed: the captured clients need under a second (`udp.token.wire`).
            udp_login_deadline_ms: non_zero_u64(30_000),
            udp_idle_timeout_ms: fact_ms(facts::UDP_NET_DRIVER_CONNECTION_TIMEOUT_MS),
            // The user's decision K275 (2026-12-23): 30 s, not the engine's 180 s.
            udp_lost_player_ms: non_zero_u64(LOST_PLAYER_MS),
            udp_recently_closed_ms: fact_ms(
                facts::UDP_NET_DRIVER_RECENTLY_DISCONNECTED_TRACKING_MS,
            ),
            // Guessed (docs/phase-8/guessed-values.md): an internet cafe, a carrier's shared address.
            players_per_address: match NonZeroU32::new(100) {
                Some(players) => players,
                None => NonZeroU32::MIN,
            },
            udp_receive_bytes_per_connection: non_zero_usize(ro_net_ue::DEFAULT_RECEIVE_LIMIT),
            // Guessed: every player of a full server at once, so that one address (100 of them) holds
            // a fortieth.
            udp_max_pending: non_zero_usize(4_096),
            // Guessed: a quarter of udp.packet.keep_alive_ms (200 ms).
            udp_poll_interval_ms: non_zero_u64(50),
            // Guessed: several ticks of datagrams for a full instance.
            udp_outbound_queue: non_zero_usize(4_096),
            udp_inbound: UdpInboundLimit::default(),
        }
    }
}

impl EndpointLimits {
    fn tcp_handshake_timeout(&self) -> Duration {
        Duration::from_millis(self.tcp_handshake_timeout_ms.get())
    }

    fn udp_login_timeout(&self) -> Duration {
        Duration::from_millis(self.udp_login_timeout_ms.get())
    }

    fn udp_login_deadline(&self) -> Duration {
        Duration::from_millis(self.udp_login_deadline_ms.get())
    }

    fn udp_idle_timeout(&self) -> Duration {
        Duration::from_millis(self.udp_idle_timeout_ms.get())
    }

    fn udp_lost_player(&self) -> Duration {
        Duration::from_millis(self.udp_lost_player_ms.get())
    }

    fn udp_recently_closed(&self) -> Duration {
        Duration::from_millis(self.udp_recently_closed_ms.get())
    }

    fn udp_poll_interval(&self) -> Duration {
        Duration::from_millis(self.udp_poll_interval_ms.get())
    }
}

/// Why an endpoint could not start.
#[derive(Debug, thiserror::Error)]
pub enum EndpointError {
    /// The ZonePort plus `tcp.port_offset` is not a port.
    #[error("udp port {udp_port} has no tcp port: the sum with tcp.port_offset exceeds 65535")]
    PortOutOfRange {
        /// The configured ZonePort.
        udp_port: u16,
    },
    /// A socket could not be bound.
    #[error("cannot bind {addr}: {source}")]
    Bind {
        /// The address.
        addr: SocketAddr,
        /// What the system reported.
        #[source]
        source: io::Error,
    },
}

/// A non-negative integer fact as `u8`; out of range fails the build for `const` items.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "range checked by the assert above the cast"
)]
const fn fact_u8(value: i64) -> u8 {
    assert!(
        value >= 0 && value <= u8::MAX as i64,
        "fact out of u8 range"
    );
    value as u8
}

/// Whether two strings are equal, at compile time (for the fact assertions).
pub(crate) const fn str_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

//! What the UDP endpoint and the instances share about a link: its id, the outbound datagram
//! queue, and the connector that opens the UE connection of an accepted handshake.
//!
//! The connection is `ro_net_ue::UeConnection` (Task 30): the endpoint runs the NMT login on it and
//! then moves it, as it is, to the instance in [`UdpAttach`](crate::instance::UdpAttach), which
//! drives it every tick (Task 33).

use crate::instance::InstanceId;
use ro_net_ue::{InitialSequences, UeConnection};
use std::time::Instant;

/// Identity of one UDP link of an endpoint (one accepted handshake). It stays the same when the
/// client's address changes (K107 restart); outbound datagrams and inbound datagrams name it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct UdpLinkId(pub u64);

/// A datagram the instance wants sent, or the end of a link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutboundDatagram {
    /// Send `bytes` to the link's current address.
    Send {
        /// The link.
        link: UdpLinkId,
        /// A finished datagram (`ro_net_ue::finish_packet`).
        bytes: Vec<u8>,
    },
    /// The instance closed the connection: the endpoint forgets the link, and late datagrams from
    /// its address are dropped for `udp_recently_closed_ms`.
    Close {
        /// The link.
        link: UdpLinkId,
    },
    /// The client's PlayerController asked for the short connect timeout
    /// (`APlayerController::ServerShortTimeout`): from now on the link idles out after the
    /// engine's `ConnectionTimeout` instead of its `InitialConnectTimeout`
    /// (`UNetConnection::GetTimeoutValue`).
    ShortTimeout {
        /// The link.
        link: UdpLinkId,
    },
    /// Nothing to send: the mark of a measurement ([`super::LatencyProbe`]) behind the datagrams of
    /// its tick.
    LatencyMark {
        /// The instance measured.
        instance: InstanceId,
        /// When the marked datagram arrived.
        arrived: Instant,
    },
}

/// Opens the connection of an accepted handshake.
pub trait UdpConnector: Send + 'static {
    /// A new connection for the client `client_id` whose packets start at `sequences`.
    fn open(&mut self, client_id: u8, sequences: InitialSequences, now: Instant) -> UeConnection;
}

/// The production connector: a plain [`UeConnection`].
#[derive(Debug, Clone, Copy, Default)]
pub struct UeConnector;

impl UdpConnector for UeConnector {
    fn open(&mut self, client_id: u8, sequences: InitialSequences, now: Instant) -> UeConnection {
        UeConnection::new(client_id, sequences, now)
    }
}

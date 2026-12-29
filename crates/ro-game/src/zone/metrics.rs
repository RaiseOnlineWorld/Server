//! Metrics of the zone endpoints (spec 10 "queue depths and dropped packet counts", spec 16,
//! R-RUST-8). The handles are registered when an endpoint is bound, so they bind to the recorder
//! active then (production installs the global recorder at boot).
//!
//! - `ro_zone_tcp_connections{endpoint_id}`: open zone TCP connections
//! - `ro_zone_tcp_logins_total{endpoint_id, result}`: zone TCP logins, `accepted` or `refused`
//! - `ro_zone_tcp_frames_dropped_total{endpoint_id, reason}`: c2s frames dropped with the
//!   connection kept (`rate_limited`, `unknown_opcode`, `no_codec`)
//! - `ro_zone_tcp_outbound_queue_depth{endpoint_id}`: histogram of a connection's outbound queue
//!   depth, sampled at every inbound message
//! - `ro_zone_tcp_refused_total{endpoint_id, reason}`: connections closed at accept
//!   (`connection_limit`)
//! - `ro_source_refused_total{limit}`: connections and requests refused because their address holds or did
//!   too much: `zone_connections`, `zone_new_connections`, `udp_logins`, `udp_new_logins`,
//!   `udp_restarts`, `udp_handshakes` (the login's and the side services' limits count in the same series)
//! - `ro_zone_udp_links{endpoint_id, stage}`: links in their NMT `login` or `attached`
//! - `ro_zone_udp_dropped_total{endpoint_id, reason}`: datagrams dropped
//! - `ro_zone_udp_recv_errors_total{endpoint_id, kind}`: receive errors survived
//!   (`connection_reset`: a client's ICMP port unreachable on Windows, `other`)
//! - `ro_zone_udp_panics_total{endpoint_id}`: datagrams whose handling panicked; must stay 0
//! - `ro_zone_udp_bunches_refused_total{endpoint_id, reason}`: client bunches a UDP connection dropped
//!   while it stays open, by [`RefusedBunch`] (G-P8-36): `client_open`, `static_channel`, `before_open`,
//!   `partial_out_of_order`. The endpoint hands the counter into every connection it opens; it goes with
//!   the connection to its instance
//! - `ro_zone_udp_outbound_queue_depth{endpoint_id}`: histogram of the outbound datagram queue
//!   depth, sampled at every datagram sent from it
//! - `ro_net_bytes_total{carrier, direction}`: bytes of the zone game connections, `carrier` = `tcp`
//!   or `udp`, `direction` = `in` or `out`, over all endpoints; without the headers of the network, the
//!   handshake answers of the UDP endpoint, the login API and the side services

use crate::world::EndpointId;
use ::metrics::{Counter, Gauge, Histogram};
use ro_net_ue::{BunchRefusals, RefusedBunch};
use ro_util::source_places::SOURCE_REFUSED_TOTAL;
use std::sync::Arc;

const NET_BYTES: &str = "ro_net_bytes_total";
const TCP_CONNECTIONS: &str = "ro_zone_tcp_connections";
const TCP_LOGINS: &str = "ro_zone_tcp_logins_total";
const TCP_FRAMES_DROPPED: &str = "ro_zone_tcp_frames_dropped_total";
const TCP_OUTBOUND_DEPTH: &str = "ro_zone_tcp_outbound_queue_depth";
const TCP_REFUSED: &str = "ro_zone_tcp_refused_total";
const UDP_LINKS: &str = "ro_zone_udp_links";
const UDP_DROPPED: &str = "ro_zone_udp_dropped_total";
const UDP_RECV_ERRORS: &str = "ro_zone_udp_recv_errors_total";
const UDP_PANICS: &str = "ro_zone_udp_panics_total";
const UDP_BUNCHES_REFUSED: &str = "ro_zone_udp_bunches_refused_total";
const UDP_OUTBOUND_DEPTH: &str = "ro_zone_udp_outbound_queue_depth";

/// A count as a gauge or histogram value.
#[allow(
    clippy::cast_precision_loss,
    reason = "connection and queue counts are far below 2^52; the metrics API takes f64"
)]
pub(super) fn as_f64(count: usize) -> f64 {
    count as f64
}

/// The counter of one limit per address.
fn source_refused(limit: &'static str) -> Counter {
    ::metrics::counter!(SOURCE_REFUSED_TOTAL, "limit" => limit)
}

/// The byte counters of one carrier.
#[derive(Debug, Clone)]
pub(super) struct NetBytes {
    received: Counter,
    sent: Counter,
}

impl NetBytes {
    fn register(carrier: &'static str) -> Self {
        let bytes = |direction: &'static str| ::metrics::counter!(NET_BYTES, "carrier" => carrier, "direction" => direction);
        Self {
            received: bytes("in"),
            sent: bytes("out"),
        }
    }

    pub(super) fn received(&self, bytes: usize) {
        self.received
            .increment(u64::try_from(bytes).unwrap_or(u64::MAX));
    }

    pub(super) fn sent(&self, bytes: usize) {
        self.sent
            .increment(u64::try_from(bytes).unwrap_or(u64::MAX));
    }
}

/// The TCP endpoint's metric handles.
#[derive(Debug, Clone)]
pub(super) struct TcpMetrics {
    pub net: NetBytes,
    pub connections: Gauge,
    pub accepted: Counter,
    pub refused: Counter,
    pub rate_limited: Counter,
    pub unknown_opcode: Counter,
    pub no_codec: Counter,
    pub outbound_depth: Histogram,
    /// Connections closed at accept because the endpoint had `tcp_max_connections` open.
    pub over_limit: Counter,
    /// Connections closed at accept because their address held its share.
    pub source_connections: Counter,
    /// Connections closed at accept because their address opened too many.
    pub source_new: Counter,
}

impl TcpMetrics {
    pub(super) fn register(endpoint: EndpointId) -> Self {
        let id = endpoint.0.to_string();
        let dropped = |reason: &'static str| ::metrics::counter!(TCP_FRAMES_DROPPED, "endpoint_id" => id.clone(), "reason" => reason);
        Self {
            net: NetBytes::register("tcp"),
            connections: ::metrics::gauge!(TCP_CONNECTIONS, "endpoint_id" => id.clone()),
            accepted: ::metrics::counter!(TCP_LOGINS, "endpoint_id" => id.clone(), "result" => "accepted"),
            refused: ::metrics::counter!(TCP_LOGINS, "endpoint_id" => id.clone(), "result" => "refused"),
            rate_limited: dropped("rate_limited"),
            unknown_opcode: dropped("unknown_opcode"),
            no_codec: dropped("no_codec"),
            outbound_depth: ::metrics::histogram!(TCP_OUTBOUND_DEPTH, "endpoint_id" => id.clone()),
            over_limit: ::metrics::counter!(TCP_REFUSED, "endpoint_id" => id, "reason" => "connection_limit"),
            source_connections: source_refused("zone_connections"),
            source_new: source_refused("zone_new_connections"),
        }
    }
}

/// The counters of the client bunches the endpoint's UDP connections drop while they stay open, one per
/// [`RefusedBunch`] (G-P8-36). Registered with the endpoint, so counting neither allocates nor formats.
#[derive(Debug)]
pub(super) struct BunchRefusalCounters([(RefusedBunch, Counter); RefusedBunch::ALL.len()]);

impl BunchRefusalCounters {
    fn register(endpoint: &str) -> Self {
        Self(RefusedBunch::ALL.map(|reason| {
            let counter = ::metrics::counter!(UDP_BUNCHES_REFUSED, "endpoint_id" => endpoint.to_owned(), "reason" => reason.as_str());
            // Registered at zero, so a dashboard shows the series before the first refusal.
            counter.absolute(0);
            (reason, counter)
        }))
    }
}

impl BunchRefusals for BunchRefusalCounters {
    fn refused(&self, reason: RefusedBunch) {
        if let Some((_, counter)) = self.0.iter().find(|(r, _)| *r == reason) {
            counter.increment(1);
        }
    }
}

/// The UDP endpoint's metric handles.
#[derive(Debug, Clone)]
pub(super) struct UdpMetrics {
    pub net: NetBytes,
    pub login_links: Gauge,
    pub attached_links: Gauge,
    /// A datagram of an unknown address the handshake ignored (malformed, rate-limited restart).
    pub dropped_unknown: Counter,
    /// A late datagram of a recently closed link.
    pub dropped_recently_closed: Counter,
    /// An accepted handshake over the pending-link limit.
    pub dropped_pending_full: Counter,
    /// A datagram of a link whose attach is still being delivered.
    pub dropped_attaching: Counter,
    /// A datagram over its link's limit.
    pub dropped_flood: Counter,
    /// An outbound datagram for a link the endpoint no longer has.
    pub dropped_unknown_link: Counter,
    pub recv_connection_reset: Counter,
    pub recv_other: Counter,
    /// Datagrams whose handling panicked.
    pub panics: Counter,
    /// Handed into every connection the endpoint opens (G-P8-36).
    pub refused_bunches: Arc<BunchRefusalCounters>,
    /// An accepted handshake whose address has its share of links in their login.
    pub source_logins: Counter,
    /// An accepted handshake whose address opened too many links.
    pub source_new: Counter,
    /// A datagram of an unknown address that was sent enough RestartHandshakes.
    pub source_restarts: Counter,
    /// A handshake datagram of an address without a link that sent enough of them (P9-596).
    pub source_handshakes: Counter,
    pub outbound_depth: Histogram,
}

impl UdpMetrics {
    pub(super) fn register(endpoint: EndpointId) -> Self {
        let id = endpoint.0.to_string();
        let dropped = |reason: &'static str| ::metrics::counter!(UDP_DROPPED, "endpoint_id" => id.clone(), "reason" => reason);
        let recv_error = |kind: &'static str| {
            let counter =
                ::metrics::counter!(UDP_RECV_ERRORS, "endpoint_id" => id.clone(), "kind" => kind);
            // Registered at zero, so a dashboard shows the series before the first error.
            counter.absolute(0);
            counter
        };
        Self {
            net: NetBytes::register("udp"),
            login_links: ::metrics::gauge!(UDP_LINKS, "endpoint_id" => id.clone(), "stage" => "login"),
            attached_links: ::metrics::gauge!(UDP_LINKS, "endpoint_id" => id.clone(), "stage" => "attached"),
            dropped_unknown: dropped("unknown_address"),
            dropped_recently_closed: dropped("recently_closed"),
            dropped_pending_full: dropped("pending_full"),
            dropped_attaching: dropped("attaching"),
            dropped_flood: dropped("flood"),
            dropped_unknown_link: dropped("unknown_link"),
            recv_connection_reset: recv_error("connection_reset"),
            recv_other: recv_error("other"),
            panics: ::metrics::counter!(UDP_PANICS, "endpoint_id" => id.clone()),
            refused_bunches: Arc::new(BunchRefusalCounters::register(&id)),
            source_logins: source_refused("udp_logins"),
            source_new: source_refused("udp_new_logins"),
            source_restarts: source_refused("udp_restarts"),
            source_handshakes: source_refused("udp_handshakes"),
            outbound_depth: ::metrics::histogram!(UDP_OUTBOUND_DEPTH, "endpoint_id" => id),
        }
    }
}

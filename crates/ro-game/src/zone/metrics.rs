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
//! - `ro_zone_udp_links{endpoint_id, stage}`: links in their NMT `login` or `attached`
//! - `ro_zone_udp_dropped_total{endpoint_id, reason}`: datagrams dropped
//! - `ro_zone_udp_recv_errors_total{endpoint_id, kind}`: receive errors survived
//!   (`connection_reset`: a client's ICMP port unreachable on Windows, `other`)
//! - `ro_zone_udp_outbound_queue_depth{endpoint_id}`: histogram of the outbound datagram queue
//!   depth, sampled at every datagram sent from it

use crate::world::EndpointId;
use ::metrics::{Counter, Gauge, Histogram};

const TCP_CONNECTIONS: &str = "ro_zone_tcp_connections";
const TCP_LOGINS: &str = "ro_zone_tcp_logins_total";
const TCP_FRAMES_DROPPED: &str = "ro_zone_tcp_frames_dropped_total";
const TCP_OUTBOUND_DEPTH: &str = "ro_zone_tcp_outbound_queue_depth";
const TCP_REFUSED: &str = "ro_zone_tcp_refused_total";
const UDP_LINKS: &str = "ro_zone_udp_links";
const UDP_DROPPED: &str = "ro_zone_udp_dropped_total";
const UDP_RECV_ERRORS: &str = "ro_zone_udp_recv_errors_total";
const UDP_OUTBOUND_DEPTH: &str = "ro_zone_udp_outbound_queue_depth";

/// A count as a gauge or histogram value.
#[allow(
    clippy::cast_precision_loss,
    reason = "connection and queue counts are far below 2^52; the metrics API takes f64"
)]
pub(super) fn as_f64(count: usize) -> f64 {
    count as f64
}

/// The TCP endpoint's metric handles.
#[derive(Debug, Clone)]
pub(super) struct TcpMetrics {
    pub connections: Gauge,
    pub accepted: Counter,
    pub refused: Counter,
    pub rate_limited: Counter,
    pub unknown_opcode: Counter,
    pub no_codec: Counter,
    pub outbound_depth: Histogram,
    /// Connections closed at accept because the endpoint had `tcp_max_connections` open.
    pub over_limit: Counter,
}

impl TcpMetrics {
    pub(super) fn register(endpoint: EndpointId) -> Self {
        let id = endpoint.0.to_string();
        let dropped = |reason: &'static str| ::metrics::counter!(TCP_FRAMES_DROPPED, "endpoint_id" => id.clone(), "reason" => reason);
        Self {
            connections: ::metrics::gauge!(TCP_CONNECTIONS, "endpoint_id" => id.clone()),
            accepted: ::metrics::counter!(TCP_LOGINS, "endpoint_id" => id.clone(), "result" => "accepted"),
            refused: ::metrics::counter!(TCP_LOGINS, "endpoint_id" => id.clone(), "result" => "refused"),
            rate_limited: dropped("rate_limited"),
            unknown_opcode: dropped("unknown_opcode"),
            no_codec: dropped("no_codec"),
            outbound_depth: ::metrics::histogram!(TCP_OUTBOUND_DEPTH, "endpoint_id" => id.clone()),
            over_limit: ::metrics::counter!(TCP_REFUSED, "endpoint_id" => id, "reason" => "connection_limit"),
        }
    }
}

/// The UDP endpoint's metric handles.
#[derive(Debug, Clone)]
pub(super) struct UdpMetrics {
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
            outbound_depth: ::metrics::histogram!(UDP_OUTBOUND_DEPTH, "endpoint_id" => id),
        }
    }
}

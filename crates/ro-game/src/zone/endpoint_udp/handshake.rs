//! The handshake of the UDP endpoint: what an accepted one opens or moves, and the limits per client
//! address on new links and on links in their login (`source_gate.rs`). Only here an address is proven,
//! by the cookie it sent back.

use super::links::{Closed, Link, LinkState};
use super::{Endpoint, send};
use crate::violation_log::ViolationLog;
use crate::zone::udp_conn::{UdpConnector, UdpLinkId};
use crate::zone::udp_login::{LOGIN_RECEIVE_BYTES, LoginLink};
use ro_net_ue::HandshakeOutcome;
use ro_protocol::wire_dump::Peer;
use ro_util::source_places::{NoPlaceReason, Place};
use std::net::SocketAddr;
use std::time::{Duration, Instant};

/// How long a link's address must have been quiet before a restarted handshake may move the link (P9-598,
/// guessed): a real change of address silences the old one, so a restart while the old address is still heard
/// is somebody else showing the cookie (it travels in clear). The client repeats its RestartResponse until it is
/// answered, so a real move waits this long at most. The same quiet makes the link's client id an awaited one for
/// the RestartHandshake budget (P9-597).
pub(super) const RESTART_QUIET: Duration = Duration::from_secs(2);

impl<C: UdpConnector> Endpoint<C> {
    /// A handshake datagram, or a connection datagram of an address without link (K107).
    pub(super) async fn on_handshake(&mut self, from: SocketAddr, bytes: &[u8], now: Instant) {
        let awaited = &self.awaited;
        match self
            .handshake
            .on_packet_awaiting(from, bytes, |id| awaited.contains(&id))
        {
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
                    if !self.on_restart(from, cookie, client_id, now) {
                        // No connection to move: no Ack, the client starts over.
                        return;
                    }
                } else {
                    let replaced = self.by_addr.get(&from).copied();
                    if replaced
                        .and_then(|id| self.links.get(&id))
                        .is_some_and(|l| l.cookie == cookie)
                    {
                        // The client repeated its Response: our Ack was lost.
                        send(&self.socket, from, &ack).await;
                        return;
                    }
                    let Some(sequences) = sequences else {
                        return;
                    };
                    // Without an Ack the client repeats its Response, so a refused one tries again.
                    if !self.new_links.admit(from.ip(), now) {
                        tracing::debug!(%from, "too many new links of the address; handshake dropped");
                        return;
                    }
                    let Some(place) = self.login_place(from, now) else {
                        return;
                    };
                    if let Some(id) = replaced {
                        // A new connection from the same address replaces the old one.
                        self.close_link(id, now, Closed::ByEndpoint("replaced by a new handshake"));
                    }
                    let mut conn = self.connector.open(client_id, sequences, now);
                    // Its refused bunches are counted by this endpoint, also once it is attached (G-P8-36).
                    conn.set_refusal_counter(self.metrics.refused_bunches.clone());
                    // The connection's own limit comes with the login (`attach.rs`).
                    conn.set_receive_limit(LOGIN_RECEIVE_BYTES);
                    let id = UdpLinkId(self.next_link);
                    self.next_link = self.next_link.wrapping_add(1);
                    self.links.insert(
                        id,
                        Link {
                            addr: from,
                            cookie,
                            client_id,
                            last_seen: now,
                            short_timeout: false,
                            inbound: self.limits.udp_inbound.bucket(),
                            violations: ViolationLog::default(),
                            reports: Default::default(),
                            state: LinkState::Login(LoginLink::new(
                                Box::new(conn),
                                now,
                                place,
                                self.wire.tap(Peer::Link(id.0)),
                            )),
                        },
                    );
                    self.by_addr.insert(from, id);
                    self.by_cookie.insert(cookie, id);
                    self.recently_closed.remove(&from);
                    tracing::debug!(%from, link = id.0, "udp link opened");
                }
                send(&self.socket, from, &ack).await;
            }
        }
    }

    /// A place for a new link in its login; the refusal is counted, and logged once a minute.
    fn login_place(&self, from: SocketAddr, now: Instant) -> Option<Place> {
        match self.logins.enter(from.ip(), now) {
            Ok(place) => Some(place),
            Err(no_place) => {
                let (counter, reason) = match no_place.reason {
                    NoPlaceReason::Full => {
                        (&self.metrics.dropped_pending_full, "the endpoint is full")
                    }
                    NoPlaceReason::Source => {
                        (&self.metrics.source_logins, "the address holds its share")
                    }
                };
                counter.increment(1);
                if let Some(repeats) = no_place.log {
                    tracing::warn!(%from, reason, repeats, "too many links in their login; handshake dropped");
                }
                None
            }
        }
    }

    /// A restarted handshake: the client's address changed; its link moves to `from`, with the client
    /// id of this handshake (G-P8-11 (b)). `false` when no link has the cookie, or when the link's address was
    /// heard within [`RESTART_QUIET`] (P9-598).
    pub(super) fn on_restart(
        &mut self,
        from: SocketAddr,
        cookie: [u8; 20],
        client_id: u8,
        now: Instant,
    ) -> bool {
        let Some(id) = self
            .by_cookie
            .get(&cookie)
            .copied()
            .filter(|id| self.links.contains_key(id))
        else {
            tracing::debug!(%from, "restart for a connection that no longer exists");
            return false;
        };
        // P9-598: the old address is still heard, so this is not the client moving.
        if let Some(link) = self.links.get(&id)
            && link.addr != from
            && now.saturating_duration_since(link.last_seen) < RESTART_QUIET
        {
            tracing::debug!(%from, link = id.0, "restart refused: the link's address is still heard");
            return false;
        }
        if let Some(other) = self.by_addr.get(&from).copied().filter(|o| *o != id) {
            self.close_link(other, now, Closed::ByEndpoint("replaced by a moved link"));
        }
        if let Some(link) = self.links.get_mut(&id) {
            let old = link.addr;
            self.by_addr.remove(&old);
            link.addr = from;
            link.last_seen = now;
            link.client_id = client_id;
            // An attached connection learns it from the link's next datagram (`InstanceInput::Udp`).
            if let LinkState::Login(login) = &mut link.state {
                login.conn.set_client_id(client_id);
            }
            self.by_addr.insert(from, id);
            if let Some(repeats) = self.lines.due("moved", now) {
                tracing::info!(link = id.0, %old, new = %from, repeats, "udp link moved to a new address");
            }
        }
        true
    }
}

//! The links of the UDP endpoint: where each one stands, the sweep that ends the silent ones, and what
//! follows the end of a link.
//!
//! **A player without a link leaves (Phase 8 Task 4, G-P8-11 (c)).** The GuidHash of a login is used up
//! by its first link, so a player whose link has ended cannot get another one without a new zone login.
//! Its TCP connection may stay open all the same (a client that hangs, or one that ended the link on
//! purpose), and the character would stand in the world for ever. So, `udp_lost_player_ms` (30 s, K275) after the
//! endpoint last heard from the link, it reports the leave of that admission: the ordinary leave with
//! its final save. The leave of an admission that has ended already changes nothing.

use super::{Endpoint, MAX_RECENTLY_CLOSED, send};
use crate::instance::{InstanceHandle, InstanceInput, LeaveReason};
use crate::violation_log::ViolationLog;
use crate::world::AdmissionId;
use crate::zone::metrics::as_f64;
use crate::zone::udp_conn::{UdpConnector, UdpLinkId};
use crate::zone::udp_login::LoginLink;
use crate::zone::violation_report::ViolationReports;
use ro_net_ue::UeConnection;
use ro_util::{CharacterId, TrafficBucket};
use std::net::SocketAddr;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Instant;
use tracing::Instrument;

/// Where a link stands.
#[derive(Debug)]
pub(super) enum LinkState {
    /// The NMT login runs at the endpoint.
    Login(LoginLink),
    /// The attach waits for room in a full instance queue; datagrams are dropped meanwhile.
    Attaching {
        instance: InstanceHandle,
        character: CharacterId,
        admission: AdmissionId,
    },
    /// The connection belongs to the instance; datagrams go there.
    Attached {
        instance: InstanceHandle,
        character: CharacterId,
        admission: AdmissionId,
    },
}

impl LinkState {
    /// The character that owns the link, once its login is through.
    pub(super) fn character(&self) -> Option<CharacterId> {
        match self {
            Self::Login(_) => None,
            Self::Attaching { character, .. } | Self::Attached { character, .. } => {
                Some(*character)
            }
        }
    }
}

impl LinkState {
    /// Where a violation of the link counts: its instance and the login that owns it. `None` before the
    /// login is through.
    pub(super) fn owner(&self) -> Option<(&InstanceHandle, (CharacterId, AdmissionId))> {
        match self {
            Self::Login(_) => None,
            Self::Attaching {
                instance,
                character,
                admission,
            }
            | Self::Attached {
                instance,
                character,
                admission,
            } => Some((instance, (*character, *admission))),
        }
    }
}

/// One accepted handshake.
#[derive(Debug)]
pub(super) struct Link {
    pub(super) addr: SocketAddr,
    /// The authorised cookie; a restarted handshake names it to move the link.
    pub(super) cookie: [u8; 20],
    /// The client id of the last handshake.
    pub(super) client_id: u8,
    pub(super) last_seen: Instant,
    /// The client's PlayerController asked for the short connect timeout (`ServerShortTimeout`):
    /// the link idles out after `udp_idle_timeout_ms` (ConnectionTimeout) instead of
    /// `udp_login_timeout_ms` (InitialConnectTimeout), as `UNetConnection::GetTimeoutValue` does.
    pub(super) short_timeout: bool,
    /// What the client may still send ([`crate::zone::EndpointLimits::udp_inbound`]).
    pub(super) inbound: TrafficBucket,
    /// The violations the endpoint saw on the link.
    pub(super) violations: ViolationLog,
    /// Those that were reported to the instance.
    pub(super) reports: ViolationReports,
    pub(super) state: LinkState,
}

/// A player whose link has ended.
#[derive(Debug)]
pub(super) struct LostPlayer {
    instance: InstanceHandle,
    character: CharacterId,
    /// When the endpoint last heard from the link.
    last_seen: Instant,
}

/// Who ended a link.
#[derive(Debug, Clone, Copy)]
pub(super) enum Closed {
    /// The endpoint (timeout, replacement, refused login): the owning instance is told.
    ByEndpoint(&'static str),
    /// The instance itself (outbound `Close`) or its end (closed queue): nobody to tell.
    ByInstance(&'static str),
}

impl<C: UdpConnector> Endpoint<C> {
    /// Polls the connections of links in their login, ends links that timed out, lets the players
    /// without a link leave, forgets old closed addresses and publishes the link gauges.
    pub(super) async fn on_poll(&mut self) {
        let now = self.clock.now();
        self.floods.flush(now);
        let login_timeout = self.limits.udp_login_timeout();
        let idle_timeout = self.limits.udp_idle_timeout();
        let deadline = self.limits.udp_login_deadline();
        let mut expired = Vec::new();
        let mut transmit = Vec::new();
        let (mut logging_in, mut attached) = (0usize, 0usize);
        self.awaited.clear();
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
                    if now.saturating_duration_since(login.since) >= deadline {
                        expired.push((*id, "login timed out"));
                        continue;
                    }
                    // A stranger's bytes shaped this connection: a panic costs its link only, and only
                    // once.
                    let Some(datagrams) = guarded_transmit(&mut login.conn, now) else {
                        self.metrics.panics.increment(1);
                        expired.push((*id, "panic"));
                        continue;
                    };
                    logging_in = logging_in.saturating_add(1);
                    for datagram in datagrams {
                        transmit.push((link.addr, datagram));
                    }
                }
                LinkState::Attaching { .. } | LinkState::Attached { .. } => {
                    attached = attached.saturating_add(1);
                    if now.saturating_duration_since(link.last_seen)
                        >= super::handshake::RESTART_QUIET
                    {
                        self.awaited.insert(link.client_id);
                    }
                }
            }
        }
        for (addr, datagram) in &transmit {
            send(&self.socket, *addr, datagram).await;
        }
        for (id, why) in expired {
            self.close_link(id, now, Closed::ByEndpoint(why));
        }
        self.end_lost_players(now);
        let window = self.limits.udp_recently_closed();
        self.recently_closed
            .retain(|_, at| now.saturating_duration_since(*at) < window);
        self.metrics.login_links.set(as_f64(logging_in));
        self.metrics.attached_links.set(as_f64(attached));
    }

    /// Reports the leave of every player that has been without a link for `udp_lost_player_ms` (K275).
    fn end_lost_players(&mut self, now: Instant) {
        let timeout = self.limits.udp_lost_player();
        let due = self
            .lost
            .extract_if(|_, lost| now.saturating_duration_since(lost.last_seen) >= timeout);
        for (admission, lost) in due {
            tracing::info!(
                character_id = lost.character.0,
                admission = admission.get(),
                "player without a udp link leaves"
            );
            deliver(
                lost.instance,
                InstanceInput::PlayerLeave {
                    character: lost.character,
                    admission,
                    reason: LeaveReason::Disconnected,
                },
            );
        }
    }

    /// Forgets a link; late datagrams from its address are dropped for a while. A link the
    /// endpoint closes while an instance owns (or is about to own) its connection is reported to
    /// that instance as [`InstanceInput::UdpDetached`]; its player leaves later (module
    /// documentation).
    pub(super) fn close_link(&mut self, id: UdpLinkId, now: Instant, closed: Closed) {
        let Some(link) = self.links.remove(&id) else {
            return;
        };
        if self.by_addr.get(&link.addr) == Some(&id) {
            self.by_addr.remove(&link.addr);
        }
        if self.by_cookie.get(&link.cookie) == Some(&id) {
            self.by_cookie.remove(&link.cookie);
        }
        if self.recently_closed.len() < MAX_RECENTLY_CLOSED {
            self.recently_closed.insert(link.addr, now);
        }
        let why = match closed {
            Closed::ByEndpoint(why) | Closed::ByInstance(why) => why,
        };
        tracing::debug!(link = id.0, addr = %link.addr, why, "udp link closed");
        let (LinkState::Attaching {
            instance,
            character,
            admission,
        }
        | LinkState::Attached {
            instance,
            character,
            admission,
        }) = link.state
        else {
            return;
        };
        let lost = LostPlayer {
            instance: instance.clone(),
            character,
            last_seen: link.last_seen,
        };
        self.lost.insert(admission, lost);
        if matches!(closed, Closed::ByEndpoint(_)) {
            detach(instance, character, id);
        }
    }
}

/// What `conn` has to send; `None` when that panicked. The bytes of a stranger shaped the connection, and
/// this task must not end by them (module `endpoint_udp`).
pub(super) fn guarded_transmit(conn: &mut UeConnection, now: Instant) -> Option<Vec<Vec<u8>>> {
    catch_unwind(AssertUnwindSafe(|| conn.poll_transmit(now))).ok()
}

/// Tells `instance` that the link of `character` is gone.
pub(super) fn detach(instance: InstanceHandle, character: CharacterId, link: UdpLinkId) {
    deliver(instance, InstanceInput::UdpDetached { character, link });
}

/// Sends a lifecycle message: with `send().await` in its own task, so a full queue delays it but never
/// drops it, and the socket task never waits for it.
fn deliver(instance: InstanceHandle, input: InstanceInput) {
    tokio::spawn(
        async move {
            // A closed queue means the instance has ended: nobody owns the connection any more.
            let _ = instance.tx.send(input).await;
        }
        .in_current_span(),
    );
}

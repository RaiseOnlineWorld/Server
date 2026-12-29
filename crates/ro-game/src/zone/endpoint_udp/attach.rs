//! The attach of a UDP link: World resolves the GuidHash of its NMT_Login in a spawned task, the
//! answer comes back to the socket task as an [`Event`], and the connection moves to the instance
//! as [`InstanceInput::UdpAttach`]. The socket never waits for World or for a full instance queue.

use super::links::{Closed, LinkState, detach, guarded_transmit};
use super::{Endpoint, send};
use crate::instance::{InstanceHandle, InstanceInput, UdpAttach};
use crate::violation::{Severity, ViolationKind};
use crate::world::{AdmissionId, UdpAdmission, WorldError};
use crate::zone::udp_conn::{UdpConnector, UdpLinkId};
use crate::zone::udp_login::{LoginStage, UdpCredential};
use ro_util::CharacterId;
use std::time::Instant;
use tokio::sync::mpsc::error::TrySendError;
use tracing::Instrument;

/// An answer for the socket task from a task it spawned.
pub(super) enum Event {
    /// World resolved the GuidHash of a link.
    Resolved {
        link: UdpLinkId,
        result: Result<UdpAdmission, WorldError>,
    },
    /// An attach that waited for a full instance queue was delivered (or the instance ended).
    AttachDone {
        link: UdpLinkId,
        delivered: bool,
        instance: InstanceHandle,
        character: CharacterId,
        admission: AdmissionId,
    },
}

impl<C: UdpConnector> Endpoint<C> {
    /// Asks World for the GuidHash's admission without blocking the socket. World compares the source
    /// address of the link's login datagram with the login of a GM's session (K309 (6)).
    pub(super) fn resolve(&self, link: UdpLinkId, credential: UdpCredential) {
        let world = self.world.clone();
        let events = self.events_tx.clone();
        let endpoint = self.endpoint;
        let peer = self.links.get(&link).map(|entry| entry.addr.ip());
        tokio::spawn(
            async move {
                let UdpCredential { guid_hash, claimed } = credential;
                let result = world
                    .resolve_udp_login_as(endpoint, guid_hash.as_str(), claimed, peer)
                    .await;
                // The endpoint is gone only at shutdown.
                let _ = events.send(Event::Resolved { link, result }).await;
            }
            .in_current_span(),
        );
    }

    pub(super) async fn on_event(&mut self, event: Event) {
        let now = self.clock.now();
        match event {
            Event::Resolved { link, result } => self.on_resolved(link, result, now).await,
            Event::AttachDone {
                link,
                delivered,
                instance,
                character,
                admission,
            } => {
                let attaching = self
                    .links
                    .get(&link)
                    .is_some_and(|entry| matches!(entry.state, LinkState::Attaching { .. }));
                if !attaching {
                    // The link closed while the attach waited. If the endpoint closed it,
                    // `close_link` sent a `UdpDetached` already, but from another task than this
                    // attach: it may have reached the instance first, where it named no connection
                    // and was ignored. This one follows the delivered attach, so the instance
                    // always hears of the close; it may be the second (`UdpDetached` doc).
                    if delivered {
                        detach(instance, character, link);
                    }
                    return;
                }
                if !delivered {
                    self.close_link(link, now, Closed::ByInstance("instance has ended"));
                } else if let Some(entry) = self.links.get_mut(&link) {
                    entry.state = LinkState::Attached {
                        instance,
                        character,
                        admission,
                    };
                }
            }
        }
    }

    /// Ends the login of link `id` as the engine ends a refused one (P9-509): the close reason and `NMT_Failure`
    /// leave before the close ([`crate::zone::udp_login`]'s `tell_refusal`).
    async fn refuse_login(&mut self, id: UdpLinkId, now: Instant) {
        let mut outgoing = None;
        if let Some(link) = self.links.get_mut(&id) {
            let addr = link.addr;
            if let LinkState::Login(login) = &mut link.state {
                login.tell_refusal();
                outgoing = Some((addr, guarded_transmit(&mut login.conn, now)));
            }
        }
        match outgoing {
            Some((addr, Some(datagrams))) => {
                for datagram in datagrams {
                    send(&self.socket, addr, &datagram).await;
                }
            }
            Some((_, None)) => self.metrics.panics.increment(1),
            None => {}
        }
        self.close_link(id, now, Closed::ByEndpoint("login refused"));
    }

    async fn on_resolved(
        &mut self,
        id: UdpLinkId,
        result: Result<UdpAdmission, WorldError>,
        now: Instant,
    ) {
        let Some(link) = self.links.get_mut(&id) else {
            // The link timed out or was replaced meanwhile.
            return;
        };
        let resolving = matches!(
            &link.state,
            LinkState::Login(login) if login.stage == LoginStage::Resolving
        );
        if !resolving {
            return;
        }
        let admission = match result {
            Ok(admission) => admission,
            Err(WorldError::IdentityMismatch) => {
                let violation = (
                    ViolationKind::UnexpectedMessage,
                    Severity::High,
                    "udp login user id is not the session's account",
                );
                self.record(id, violation, now);
                self.refuse_login(id, now).await;
                return;
            }
            Err(error) => {
                // WorldError never carries a credential value (R-SEC-1).
                if let Some(repeats) = self.lines.due("login", now) {
                    tracing::info!(link = id.0, %error, repeats, "zone udp login refused");
                }
                self.refuse_login(id, now).await;
                return;
            }
        };
        let addr = link.addr;
        let UdpAdmission {
            character,
            admission: admission_id,
            instance,
            ..
        } = admission;
        let attaching = LinkState::Attaching {
            instance: instance.clone(),
            character,
            admission: admission_id,
        };
        let LinkState::Login(mut login) = std::mem::replace(&mut link.state, attaching) else {
            return;
        };
        login
            .conn
            .set_receive_limit(self.limits.udp_receive_bytes_per_connection.get());
        // What the connection still has to send leaves before it changes owner.
        let Some(datagrams) = guarded_transmit(&mut login.conn, now) else {
            self.metrics.panics.increment(1);
            self.close_link(id, now, Closed::ByInstance("panic"));
            return;
        };
        for datagram in datagrams {
            send(&self.socket, addr, &datagram).await;
        }
        let attach = InstanceInput::UdpAttach(Box::new(UdpAttach {
            character,
            admission: admission_id,
            link: id,
            addr,
            conn: login.conn,
            out: self.out_tx.clone(),
        }));
        let attached = match instance.tx.try_send(attach) {
            Ok(()) => Some(true),
            Err(TrySendError::Full(attach)) => {
                // Delivered outside the socket task; datagrams are dropped until it lands.
                let events = self.events_tx.clone();
                let handle = instance.clone();
                tokio::spawn(async move {
                    let delivered = handle.tx.send(attach).await.is_ok();
                    let _ = events
                        .send(Event::AttachDone {
                            link: id,
                            delivered,
                            instance: handle,
                            character,
                            admission: admission_id,
                        })
                        .await;
                });
                None
            }
            Err(TrySendError::Closed(_)) => Some(false),
        };
        tracing::info!(
            link = id.0,
            character_id = character.0,
            instance_id = instance.id.0,
            admission = admission_id.get(),
            "zone udp login handed to the instance"
        );
        match attached {
            Some(true) => {
                if let Some(link) = self.links.get_mut(&id) {
                    link.state = LinkState::Attached {
                        instance,
                        character,
                        admission: admission_id,
                    };
                }
            }
            Some(false) => self.close_link(id, now, Closed::ByInstance("instance has ended")),
            None => {}
        }
    }
}

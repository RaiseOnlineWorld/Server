//! The attach of a UDP link: World resolves the GuidHash of its NMT_Login in a spawned task, the
//! answer comes back to the socket task as an [`Event`], and the connection moves to the instance
//! as [`InstanceInput::UdpAttach`]. The socket never waits for World or for a full instance queue.

use super::{Closed, Endpoint, LinkState, detach, send};
use crate::instance::{InstanceHandle, InstanceInput, UdpAttach};
use crate::world::{UdpAdmission, WorldError};
use crate::zone::udp_conn::{UdpConnector, UdpLinkId};
use crate::zone::udp_login::LoginStage;
use ro_util::CharacterId;
use ro_util::credential::GuidHash;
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
    },
}

impl<C: UdpConnector> Endpoint<C> {
    /// Asks World for the GuidHash's admission without blocking the socket.
    pub(super) fn resolve(&self, link: UdpLinkId, guid_hash: GuidHash) {
        let world = self.world.clone();
        let events = self.events_tx.clone();
        let endpoint = self.endpoint;
        tokio::spawn(
            async move {
                let result = world.resolve_udp_login(endpoint, guid_hash.as_str()).await;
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
            } => {
                let attaching = self
                    .links
                    .get(&link)
                    .is_some_and(|entry| matches!(entry.state, LinkState::Attaching { .. }));
                if !attaching {
                    // The link closed while the attach waited; close_link could not reach the
                    // instance then, because the connection was not there yet.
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
                    };
                }
            }
        }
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
            Err(error) => {
                // WorldError never carries a credential value (R-SEC-1).
                tracing::info!(link = id.0, %error, "zone udp login refused");
                self.close_link(id, now, Closed::ByEndpoint("login refused"));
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
        };
        let LinkState::Login(mut login) = std::mem::replace(&mut link.state, attaching) else {
            return;
        };
        // What the connection still has to send leaves before it changes owner.
        for datagram in login.conn.poll_transmit(now) {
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
                    };
                }
            }
            Some(false) => self.close_link(id, now, Closed::ByInstance("instance has ended")),
            None => {}
        }
    }
}

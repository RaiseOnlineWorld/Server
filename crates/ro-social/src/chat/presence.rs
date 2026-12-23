//! Where the players are, as World tells the chat task (Phase 2 Task 30; Task 18 review M-1, M-2).
//!
//! World announces every admission to a channel (a login, a zone change, a channel change) and
//! every leave (a logout, a kick or ban, a lost connection). The server wiring forwards them through
//! the [`PresenceSink`]; ro-social imports nothing of ro-game (R-ARCH-5).
//!
//! - **Online.** The bound socket of the character follows it: its identity takes the new zone
//!   and instance, so whispers (by character) and the Yell and Say scopes follow the player.
//!   Every unbound socket whose last `ClientRegistration` names that zone is looked up again
//!   through the directory: a registration the client re-sent before World admitted the player (a
//!   zone change, or a reconnect after a server restart while the player logs in again) binds
//!   then, without a timer (M-2). The lookup applies the binding rules again (K128); the update
//!   itself binds nothing.
//! - **Offline.** The character's socket loses its binding: its lines are refused as unbound and
//!   nobody reaches it (M-1, kick and ban included). The socket stays open; its last registration
//!   is checked again at the player's next admission.
//! - **Lost updates.** When the forwarder could not keep up ([`PresenceSink::resync`]), every
//!   socket with a registration is looked up again.
//! - **Lookups in flight** (review I-1): every update makes the answer of a lookup still in flight
//!   stale, and the socket is looked up again after it: an answer World gave before a kick cannot
//!   bind the kicked player's socket after it.
//! - **Re-checks** (review M-1): a re-check the server starts is not a client input; a mismatch it
//!   finds is not recorded again. A socket a newer one took over is never re-checked (review I-2).
//! - **Scope** (review M-2): an admission re-checks only the sockets of the admitted player's
//!   address, when World knows it (K128 binds by address anyway).

use std::net::IpAddr;

use socketioxide::socket::Sid;
use tokio::sync::mpsc;

use super::{ChatTask, Command, SERVICE, deliver};

/// A change of where a character plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PresenceUpdate {
    /// The character id.
    pub character: i64,
    /// Where it plays now.
    pub presence: Presence,
}

/// Where a character plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    /// Admitted to a channel.
    Online {
        /// The channel's wire zone number (channel n of zone M is M + n - 1): what the client's
        /// `ClientRegistration.zoneID` names.
        zone_number: i32,
        /// The channel's instance: the scope of Yell (K126).
        instance: u32,
        /// The address the player's zone login came from, when known: only the chat sockets of
        /// that address can be bound to it (K128), so only they are looked up again.
        peer: Option<IpAddr>,
    },
    /// Not in the game any more.
    Offline,
}

/// Where the server wiring hands World's presence updates to the chat task. Both calls wait for
/// room in the chat task's queue (lifecycle commands, never dropped); after the chat task ended
/// they do nothing.
#[derive(Debug, Clone)]
pub struct PresenceSink {
    pub(super) tx: mpsc::WeakSender<Command>,
}

impl PresenceSink {
    /// Hands `update` to the chat task.
    pub async fn update(&self, update: PresenceUpdate) {
        if let Some(tx) = self.tx.upgrade() {
            deliver(&tx, Command::Presence(update)).await;
        }
    }

    /// Tells the chat task that updates were lost: it looks every registered socket up again.
    pub async fn resync(&self) {
        if let Some(tx) = self.tx.upgrade() {
            deliver(&tx, Command::Resync).await;
        }
    }
}

impl ChatTask {
    pub(super) fn presence(&mut self, update: PresenceUpdate) {
        // First: the answers in flight predate this update (the lookups this update starts
        // below do not).
        self.invalidate_lookups();
        let character = update.character;
        match update.presence {
            Presence::Online {
                zone_number,
                instance,
                peer,
            } => {
                if let Some(identity) = self
                    .by_character
                    .get(&character)
                    .and_then(|sid| self.sockets.get_mut(sid))
                    .and_then(|entry| entry.identity.as_mut())
                {
                    identity.zone_number = zone_number;
                    identity.instance = instance;
                    identity.transfer_to = None;
                    tracing::debug!(
                        service = SERVICE,
                        character_id = character,
                        zone = zone_number,
                        "chat binding follows the player"
                    );
                }
                let waiting: Vec<Sid> = self
                    .sockets
                    .iter()
                    .filter(|(_, entry)| {
                        entry.identity.is_none()
                            && entry.lookup.is_none()
                            && peer.is_none_or(|ip| entry.handshake.peer().ip() == ip)
                            && entry
                                .last_registration
                                .as_ref()
                                .is_some_and(|r| r.zone_id.as_i64() == Some(zone_number.into()))
                    })
                    .map(|(sid, _)| *sid)
                    .collect();
                for sid in waiting {
                    tracing::debug!(
                        service = SERVICE,
                        %sid,
                        zone = zone_number,
                        "chat registration checked again at an admission"
                    );
                    self.recheck(sid);
                }
            }
            Presence::Offline => {
                if let Some(sid) = self.by_character.get(&character).copied() {
                    self.unbind(sid);
                    tracing::debug!(
                        service = SERVICE,
                        %sid,
                        character_id = character,
                        "chat binding ended: the player left the game"
                    );
                }
            }
        }
    }

    /// Makes the answer of every binding lookup in flight stale and queues the socket's last
    /// registration again (review I-1): the answer may predate the update. A socket whose newer
    /// registration already waits needs nothing (its arrival made the answer stale).
    fn invalidate_lookups(&mut self) {
        for (sid, entry) in &mut self.sockets {
            let Some(was_recheck) = entry.lookup else {
                continue;
            };
            if entry.pending_registration.is_some() {
                continue;
            }
            let Some(registration) = entry.last_registration.clone() else {
                continue;
            };
            entry.generation = entry.generation.wrapping_add(1);
            entry.pending_registration = Some(registration);
            entry.pending_is_recheck = was_recheck;
            tracing::debug!(service = SERVICE, %sid, "chat binding lookup in flight made stale by a presence update");
        }
    }

    /// Looks every socket with a registration up again (presence updates were lost).
    pub(super) fn resync(&mut self) {
        let registered: Vec<Sid> = self
            .sockets
            .iter()
            .filter(|(_, entry)| entry.last_registration.is_some())
            .map(|(sid, _)| *sid)
            .collect();
        tracing::info!(
            service = SERVICE,
            sockets = registered.len(),
            "presence updates lost: chat bindings checked again"
        );
        for sid in registered {
            self.recheck(sid);
        }
    }

    /// Asks the directory again for the socket's last registration, as a newer registration would
    /// (the client's registration rate is not charged). A registration of the client still
    /// waiting to be asked is left as it is: it is judged as the client's input.
    fn recheck(&mut self, sid: Sid) {
        let Some(entry) = self.sockets.get_mut(&sid) else {
            return;
        };
        if entry.pending_registration.is_some() {
            return;
        }
        let Some(registration) = entry.last_registration.clone() else {
            return;
        };
        entry.generation = entry.generation.wrapping_add(1);
        entry.pending_registration = Some(registration);
        entry.pending_is_recheck = true;
        self.pump(sid);
    }
}

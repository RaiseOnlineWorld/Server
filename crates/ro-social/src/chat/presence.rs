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
//! - **Online again without a leave** (Phase 6 Task 5). World announces a player anew when its name or
//!   nation changed; the bound socket takes them from the directory and keeps its binding.
//! - **Offline.** The character's socket loses its binding: its lines are refused as unbound and
//!   nobody reaches it (M-1, kick and ban included). The socket stays open; its last registration
//!   is checked again at the player's next admission.
//! - **Lost updates.** When the forwarder could not keep up ([`PresenceSink::resync`]), every
//!   socket with a registration is looked up again.
//! - **Lookups in flight** (review I-1, P9-293): an update makes the answer of a lookup still in flight
//!   stale when it concerns it, and the socket is looked up again after it: an answer World gave before a
//!   kick cannot bind the kicked player's socket after it. An update concerns a lookup when its character is
//!   one of the answer's candidates, the socket's bound character or the character of a verified clan socket
//!   of the socket's address, or when it is an admission from the socket's address or from an address World
//!   did not know (`News`). Others leave the lookup standing, so many logins do not hold up every binding.
//! - **Re-checks** (review M-1): a re-check the server starts is not a client input; a mismatch it
//!   finds is not recorded again. A socket a newer one took over is never re-checked (review I-2).
//! - **Scope** (review M-2): an admission re-checks only the sockets of the admitted player's
//!   address, when World knows it (K128 binds by address anyway).

use std::collections::HashMap;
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

/// A binding lookup in flight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Lookup {
    /// The last presence update before it started ([`News::now`]).
    pub(super) since: u64,
}

/// The presence updates that came while binding lookups were in flight (review I-1, P9-293): an answer is
/// stale only when one of them concerns it (module documentation).
#[derive(Debug, Default)]
pub(super) struct News {
    /// The number of the last update.
    last: u64,
    /// The last update of each character.
    characters: HashMap<i64, u64>,
    /// The last admission from each address.
    addresses: HashMap<IpAddr, u64>,
    /// The last admission from an address World did not know.
    anywhere: u64,
}

impl News {
    /// What a lookup that starts now remembers as its [`Lookup::since`].
    pub(super) fn now(&self) -> u64 {
        self.last
    }

    /// Notes `update`. `oldest` is the [`Lookup::since`] of the oldest lookup in flight: older news
    /// concerns no lookup any more and is forgotten.
    fn note(&mut self, update: PresenceUpdate, oldest: Option<u64>) {
        self.last = self.last.saturating_add(1);
        let Some(oldest) = oldest else {
            // No lookup is in flight: nothing can be stale.
            self.characters.clear();
            self.addresses.clear();
            return;
        };
        self.characters.retain(|_, at| *at > oldest);
        self.addresses.retain(|_, at| *at > oldest);
        self.characters.insert(update.character, self.last);
        if let Presence::Online { peer, .. } = update.presence {
            match peer {
                Some(peer) => {
                    self.addresses.insert(peer, self.last);
                }
                None => self.anywhere = self.last,
            }
        }
    }

    /// Whether an update since `since` concerns the lookup of a socket from `peer` whose answer, bound
    /// character and clan sockets name `characters`.
    pub(super) fn concerns(
        &self,
        since: u64,
        peer: IpAddr,
        mut characters: impl Iterator<Item = i64>,
    ) -> bool {
        let is_newer = |at: Option<&u64>| at.is_some_and(|at| *at > since);
        self.anywhere > since
            || is_newer(self.addresses.get(&peer))
            || characters.any(|character| is_newer(self.characters.get(&character)))
    }
}

impl ChatTask {
    pub(super) fn presence(&mut self, update: PresenceUpdate) {
        // First: the answers in flight predate this update (the lookups this update starts
        // below do not); the ones it concerns are judged stale when they come.
        let oldest = self
            .sockets
            .values()
            .filter_map(|entry| entry.lookup)
            .map(|lookup| lookup.since)
            .min();
        self.news.note(update, oldest);
        let character = update.character;
        match update.presence {
            Presence::Online {
                zone_number,
                instance,
                peer,
            } => {
                let mut is_bound = false;
                if let Some(identity) = self
                    .by_character
                    .get(&character)
                    .and_then(|sid| self.sockets.get_mut(sid))
                    .and_then(|entry| entry.identity.as_mut())
                {
                    identity.zone_number = zone_number;
                    identity.instance = instance;
                    identity.transfer_to = None;
                    is_bound = true;
                    tracing::debug!(
                        service = SERVICE,
                        character_id = character,
                        zone = zone_number,
                        "chat binding follows the player"
                    );
                }
                if is_bound {
                    self.refresh(character);
                }
                // A token names the character by itself, so the zone of the registration, which may still
                // be the old one, does not matter.
                let by_token = self.settings.directory.identity_key().is_some();
                let waiting: Vec<Sid> = self
                    .sockets
                    .iter()
                    .filter(|(_, entry)| {
                        entry.identity.is_none()
                            && entry.lookup.is_none()
                            && peer.is_none_or(|ip| entry.handshake.peer().ip() == ip)
                            && entry.last_registration.as_ref().is_some_and(|r| {
                                by_token || r.zone_id.as_i64() == Some(zone_number.into())
                            })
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
                self.limiters.remove(&character);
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
    pub(super) fn recheck(&mut self, sid: Sid) {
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

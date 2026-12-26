//! Teleport logins, zone transfers and channel changes World issues.

use super::channels::ChannelNo;
use super::credential::CredentialKind;
use super::credential::{Ticket, new_teleport_hash};
use super::routing::EndpointId;
use super::routing::Registered;
use super::session::ClaimedIdentity;
use super::session_home::SessionDoor;
use super::transfer::{
    TransferAnswer, TransferIssued, TransferKind, TransferRefusal, TransferRequest,
};
use super::{AdmissionId, Joining, Stage, TcpAdmission, World, WorldError};
use crate::instance::{InstanceId, InstanceInput};
use ro_db::CharacterRepo;
use ro_util::credential::{SessionKey, TeleportHash};
use ro_util::{AccountId, CharacterId, ZoneId};
use std::net::{IpAddr, SocketAddr};
use std::time::Instant;
use tokio::sync::oneshot;

impl<C: CharacterRepo + 'static> World<C> {
    /// A zone TCP login with `LoginType=2` (Phase 2 Task 27): the TeleportHash must be live,
    /// bound to `character` and to an instance this endpoint serves, and presented with the live
    /// session key of its account; then it is admitted like a first login. While the account's old
    /// player is still in the game (its final save not committed), the login is refused with
    /// [`WorldError::TeleportWait`] and the hash stays usable.
    #[expect(
        clippy::too_many_arguments,
        reason = "the request's fields, as resolve_tcp takes them, plus the hash"
    )]
    pub(super) fn resolve_teleport(
        &mut self,
        endpoint: EndpointId,
        key: &SessionKey,
        hash: &TeleportHash,
        character: CharacterId,
        claimed: Option<&ClaimedIdentity>,
        peer: Option<IpAddr>,
        reply: oneshot::Sender<Result<TcpAdmission, WorldError>>,
        now: Instant,
    ) {
        // The key of a GM from another address than its login (P9-288): the GM's session ends with the
        // hash (K309 (6)).
        if self.refuses_elsewhere(key, peer, SessionDoor::Zone) {
            let _ = reply.send(Err(WorldError::CredentialRejected {
                kind: CredentialKind::SessionKey,
            }));
            return;
        }
        let ticket = self.teleport_hashes.peek(hash, now).filter(|t| {
            t.character == character
                && self.registry.admits(t.instance, endpoint)
                && self.session_of(key, t.account.id, now)
        });
        let is_foreign =
            ticket.is_some_and(|t| claimed.is_some_and(|claimed| !claimed.names(&t.account)));
        let account = ticket.map(|t| t.account.id);
        if is_foreign {
            tracing::debug!(teleport_hash = %hash, "zone TCP teleport login refused: it names another account");
            let _ = reply.send(Err(WorldError::IdentityMismatch));
            return;
        }
        let Some(account) = account else {
            tracing::debug!(teleport_hash = %hash, character_id = character.0, "zone TCP teleport login refused");
            let _ = reply.send(Err(WorldError::CredentialRejected {
                kind: CredentialKind::TeleportHash,
            }));
            return;
        };
        if self.in_game.contains_key(&account) {
            tracing::info!(
                account_id = account.0,
                character_id = character.0,
                "zone TCP teleport login waits: the old zone still holds the player"
            );
            let _ = reply.send(Err(WorldError::TeleportWait));
            return;
        }
        let Some(ticket) = self.teleport_hashes.take(hash, now) else {
            let _ = reply.send(Err(WorldError::CredentialRejected {
                kind: CredentialKind::TeleportHash,
            }));
            return;
        };
        self.next_admission = self.next_admission.wrapping_add(1);
        let joining = Joining {
            admission: AdmissionId(self.next_admission),
            ticket,
            session: key.clone(),
            peer,
            stage: Stage::Barrier,
            reply,
        };
        if let Some(older) = self.joining.insert(account, joining) {
            tracing::info!(
                account_id = account.0,
                "zone TCP login replaced by a newer one"
            );
            let _ = older.reply.send(Err(WorldError::Replaced));
        }
        tracing::info!(
            account_id = account.0,
            character_id = character.0,
            "zone TCP teleport login accepted; loading the character"
        );
        self.start_join_load(account);
    }

    /// A zone transfer an instance asks for (Phase 2 Task 27): answered to the player's instance
    /// with [`InstanceInput::Transfer`]. A request of an admission that has ended is dropped.
    pub(super) fn transfer(&mut self, request: TransferRequest, now: Instant) {
        let TransferRequest {
            character,
            admission,
            zone,
            channel,
            kind,
        } = request;
        let player = self
            .in_game
            .iter()
            .find(|(_, p)| p.character == character && p.admission == admission)
            .map(|(account, p)| (*account, p.instance));
        let Some((account, origin)) = player else {
            tracing::debug!(
                character_id = character.0,
                admission = admission.get(),
                "transfer request of an admission that has ended dropped"
            );
            return;
        };
        let Some(tx) = self.registry.get(origin).map(|r| r.handle.tx.clone()) else {
            tracing::info!(
                character_id = character.0,
                instance_id = origin.0,
                "transfer request from an instance that has ended dropped"
            );
            return;
        };
        let outcome = if self.travel_refused(character) {
            // G-P8-29: before any seat, hash or cooldown (`travel.rs`).
            Err(TransferRefusal::DatabaseOutage)
        } else {
            self.moved_elsewhere(character, origin);
            match kind {
                TransferKind::Zone => self.issue_transfer(account, character, zone, channel, now),
                TransferKind::ChannelChange | TransferKind::GmChannelMove => {
                    let cooldown = kind == TransferKind::ChannelChange;
                    self.issue_channel_change(
                        account, character, origin, zone, channel, cooldown, now,
                    )
                }
                // World starts these itself ([`super::room`]); no instance asks for them.
                TransferKind::RoomEntry | TransferKind::RoomReturn => {
                    Err(TransferRefusal::ZoneNotServed)
                }
            }
        };
        match &outcome {
            Ok(issued) => tracing::info!(
                account_id = account.0,
                character_id = character.0,
                zone_id = issued.zone.0,
                channel = issued.channel.get(),
                teleport_hash = %issued.hash,
                "zone transfer issued; seat reserved"
            ),
            // A player retrying within the cooldown is routine (review M-7): `debug`.
            Err(
                refusal @ TransferRefusal::ChannelChange(
                    super::channel_change::ChannelChangeRefusal::Cooldown { .. },
                ),
            ) => {
                tracing::debug!(
                    account_id = account.0,
                    character_id = character.0,
                    zone_id = zone.0,
                    refusal = refusal.as_str(),
                    "zone transfer refused"
                );
            }
            Err(refusal) => tracing::info!(
                account_id = account.0,
                character_id = character.0,
                zone_id = zone.0,
                refusal = refusal.as_str(),
                "zone transfer refused"
            ),
        }
        let answer = InstanceInput::Transfer(Box::new(TransferAnswer {
            character,
            admission,
            zone,
            outcome,
        }));
        tokio::spawn(async move {
            // A closed queue means the instance has ended; its shutdown ends the player.
            let _ = tx.send(answer).await;
        });
    }

    /// A channel change (Phase 2 Task 28, [`TransferKind::strict_channel`]): World checks the
    /// change's rules ([`channel_change`]) against its own records, the unknown and same channel
    /// again (the instance's list may be older), then, for the player's own change (`cooldown`),
    /// the cooldown kept with the login session, and a seat in the asked channel, and issues the
    /// transfer into exactly that channel (never fill-first). The player's issued change starts its
    /// cooldown; a GM's move neither checks nor starts it.
    #[expect(
        clippy::too_many_arguments,
        reason = "the request's parts and World's clock, as issue_transfer takes them"
    )]
    pub(super) fn issue_channel_change(
        &mut self,
        account: AccountId,
        character: CharacterId,
        origin: InstanceId,
        zone: ZoneId,
        channel: Option<ChannelNo>,
        cooldown: bool,
        now: Instant,
    ) -> Result<TransferIssued, TransferRefusal> {
        use super::channel_change::{
            ChannelChangeRefusal, check_destination, check_seat_and_cooldown,
        };
        let refused = TransferRefusal::ChannelChange;
        let unknown = refused(ChannelChangeRefusal::UnknownChannel);
        let own = self
            .registry
            .get(origin)
            .map(Registered::key)
            .ok_or(unknown)?;
        // A channel change never leaves the zone (review M-1: before any other check; the own
        // zone is hosted, its instance is registered).
        let (Some(to), true) = (channel, own.zone == zone) else {
            return Err(unknown);
        };
        let open: Vec<ChannelNo> = self
            .registry
            .of_zone(zone)
            .map(|r| r.key().channel)
            .collect();
        let destination = check_destination(&open, own, to).map_err(refused)?;
        if self.sessions.of_account(account, now).is_none() {
            return Err(TransferRefusal::NoSession);
        }
        // As for any transfer, the account's older unused hash and its seat go first (review M-4).
        self.teleport_hashes.remove_account(account);
        let seat_free = self
            .registry
            .by_key(destination)
            .is_some_and(|r| self.taken_for(account, r.handle.id, now) < r.capacity);
        let last_change = cooldown
            .then(|| self.sessions.last_channel_change(account, character))
            .flatten();
        check_seat_and_cooldown(seat_free, last_change, now).map_err(refused)?;
        let issued = self.issue_transfer(account, character, zone, Some(to), now)?;
        if issued.channel != to {
            // `issue_transfer` keeps the asked channel when it has a seat, checked above; anything
            // else would be fill-first, which a channel change never is.
            self.teleport_hashes.remove_account(account);
            return Err(refused(ChannelChangeRefusal::Full));
        }
        if cooldown {
            self.sessions.record_channel_change(account, character, now);
        }
        Ok(issued)
    }

    /// Picks the destination channel, reserves its seat and issues the TeleportHash.
    fn issue_transfer(
        &mut self,
        account: AccountId,
        character: CharacterId,
        zone: ZoneId,
        channel: Option<ChannelNo>,
        now: Instant,
    ) -> Result<TransferIssued, TransferRefusal> {
        if !self.registry.hosts(zone) {
            return Err(TransferRefusal::ZoneNotServed);
        }
        let session = self
            .sessions
            .of_account(account, now)
            .cloned()
            .ok_or(TransferRefusal::NoSession)?;
        // One transfer per account: a newer one withdraws an unused older hash and its seat, before
        // the pick, so the account's own stale seat never fills a channel (review M-4).
        self.teleport_hashes.remove_account(account);
        // The asked channel first (a channel change, a GM's move: never overruled), then K298 (3): beside a
        // party member, then a clan member; each only with a seat, then fill-first.
        let wanted = channel
            .into_iter()
            .chain(self.companion_channels(character, zone));
        let (instance, key, wire_zone, address) = self
            .registry
            .pick(zone, wanted, |id| self.taken_for(account, id, now))
            .map(|r| (r.handle.id, r.key(), r.entry.wire_zone, r.address))
            .ok_or(TransferRefusal::ChannelsFull)?;
        let Some(SocketAddr::V4(address)) = address else {
            return Err(TransferRefusal::NoAddress);
        };
        let hash = self
            .draw(CredentialKind::TeleportHash, new_teleport_hash, |w, h| {
                w.teleport_hashes.contains(h, now)
            })
            .map_err(|_| TransferRefusal::CredentialCollision)?;
        self.teleport_hashes.insert(
            hash.clone(),
            Ticket {
                account: session,
                character,
                instance,
                admission: None,
                is_fresh_entry: false,
            },
            now,
        );
        Ok(TransferIssued {
            hash,
            zone,
            channel: key.channel,
            wire_zone,
            address,
        })
    }
}

//! Zone logins: resolving the TCP and UDP credentials, the join load behind the handover barrier,
//! and the admission to the instance.

use super::credential::CredentialKind;
use super::credential::{Ticket, new_guid_hash};
use super::presence::{Presence, PresenceUpdate};
use super::room_moves::wall_time;
use super::routing::EndpointId;
use super::session::InGame;
use super::{
    AdmissionId, Joining, LeaveGuard, Loaded, PlayerFacts, Stage, TcpAdmission, UdpAdmission,
    World, WorldError,
};
use crate::moderation::punishment::{Forbidden, Punishments};
use ro_db::{CharacterEntry, CharacterRepo, DbError};
use ro_util::credential::{GuidHash, SessionKey};
use ro_util::{AccountId, CharacterId, Gold, ZoneId};
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::oneshot;

impl<C: CharacterRepo + 'static> World<C> {
    pub(super) fn resolve_tcp(
        &mut self,
        endpoint: EndpointId,
        key: &SessionKey,
        character: CharacterId,
        peer: Option<IpAddr>,
        reply: oneshot::Sender<Result<TcpAdmission, WorldError>>,
        now: Instant,
    ) {
        // A ticket for another character, or presented at an endpoint that does not serve its
        // instance, is refused without using it up.
        let matches = self.tickets.peek(key, now).is_some_and(|t| {
            t.character == character && self.registry.admits(t.instance, endpoint)
        });
        let ticket = if matches {
            self.tickets.take(key, now)
        } else {
            None
        };
        let Some(ticket) = ticket else {
            tracing::info!(session = %key, character_id = character.0, "zone TCP login refused");
            let _ = reply.send(Err(WorldError::CredentialRejected {
                kind: CredentialKind::SessionKey,
            }));
            return;
        };
        let account = ticket.account.id;
        self.next_admission = self.next_admission.wrapping_add(1);
        let joining = Joining {
            admission: AdmissionId(self.next_admission),
            ticket,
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
        if self.in_game.contains_key(&account) {
            self.drop_old_player(account);
            tracing::info!(
                account_id = account.0,
                "zone TCP login waits for the previous player's final save"
            );
        } else {
            self.start_join_load(account);
        }
    }

    /// Loads the character of the account's admission outside World's loop.
    pub(super) fn start_join_load(&mut self, account: AccountId) {
        let Some(joining) = self.joining.get_mut(&account) else {
            return;
        };
        if self.identities.blocks(account, joining.ticket.character) {
            // The load reads the identity a GM's change is writing: it waits (review m-A).
            joining.stage = Stage::IdentityWait;
            tracing::info!(
                account_id = account.0,
                "zone TCP login waits for an identity change of the account"
            );
            return;
        }
        joining.stage = Stage::Loading;
        let admission = joining.admission;
        let character = joining.ticket.character;
        let instance = joining.ticket.instance;
        // Into a room (Phase 7 Task 4a): the arrival is in the database before the room gets the player,
        // so an entry is never used and given back.
        let arrival = self.begin_arrival(instance, character);
        let ledger = self.rooms.ledger();
        let at = wall_time(&*self.clock);
        let repo = Arc::clone(&self.characters);
        let loads = self.loads_tx.clone();
        tokio::spawn(async move {
            if let Some(run) = arrival {
                let result = ledger.arrived(run, character, at).await;
                let written = Loaded::RoomArrival {
                    character,
                    run,
                    result,
                };
                let _ = loads.send(written).await;
            }
            let entry = repo.load_entry(character).await;
            let _ = loads
                .send(Loaded::Join {
                    account,
                    admission,
                    entry: Box::new(entry),
                })
                .await;
        });
    }

    pub(super) fn finish_join(
        &mut self,
        account: AccountId,
        admission: AdmissionId,
        entry: Result<Option<CharacterEntry>, DbError>,
        now: Instant,
    ) {
        // A load whose admission was replaced, abandoned or failed meanwhile is dropped.
        if self
            .joining
            .get(&account)
            .is_none_or(|j| j.admission != admission)
        {
            return;
        }
        let Some(joining) = self.joining.remove(&account) else {
            return;
        };
        let Joining {
            ticket,
            reply,
            peer,
            ..
        } = joining;
        let result = self.admit(&ticket, admission, entry, now);
        if let Ok(admitted) = &result {
            self.player_facts.insert(
                account,
                PlayerFacts {
                    account,
                    admission,
                    authority: admitted.authority,
                    character: admitted.character,
                    name: admitted.row.name.clone(),
                    nation: admitted.row.nation,
                    punishments: Arc::clone(&admitted.punishments),
                },
            );
            if let Some(peer) = peer {
                let admissions = self.zone_peers.entry(peer).or_default();
                admissions.retain(|(a, _)| *a != account);
                admissions.push((account, admission));
            }
            let mut entered = None;
            let is_room = self
                .registry
                .rooms()
                .any(|room| room.handle.id == ticket.instance);
            if let Some(registered) = self.registry.get(ticket.instance) {
                entered = Some(registered.key());
                self.announce(PresenceUpdate {
                    character: admitted.character,
                    presence: Presence::Online {
                        channel: registered.entry.key,
                        zone_number: registered.entry.wire_zone,
                        instance: ticket.instance,
                        peer,
                    },
                });
            }
            if let Some(channel) = entered {
                self.party_entered(admitted.character, channel, is_room, now);
            }
        }
        if reply.send(result).is_err() {
            // The zone login went away at the last moment: the unsent admission is dropped here
            // and its guard reports `NotLoaded`, which ends the in-game record.
            tracing::info!(
                account_id = account.0,
                admission = admission.get(),
                "admission not delivered: the zone login went away"
            );
        }
    }

    fn admit(
        &mut self,
        ticket: &Ticket,
        admission: AdmissionId,
        entry: Result<Option<CharacterEntry>, DbError>,
        now: Instant,
    ) -> Result<TcpAdmission, WorldError> {
        let account = ticket.account.id;
        let character = ticket.character;
        let CharacterEntry {
            row,
            bank_money,
            seal_password,
            premiums,
            punishments,
            items,
            shortcuts,
            saved_skills,
            professions,
            animals,
            helper,
            auto_loot,
            quests,
            quest_resets,
            unlocked_skills,
            sign_ins,
            bingo,
            next_wheel_spin,
        } = entry?
            .filter(|e| e.row.account == account)
            .ok_or(WorldError::CharacterNotOwned(character))?;
        // The last gate, also of a zone change: a ban given since the selection stands in the rows.
        let punishments = Arc::new(Punishments::from_rows(&punishments));
        if punishments.forbids(Forbidden::Login, self.wall_time()) {
            tracing::info!(
                account_id = account.0,
                character_id = character.0,
                "zone TCP login refused: punished"
            );
            self.end_banned_session(account, &punishments);
            return Err(WorldError::Punished);
        }
        let registered = self
            .registry
            .get(ticket.instance)
            .ok_or(WorldError::InstanceGone)?;
        let mut row = row;
        let room = if self.is_room(ticket.instance) {
            // The row enters with the room's zone and start place; the seat keeps the stored ones.
            let seat = self
                .take_room_seat(ticket.instance, character, &mut row)
                .ok_or(WorldError::InstanceGone)?;
            Some(seat)
        } else if self
            .rooms
            .take_return(character, registered.zone(), &mut row)
        {
            // Sent home from its room: the way home names zone and place (P9-282).
            None
        } else if ZoneId(row.zone_id) != registered.zone() {
            return Err(WorldError::ZoneChanged(character));
        } else {
            None
        };
        let instance = registered.handle.clone();
        let guid_hash = self.draw(CredentialKind::GuidHash, new_guid_hash, |w, g| {
            w.guid_hashes.contains(g, now)
        })?;
        let mut bound = ticket.clone();
        bound.admission = Some(admission);
        self.guid_hashes.insert(guid_hash.clone(), bound, now);
        self.in_game.insert(
            account,
            InGame {
                admission,
                character,
                instance: ticket.instance,
            },
        );
        if let Some(seat) = &room {
            self.room_joined(character, seat.home);
        }

        tracing::info!(
            account_id = account.0,
            character_id = character.0,
            instance_id = ticket.instance.0,
            admission = admission.get(),
            guid_hash = %guid_hash,
            "zone TCP login admitted"
        );
        Ok(TcpAdmission {
            account,
            account_name: ticket.account.login_name.clone(),
            authority: ticket.account.authority,
            character,
            admission,
            instance,
            guid_hash,
            row,
            room,
            bank_money: Gold(bank_money),
            seal_password,
            premiums,
            punishments,
            items,
            shortcuts,
            saved_skills,
            professions,
            animals,
            helper,
            auto_loot,
            quests,
            quest_resets,
            unlocked_skills,
            sign_ins,
            bingo,
            is_fresh_entry: ticket.is_fresh_entry,
            next_wheel_spin,
            last_premium_switch: self.sessions.last_premium_switch(account),
            last_job_change: self.sessions.last_job_change(character),
            last_channel_change: self.sessions.last_channel_change(account, character),
            guard: LeaveGuard {
                leaves: self.leaves_tx.clone(),
                character,
                admission,
                armed: true,
            },
        })
    }

    pub(super) fn resolve_udp(
        &mut self,
        endpoint: EndpointId,
        guid_hash: &GuidHash,
        now: Instant,
    ) -> Result<UdpAdmission, WorldError> {
        let rejected = WorldError::CredentialRejected {
            kind: CredentialKind::GuidHash,
        };
        // A GuidHash presented at an endpoint that does not serve its instance is refused without
        // using it up.
        let here = self
            .guid_hashes
            .peek(guid_hash, now)
            .is_some_and(|t| self.registry.admits(t.instance, endpoint));
        let ticket = if here {
            self.guid_hashes.take(guid_hash, now)
        } else {
            None
        };
        let Some(ticket) = ticket else {
            tracing::info!(guid_hash = %guid_hash, "zone UDP login refused");
            return Err(rejected);
        };
        let account = ticket.account.id;
        // The TCP admission it was issued with must still stand (not replaced, not left).
        let admission = self
            .in_game
            .get(&account)
            .filter(|p| Some(p.admission) == ticket.admission && p.instance == ticket.instance)
            .map(|p| p.admission);
        let Some(admission) = admission else {
            tracing::info!(
                account_id = account.0,
                "zone UDP login refused: the admission ended"
            );
            return Err(rejected);
        };
        let instance = self
            .registry
            .get(ticket.instance)
            .map(|r| r.handle.clone())
            .ok_or(WorldError::InstanceGone)?;
        Ok(UdpAdmission {
            account,
            character: ticket.character,
            admission,
            instance,
        })
    }
}

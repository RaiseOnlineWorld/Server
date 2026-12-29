//! The way out of a room and its end (Phase 7 Task 4a): a lost connection, one member or everybody going
//! home, the closing room, an instance that ended, and the sweep.

use std::net::{SocketAddr, SocketAddrV4};
use std::time::Instant;

use ro_db::{CharacterRepo, EventRoomRunId};
use ro_util::{AccountId, CharacterId, ZoneId};

use super::{Closing, Whereabouts, send};
use crate::instance::{InstanceHandle, InstanceId, InstanceInput};
use crate::world::World;
use crate::world::channels::ChannelKey;
use crate::world::room::{HomePlace, RoomNotice, RoomOrder, RoomRefusal, RoomStep, RoomView};
use crate::world::transfer::{TransferIssued, TransferRefusal};

impl<C: CharacterRepo + 'static> World<C> {
    /// A player left `instance` (its leave report). A member on its way to another instance, or of a room
    /// that closes, is no member any more; any other one lost its connection and keeps its place.
    pub(in crate::world) fn room_player_left(
        &mut self,
        instance: InstanceId,
        account: AccountId,
        character: CharacterId,
        now: Instant,
    ) {
        if !self.is_room(instance) {
            return;
        }
        let gone = !self.rooms.takes_players(instance)
            || self.teleport_hashes.holds_elsewhere(account, instance, now);
        let member = self
            .rooms
            .members
            .get_mut(&character)
            .filter(|member| member.instance == instance);
        if let Some(member) = member {
            if gone {
                self.drop_member(character);
            } else {
                member.away_since = Some(now);
            }
        }
        self.stop_closing_room(instance, now);
    }

    /// Takes one member out of its room, or out of the room `only` if it is in that one, home (it left on
    /// purpose, or it lost its party).
    pub(in crate::world) fn leave_room(
        &mut self,
        character: CharacterId,
        only: Option<EventRoomRunId>,
        now: Instant,
    ) -> Result<(), RoomRefusal> {
        let member = self
            .rooms
            .members
            .get(&character)
            .filter(|member| only.is_none_or(|run| member.run == run))
            .ok_or(RoomRefusal::NotInRoom)?;
        let (account, instance) = (member.account, member.instance);
        if self.whereabouts(character, member, now) == Whereabouts::Inside {
            return self
                .send_home(character, now)
                .map_err(RoomRefusal::NoWayHome);
        }
        self.withdraw(account, instance);
        self.drop_member(character);
        Ok(())
    }

    /// Orders a member that is inside to go home: its old channel, another channel of the zone, then the
    /// fallback place.
    fn send_home(&mut self, character: CharacterId, now: Instant) -> Result<(), TransferRefusal> {
        let member = self
            .rooms
            .members
            .get(&character)
            .ok_or(TransferRefusal::ZoneNotServed)?;
        let (account, instance) = (member.account, member.instance);
        let places = [member.home, member.fallback];
        let admission = self
            .in_game
            .get(&account)
            .map(|player| player.admission)
            .ok_or(TransferRefusal::NoSession)?;
        let origin = self
            .registry
            .get(instance)
            .map(|registered| registered.handle.tx.clone())
            .ok_or(TransferRefusal::ZoneNotServed)?;
        let session = self
            .sessions
            .of_account(account, now)
            .cloned()
            .ok_or(TransferRefusal::NoSession)?;
        // An older unused hash and its seat go first, so they never fill the channel looked for.
        self.teleport_hashes.remove_account(account);
        let mut refusal = TransferRefusal::ZoneNotServed;
        let mut found = None;
        for home in places.into_iter().flatten() {
            match self.free_channel(account, home, now) {
                Ok(channel) => {
                    found = Some((home, channel));
                    break;
                }
                Err(why) => refusal = why,
            }
        }
        let Some((home, (to, key, wire_zone, address))) = found else {
            return Err(refusal);
        };
        // Its join writes this place into the row, whatever the row says (P9-282).
        self.rooms.returning.insert(
            character,
            HomePlace {
                zone: key.zone,
                channel: Some(key.channel),
                place: home.place,
            },
        );
        let hash = self
            .issue_room_hash(session, character, to, now)
            .ok_or(TransferRefusal::CredentialCollision)?;
        tracing::info!(
            account_id = account.0,
            character_id = character.0,
            zone_id = key.zone.0,
            channel = key.channel.get(),
            teleport_hash = %hash,
            "way home from the room issued; seat reserved"
        );
        send(
            origin,
            InstanceInput::Room(Box::new(RoomOrder {
                character,
                admission,
                step: RoomStep::Return {
                    issued: TransferIssued {
                        hash,
                        zone: key.zone,
                        channel: key.channel,
                        wire_zone,
                        address,
                    },
                    place: home.place,
                },
            })),
        );
        Ok(())
    }

    /// The channel of `home`'s zone that takes the account: the one asked for, else the first with a seat.
    fn free_channel(
        &self,
        account: AccountId,
        home: HomePlace,
        now: Instant,
    ) -> Result<(InstanceId, ChannelKey, ZoneId, SocketAddrV4), TransferRefusal> {
        if !self.registry.hosts(home.zone) {
            return Err(TransferRefusal::ZoneNotServed);
        }
        let registered = self
            .registry
            .pick(home.zone, home.channel, |id| {
                self.taken_for(account, id, now)
            })
            .ok_or(TransferRefusal::ChannelsFull)?;
        match registered.address {
            Some(SocketAddr::V4(address)) => Ok((
                registered.handle.id,
                registered.key(),
                registered.entry.wire_zone,
                address,
            )),
            _ => Err(TransferRefusal::NoAddress),
        }
    }

    // ------------------------------------------------------------------ the end

    /// Closes the room `run`: nobody enters any more, everybody inside goes home, and the instance stops
    /// once it is empty or `room_close_force` has passed. `false` = no such room is open, or it closes
    /// already: nothing happens twice.
    pub(in crate::world) fn close_room(&mut self, run: EventRoomRunId, now: Instant) -> bool {
        let Some(instance) = self
            .rooms
            .by_run(run)
            .filter(|(_, room)| room.closing.is_none())
            .map(|(instance, _)| instance)
        else {
            return false;
        };
        if let Some(room) = self.rooms.open.get_mut(&instance) {
            room.closing = Some(Closing {
                since: now,
                stopped: false,
            });
        }
        tracing::info!(room_run = run.0, instance_id = instance.0, "room closes");
        for character in self.rooms.members_of(instance) {
            let Some(member) = self.rooms.members.get(&character) else {
                continue;
            };
            let account = member.account;
            if self.whereabouts(character, member, now) != Whereabouts::Inside {
                self.withdraw(account, instance);
                self.drop_member(character);
                continue;
            }
            let Err(refusal) = self.send_home(character, now) else {
                continue;
            };
            tracing::warn!(
                character_id = character.0,
                room_run = run.0,
                refusal = refusal.as_str(),
                "no zone takes the player of a closing room: disconnected, saved at its old place"
            );
            let admission = self.in_game.get(&account).map(|player| player.admission);
            let origin = self
                .registry
                .get(instance)
                .map(|registered| registered.handle.tx.clone());
            if let (Some(admission), Some(origin)) = (admission, origin) {
                send(
                    origin,
                    InstanceInput::Room(Box::new(RoomOrder {
                        character,
                        admission,
                        step: RoomStep::Disconnect(refusal),
                    })),
                );
            }
        }
        self.stop_closing_room(instance, now);
        true
    }

    /// Tells the instance of a closing room to stop once nobody is inside, or when it waited long enough:
    /// the players still there leave with it, saved at their old places.
    fn stop_closing_room(&mut self, instance: InstanceId, now: Instant) {
        let force = self.rooms.limits.room_close_force;
        let Some(closing) = self.rooms.open.get(&instance).and_then(|room| room.closing) else {
            return;
        };
        let inside = self
            .in_game
            .values()
            .filter(|player| player.instance == instance)
            .count();
        let waited = now.saturating_duration_since(closing.since) >= force;
        if closing.stopped || (inside > 0 && !waited) {
            return;
        }
        if inside > 0 {
            tracing::warn!(
                instance_id = instance.0,
                inside,
                "closing room stops with players inside"
            );
        }
        if let Some(room) = self.rooms.open.get_mut(&instance) {
            room.closing = Some(Closing {
                stopped: true,
                ..closing
            });
        }
        if let Some(registered) = self.registry.get(instance) {
            send(registered.handle.tx.clone(), InstanceInput::Shutdown);
        }
    }

    /// The instance of a room has ended. Its members keep no place; the leave reports of the players that
    /// were inside follow, and their next login waits for them as after any lost instance.
    ///
    /// A room whose result was settled has written its end already, so the end takes no record with it any
    /// more: every member's place is given up with a notice (P9-483), and a late member's held reward goes
    /// with its record. Not while the server stops: then the keeper pays the late ones
    /// ([`crate::world::event::RoomKeeper::pay_the_late`]).
    pub(in crate::world) fn room_ended(&mut self, instance: InstanceId, panicked: bool) {
        let Some(room) = self.rooms.open.remove(&instance) else {
            return;
        };
        let gives_up = room.settled && !self.rooms.stopping;
        for character in self.rooms.members_of(instance) {
            if gives_up {
                self.drop_member(character);
            } else {
                // Their records go with the room's end, in one transaction.
                self.rooms.members.remove(&character);
            }
        }
        if room.closing.is_none() && !self.rooms.stopping {
            tracing::error!(
                room_run = room.run.0,
                instance_id = instance.0,
                panicked,
                "room ended without being closed"
            );
            self.rooms.tell(RoomNotice::Failed {
                run: room.run,
                panicked,
            });
        }
    }

    /// Ends what nobody finishes: entries whose credential is gone, members away for too long, rooms
    /// nobody is in, closing rooms somebody does not leave.
    pub(in crate::world) fn sweep_rooms(&mut self, now: Instant) {
        let mut characters: Vec<CharacterId> = self.rooms.members.keys().copied().collect();
        characters.sort_unstable();
        for character in characters {
            let Some(member) = self.rooms.members.get(&character) else {
                continue;
            };
            if self.whereabouts(character, member, now) != Whereabouts::Elsewhere {
                continue;
            }
            if !member.arrived || self.away_too_long(member, now) {
                self.drop_member(character);
            } else if let Some(member) = self.rooms.members.get_mut(&character) {
                // A login that broke off after the arrival was written has no leave report.
                member.away_since.get_or_insert(now);
            }
        }
        let mut rooms: Vec<InstanceId> = self.rooms.open.keys().copied().collect();
        rooms.sort_unstable();
        for instance in rooms {
            self.sweep_room(instance, now);
        }
    }

    fn sweep_room(&mut self, instance: InstanceId, now: Instant) {
        let occupied = self
            .in_game
            .values()
            .any(|player| player.instance == instance)
            || self.rooms.members.iter().any(|(character, member)| {
                member.instance == instance
                    && self.whereabouts(*character, member, now) != Whereabouts::Elsewhere
            });
        let grace = self.rooms.limits.empty_room_grace;
        let Some(room) = self.rooms.open.get_mut(&instance) else {
            return;
        };
        if room.closing.is_some() {
            self.stop_closing_room(instance, now);
            return;
        }
        if occupied {
            room.empty_since = None;
            return;
        }
        let since = *room.empty_since.get_or_insert(now);
        if now.saturating_duration_since(since) < grace {
            return;
        }
        let run = room.run;
        tracing::info!(room_run = run.0, "nobody is in the room: it closes");
        // Closed here and now, so nobody comes back while its end is written.
        if self.close_room(run, now) {
            self.rooms.tell(RoomNotice::Empty { run });
        }
    }

    /// The server stops: no room opens and nobody enters one from now on; the instances of the open ones
    /// are returned, to be stopped like every other instance. Their records are the next boot's.
    pub(in crate::world) fn stop_rooms(&mut self) -> Vec<InstanceHandle> {
        self.rooms.stopping = true;
        self.registry
            .rooms()
            .map(|registered| registered.handle.clone())
            .collect()
    }

    /// The open rooms, by run.
    pub(in crate::world) fn room_views(&self) -> Vec<RoomView> {
        let mut views: Vec<RoomView> = self
            .rooms
            .open
            .iter()
            .map(|(instance, room)| RoomView {
                run: room.run,
                key: room.key,
                instance: *instance,
                members: self.rooms.members_of(*instance).len(),
                inside: self
                    .in_game
                    .values()
                    .filter(|player| player.instance == *instance)
                    .count(),
                settled: room.settled,
                closing: room.closing.is_some(),
            })
            .collect();
        views.sort_by_key(|view| view.run);
        views
    }
}

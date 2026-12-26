//! World's side of rooms (Phase 7 Task 4a, [`super::room`]): opening and closing, the entry of a group, the
//! way home, who comes back after a lost connection, and the sweep that ends what nobody finishes.
//!
//! The way out and the end of a room are in `room_moves/end.rs`, the moment its result is decided in
//! `room_moves/settle.rs`.
//!
//! World has no timers: the keeper of the rooms calls [`WorldHandle::sweep_rooms`](super::WorldHandle)
//! about once a second, and every deadline is compared with the injected clock then.

use std::collections::{BTreeSet, HashMap};
use std::net::SocketAddr;
use std::num::NonZeroU8;
use std::sync::Arc;
use std::time::{Duration, Instant};

use jiff::Timestamp;
use ro_db::{CharacterRepo, CharacterRow, DbError, EventRoomRunId};
use ro_protocol::enums::EevtRoomType;
use ro_util::credential::SessionKey;
use ro_util::{AccountId, CharacterId, Clock, EventId, ZoneId};
use tokio::sync::mpsc;

use super::channels::{ChannelEntry, ChannelKey, ChannelNo};
use super::credential::{CredentialKind, Ticket, new_teleport_hash};
use super::event::RoomLedger;
use super::room::{
    HomePlace, RoomEntrant, RoomKey, RoomLimits, RoomNotice, RoomOpen, RoomOrder, RoomPlace,
    RoomRefusal, RoomSeat, RoomStep,
};
use super::routing::{Registered, Selection};
use super::session::SessionAccount;
use super::transfer::TransferIssued;
use super::{AdmissionId, World, WorldError};
use crate::instance::{InstanceId, InstanceInput};

mod end;
mod settle;

/// World's rooms and their members.
pub(super) struct Rooms {
    open: HashMap<InstanceId, OpenRoom>,
    members: HashMap<CharacterId, Member>,
    limits: RoomLimits,
    ledger: Arc<dyn RoomLedger>,
    notices: mpsc::UnboundedSender<RoomNotice>,
    /// The server stops: nothing opens, nobody enters, and the next boot releases the records.
    stopping: bool,
    /// Where a member that was sent home arrives (P9-282, T4b): its join takes this place over the stored row,
    /// which a death match's prepared character never writes, so a way home to another zone is no "zone changed".
    returning: HashMap<CharacterId, HomePlace>,
}

struct OpenRoom {
    run: EventRoomRunId,
    key: RoomKey,
    event: EventId,
    room_type: Option<EevtRoomType>,
    away_limit: Option<Duration>,
    /// Since when nobody is inside or on the way.
    empty_since: Option<Instant>,
    /// Its result is decided: nobody comes in or back.
    settled: bool,
    closing: Option<Closing>,
}

impl OpenRoom {
    /// Whether somebody may still enter it or come back into it.
    fn takes_players(&self) -> bool {
        !self.settled && self.closing.is_none()
    }
}

#[derive(Clone, Copy)]
struct Closing {
    since: Instant,
    /// Its instance was told to stop.
    stopped: bool,
}

struct Member {
    account: AccountId,
    instance: InstanceId,
    run: EventRoomRunId,
    team: Option<NonZeroU8>,
    start: RoomPlace,
    /// The place it was saved at when it was last admitted to the room.
    home: Option<HomePlace>,
    fallback: Option<HomePlace>,
    /// Its arrival is in the database: nothing comes back any more.
    arrived: bool,
    /// Its arrival is being written.
    arriving: bool,
    /// Since when it has no connection, after an arrival.
    away_since: Option<Instant>,
}

/// Where a member is now.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Whereabouts {
    /// Admitted to the room.
    Inside,
    /// It holds a credential for the room, or its login is in progress.
    Coming,
    /// Neither.
    Elsewhere,
}

/// A player that is ready to be moved into a room.
struct Mover {
    session: SessionAccount,
    admission: AdmissionId,
    origin: mpsc::Sender<InstanceInput>,
}

impl Rooms {
    pub fn new(
        limits: RoomLimits,
        ledger: Arc<dyn RoomLedger>,
        notices: mpsc::UnboundedSender<RoomNotice>,
    ) -> Self {
        Self {
            open: HashMap::new(),
            members: HashMap::new(),
            limits,
            ledger,
            notices,
            stopping: false,
            returning: HashMap::new(),
        }
    }

    /// `row` with the place of the way home of `character`, when one was issued to `zone`: the zone, the channel
    /// and the spot it was sent to (P9-282). `false` = none; a way home to another zone is forgotten.
    pub(super) fn take_return(
        &mut self,
        character: CharacterId,
        zone: ZoneId,
        row: &mut CharacterRow,
    ) -> bool {
        let Some(home) = self.returning.remove(&character) else {
            return false;
        };
        if home.zone != zone {
            return false;
        }
        row.zone_id = home.zone.0;
        row.channel = home.channel.map(ChannelNo::get);
        row.position = home.place.position.round().as_ivec3();
        row.rotation_yaw = home.place.rotation_yaw;
        true
    }

    pub fn ledger(&self) -> Arc<dyn RoomLedger> {
        Arc::clone(&self.ledger)
    }

    fn by_run(&self, run: EventRoomRunId) -> Option<(InstanceId, &OpenRoom)> {
        self.open
            .iter()
            .find(|(_, room)| room.run == run)
            .map(|(id, room)| (*id, room))
    }

    /// Whether the room of `instance` is open, not settled, and does not close.
    fn takes_players(&self, instance: InstanceId) -> bool {
        self.open
            .get(&instance)
            .is_some_and(OpenRoom::takes_players)
    }

    fn members_of(&self, instance: InstanceId) -> Vec<CharacterId> {
        let mut found: Vec<CharacterId> = self
            .members
            .iter()
            .filter(|(_, member)| member.instance == instance)
            .map(|(character, _)| *character)
            .collect();
        found.sort_unstable();
        found
    }

    fn tell(&self, notice: RoomNotice) {
        if !self.stopping {
            // A keeper that is gone (tests without one) leaves the records to the next boot.
            let _ = self.notices.send(notice);
        }
    }
}

/// The wall clock as a timestamp; the epoch for a clock outside the range (the database then keeps the
/// entry's own time).
pub(super) fn wall_time(clock: &dyn Clock) -> Timestamp {
    Timestamp::from_millisecond(clock.unix_millis()).unwrap_or(Timestamp::UNIX_EPOCH)
}

impl<C: CharacterRepo + 'static> World<C> {
    /// Registers a running room.
    pub(super) fn open_room(&mut self, open: RoomOpen, now: Instant) -> Result<(), RoomRefusal> {
        let RoomOpen {
            run,
            key,
            event,
            room_type,
            name,
            rules,
            channel,
            endpoint,
            address,
            capacity,
            away_limit,
            handle,
        } = open;
        if self.rooms.stopping {
            return Err(RoomRefusal::Stopping);
        }
        if key.zone.0 <= 0 {
            return Err(RoomRefusal::NoWireNumber(key.zone));
        }
        if self.rooms.open.len() >= self.rooms.limits.maximum_open_rooms {
            return Err(RoomRefusal::TooManyRooms);
        }
        if !matches!(address, Some(SocketAddr::V4(_))) {
            return Err(RoomRefusal::NoAddress);
        }
        if self
            .rooms
            .open
            .values()
            .any(|room| room.run == run || room.key == key)
        {
            return Err(RoomRefusal::AlreadyOpen);
        }
        let instance = handle.id;
        let tx = handle.tx.clone();
        // A room carries the zone's own number on the wire, whatever channel it is told (K349).
        let entry = ChannelEntry {
            key: ChannelKey::new(key.zone, channel),
            wire_zone: key.zone,
            name,
            rules,
        };
        self.registry
            .register_room(Registered {
                entry,
                endpoint,
                address,
                capacity,
                handle,
            })
            .map_err(|_| RoomRefusal::AlreadyOpen)?;
        self.rooms.open.insert(
            instance,
            OpenRoom {
                run,
                key,
                event,
                room_type,
                away_limit,
                empty_since: Some(now),
                settled: false,
                closing: None,
            },
        );
        tracing::info!(
            room_run = run.0,
            instance_id = instance.0,
            zone_id = key.zone.0,
            room_id = key.room,
            event_id = event.0,
            endpoint_id = endpoint.0,
            capacity,
            "room opened"
        );
        self.send_drop_limit_counts(tx);
        Ok(())
    }

    /// Moves a group into the room `run`: every one gets a place, a credential and the order to go, or
    /// nobody does.
    pub(super) fn enter_room(
        &mut self,
        run: EventRoomRunId,
        entrants: &[RoomEntrant],
        now: Instant,
    ) -> Result<(), RoomRefusal> {
        if self.rooms.stopping {
            return Err(RoomRefusal::Stopping);
        }
        let (instance, key) = self
            .rooms
            .by_run(run)
            .filter(|(_, room)| room.takes_players())
            .map(|(instance, room)| (instance, room.key))
            .ok_or(RoomRefusal::NotOpen)?;
        let registered = self.registry.get(instance).ok_or(RoomRefusal::NotOpen)?;
        let Some(SocketAddr::V4(address)) = registered.address else {
            return Err(RoomRefusal::NoAddress);
        };
        let wire_zone = registered.entry.wire_zone;
        let channel = registered.entry.key.channel;
        let capacity = usize::try_from(registered.capacity).unwrap_or(usize::MAX);
        let taken = self.rooms.members_of(instance).len();
        if taken.saturating_add(entrants.len()) > capacity {
            return Err(RoomRefusal::Full);
        }
        // Everybody is looked at before anybody is touched.
        let mut accounts = BTreeSet::new();
        let mut movers = Vec::with_capacity(entrants.len());
        for entrant in entrants {
            let mover = self
                .ready_to_move(entrant.character, now)
                .filter(|mover| accounts.insert(mover.session.id))
                .ok_or(RoomRefusal::NotReady(entrant.character))?;
            movers.push(mover);
        }
        let mut orders = Vec::with_capacity(movers.len());
        for (entrant, mover) in entrants.iter().zip(movers) {
            let account = mover.session.id;
            let Some(issued) =
                self.issue_room_hash(mover.session, entrant.character, instance, now)
            else {
                for account in accounts {
                    self.teleport_hashes.remove_account(account);
                }
                return Err(RoomRefusal::CredentialCollision);
            };
            let issued = TransferIssued {
                hash: issued,
                zone: key.zone,
                channel,
                wire_zone,
                address,
            };
            orders.push((account, entrant, mover.admission, mover.origin, issued));
        }
        for (account, entrant, admission, origin, issued) in orders {
            tracing::info!(
                account_id = account.0,
                character_id = entrant.character.0,
                room_run = run.0,
                teleport_hash = %issued.hash,
                "room entry issued; place taken"
            );
            self.rooms.members.insert(
                entrant.character,
                Member {
                    account,
                    instance,
                    run,
                    team: entrant.team,
                    start: entrant.start,
                    home: None,
                    fallback: entrant.fallback,
                    arrived: false,
                    arriving: false,
                    away_since: None,
                },
            );
            send(
                origin,
                InstanceInput::Room(Box::new(RoomOrder {
                    character: entrant.character,
                    admission,
                    step: RoomStep::Enter(issued),
                })),
            );
        }
        if let Some(room) = self.rooms.open.get_mut(&instance) {
            room.empty_since = None;
        }
        Ok(())
    }

    /// The player of `character`, if nothing else moves it: in the game on a channel, no login, selection
    /// or transfer of its account under way, no room, a live session.
    fn ready_to_move(&self, character: CharacterId, now: Instant) -> Option<Mover> {
        let (account, player) = self
            .in_game
            .iter()
            .find(|(_, player)| player.character == character)?;
        let moving = self.joining.contains_key(account)
            || self.teleport_hashes.holds_account(*account, now)
            || self.tickets.holds_account(*account, now);
        if moving
            || self.rooms.members.contains_key(&character)
            || self.rooms.open.contains_key(&player.instance)
        {
            return None;
        }
        Some(Mover {
            session: self.sessions.of_account(*account, now)?.clone(),
            admission: player.admission,
            origin: self.registry.get(player.instance)?.handle.tx.clone(),
        })
    }

    /// Draws a TeleportHash for `instance` and stores it.
    fn issue_room_hash(
        &mut self,
        session: SessionAccount,
        character: CharacterId,
        instance: InstanceId,
        now: Instant,
    ) -> Option<ro_util::credential::TeleportHash> {
        let hash = self
            .draw(CredentialKind::TeleportHash, new_teleport_hash, |w, h| {
                w.teleport_hashes.contains(h, now)
            })
            .ok()?;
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
        Some(hash)
    }

    fn whereabouts(&self, character: CharacterId, member: &Member, now: Instant) -> Whereabouts {
        let inside = self
            .in_game
            .get(&member.account)
            .is_some_and(|p| p.character == character && p.instance == member.instance);
        if inside {
            return Whereabouts::Inside;
        }
        let coming = member.arriving
            || self.joining.get(&member.account).is_some_and(|j| {
                j.ticket.character == character && j.ticket.instance == member.instance
            })
            || self
                .teleport_hashes
                .holds(member.account, member.instance, now)
            || self.tickets.holds(member.account, member.instance, now);
        if coming {
            Whereabouts::Coming
        } else {
            Whereabouts::Elsewhere
        }
    }

    /// A member stops being one; its record follows.
    fn drop_member(&mut self, character: CharacterId) {
        let Some(member) = self.rooms.members.remove(&character) else {
            return;
        };
        let run = member.run;
        tracing::info!(
            character_id = character.0,
            room_run = run.0,
            arrived = member.arrived,
            "room place given up"
        );
        self.rooms.tell(if member.arrived {
            RoomNotice::Left { run, character }
        } else {
            RoomNotice::EntryUnused { run, character }
        });
    }

    /// Ends every credential and login in progress of `account` for `instance`.
    fn withdraw(&mut self, account: AccountId, instance: InstanceId) {
        self.teleport_hashes.withdraw(account, instance);
        self.tickets.withdraw(account, instance);
        if self
            .joining
            .get(&account)
            .is_some_and(|j| j.ticket.instance == instance)
            && let Some(joining) = self.joining.remove(&account)
        {
            let _ = joining.reply.send(Err(WorldError::InstanceGone));
        }
    }

    /// An instance asked for another transfer of a character that is on the way to a room: the player went
    /// elsewhere first (its instance dropped the order), so the entry is not used.
    pub(super) fn moved_elsewhere(&mut self, character: CharacterId, origin: InstanceId) {
        let on_the_way = self
            .rooms
            .members
            .get(&character)
            .filter(|m| !m.arrived && !m.arriving && m.instance != origin)
            .map(|m| (m.account, m.instance));
        if let Some((account, instance)) = on_the_way {
            self.withdraw(account, instance);
            self.drop_member(character);
        }
    }

    // ------------------------------------------------------------------ the way in

    /// The room whose arrival the join load of `character` writes first; `None` for a channel.
    pub(super) fn begin_arrival(
        &mut self,
        instance: InstanceId,
        character: CharacterId,
    ) -> Option<EventRoomRunId> {
        let member = self
            .rooms
            .members
            .get_mut(&character)
            .filter(|member| member.instance == instance)?;
        member.arriving = true;
        Some(member.run)
    }

    /// The arrival of a member was written, refused or failed.
    pub(super) fn arrival_written(
        &mut self,
        character: CharacterId,
        run: EventRoomRunId,
        result: Result<bool, DbError>,
    ) {
        let Some(member) = self
            .rooms
            .members
            .get_mut(&character)
            .filter(|member| member.run == run)
        else {
            return;
        };
        member.arriving = false;
        match result {
            Ok(true) => member.arrived = true,
            Ok(false) => {
                // Released, or the room has ended: the login that follows is refused.
                tracing::info!(
                    character_id = character.0,
                    room_run = run.0,
                    "no room record left at the arrival; the room is not entered"
                );
                self.rooms.members.remove(&character);
            }
            Err(error) => tracing::error!(
                character_id = character.0,
                room_run = run.0,
                %error,
                "arrival not written; the room is not entered this time"
            ),
        }
    }

    /// Whether `instance` is a room.
    pub(super) fn is_room(&self, instance: InstanceId) -> bool {
        self.rooms.open.contains_key(&instance)
    }

    /// The seat of a member that logs in to its room, and `row` turned into the row it enters with: the
    /// room's zone and start place. The stored place becomes the seat's home. `None` = not a member, or
    /// its arrival is not in the database.
    pub(super) fn take_room_seat(
        &self,
        instance: InstanceId,
        character: CharacterId,
        row: &mut CharacterRow,
    ) -> Option<RoomSeat> {
        let room = self
            .rooms
            .open
            .get(&instance)
            .filter(|room| room.takes_players())?;
        let member = self
            .rooms
            .members
            .get(&character)
            .filter(|member| member.instance == instance && member.arrived)?;
        let home = HomePlace {
            zone: ZoneId(row.zone_id),
            channel: row.channel.and_then(ChannelNo::new),
            place: RoomPlace {
                position: row.position.as_vec3(),
                rotation_yaw: row.rotation_yaw,
            },
        };
        row.zone_id = room.key.zone.0;
        row.channel = Some(ChannelNo::FIRST.get());
        row.position = member.start.position.round().as_ivec3();
        row.rotation_yaw = member.start.rotation_yaw;
        Some(RoomSeat {
            run: room.run,
            key: room.key,
            event: room.event,
            room_type: room.room_type,
            team: member.team,
            home,
        })
    }

    /// A member was admitted to its room.
    pub(super) fn room_joined(&mut self, character: CharacterId, home: HomePlace) {
        let Some(member) = self.rooms.members.get_mut(&character) else {
            return;
        };
        member.home = Some(home);
        member.away_since = None;
        if let Some(room) = self.rooms.open.get_mut(&member.instance) {
            room.empty_since = None;
        }
    }

    /// A selection of a character that has a place in an open room leads back there. `None` = to its
    /// saved zone, as always; a place that cannot be used any more is given up.
    pub(super) fn select_room(
        &mut self,
        session: &SessionAccount,
        key: &SessionKey,
        character: CharacterId,
        now: Instant,
    ) -> Option<Selection> {
        let member = self.rooms.members.get(&character)?;
        let (account, instance) = (member.account, member.instance);
        let in_time = !self.away_too_long(member, now);
        let is_late = in_time
            && member.arrived
            && self
                .rooms
                .open
                .get(&instance)
                .is_some_and(|room| room.settled && room.closing.is_none());
        let run = member.run;
        let registered = self
            .registry
            .get(instance)
            .filter(|_| in_time && self.rooms.takes_players(instance));
        let Some(registered) = registered else {
            self.withdraw(account, instance);
            if is_late {
                self.rooms.members.remove(&character);
                self.rooms.tell(RoomNotice::LateReturn { run, character });
            } else {
                self.drop_member(character);
            }
            return None;
        };
        let selection = Selection {
            instance,
            zone_endpoint: registered.endpoint,
            zone: registered.zone(),
            channel: registered.entry.key.channel,
        };
        self.drop_old_player(account);
        self.tickets.insert(
            key.clone(),
            Ticket {
                account: session.clone(),
                character,
                instance,
                admission: None,
                // The character list leads back into the room.
                is_fresh_entry: true,
            },
            now,
        );
        tracing::info!(
            account_id = account.0,
            character_id = character.0,
            instance_id = instance.0,
            "character selected; it goes back to its room"
        );
        Some(selection)
    }

    fn away_too_long(&self, member: &Member, now: Instant) -> bool {
        let limit = self
            .rooms
            .open
            .get(&member.instance)
            .and_then(|room| room.away_limit);
        match (limit, member.away_since) {
            (Some(limit), Some(since)) => now.saturating_duration_since(since) >= limit,
            _ => false,
        }
    }
}

/// Sends `input` from a task of its own: World never awaits an instance's queue.
fn send(tx: mpsc::Sender<InstanceInput>, input: InstanceInput) {
    tokio::spawn(async move {
        // A closed queue means the instance has ended; its closure report decides the rest.
        let _ = tx.send(input).await;
    });
}

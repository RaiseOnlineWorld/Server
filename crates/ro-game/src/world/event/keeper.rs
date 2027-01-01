//! The keeper of the rooms: opens a room (record, instance, World), lets a group in (record and charge
//! first, then the move), closes it, and writes what World reports.
//!
//! **Order.** What costs something is committed before anybody moves, and a room's end is committed before
//! anybody is sent home. So a stop of the server at any point leaves records that say exactly what is owed,
//! and [`release_rooms_of_last_run`] settles them at the next boot.
//!
//! **Not cancelled halfway.** [`RoomKeeper::open`] and [`RoomKeeper::enter`] do their work in a task of
//! their own: a caller that stops waiting (a closed connection, a timeout) never leaves a paid entry behind
//! that nobody moves.
//!
//! **Failures.** A write that fails for a passing reason is tried again until it succeeds; every write that
//! is tried again is one of those that change nothing the second time. One the database refuses for good is
//! an `error` line, and the next boot tries it once more.

use std::sync::Arc;
use std::sync::atomic::{AtomicI32, Ordering};
use std::time::Duration;

use jiff::Timestamp;
use ro_content::Content;
use ro_db::{
    DbError, EndReason, EnterBatch, EnterError, EnteringCharacter, EntryCharge, EventRoomRunId,
    EventRunId, NewRoomRun, OpenRoomRunError, Release, ReleasedEntry, RoomEnd, RoomOpener,
};
use ro_protocol::enums::{EevtRoomStatement, RoomType};
use ro_util::{CharacterId, Clock, EventId, ZoneId};
use tokio::sync::mpsc;
use tokio::time::MissedTickBehavior;

use super::RoomLedger;
use super::finish::Finishing;
use crate::event::dungeon::port::RosterMember;
use crate::instance::InstanceInput;
use crate::reward::tell_parked;
use crate::world::channels::ChannelRules;
use crate::world::room::{RoomEntrant, RoomKey, RoomNotice, RoomOpen, RoomRefusal};
use crate::world::room_moves::wall_time;
use crate::world::{EndpointId, WorldHandle};

/// How often World sweeps its rooms.
const SWEEP_INTERVAL: Duration = Duration::from_secs(1);
/// The first wait before a failed write is tried again; doubled up to [`RETRY_MAX`].
const RETRY_INITIAL: Duration = Duration::from_millis(250);
/// The longest wait between two tries.
const RETRY_MAX: Duration = Duration::from_secs(10);

/// A room to open.
#[derive(Debug, Clone, PartialEq)]
pub struct RoomPlan {
    /// The event.
    pub event: EventId,
    /// The `RoomType` of its zone (`zone_definition.room_type`, which the level's room actor sets: Dungeon in the
    /// dungeons, PartyvsParty in L_8v8Arena; P11-028): what the 0x31 block and `game.character_event_room` carry, as
    /// `ClientEventStartNotify` does. `RoomType::None` for a zone without a row.
    pub room_type: RoomType,
    /// The occurrence it belongs to; `None` for a dungeon a player opens.
    pub occurrence: Option<EventRunId>,
    /// The zone.
    pub zone: ZoneId,
    /// The level it loads; `None` = the zone's default level.
    pub level_path: Option<String>,
    /// `EDungeonDifficulty`.
    pub difficulty: Option<u8>,
    /// Who opens it.
    pub opened_by: RoomOpener,
    /// The most members.
    pub capacity: u32,
    /// Everybody a dungeon is opened for; empty for a room of an event.
    pub roster: Vec<RosterMember>,
    /// How long a member without a connection keeps its place ([`RoomOpen::away_limit`]).
    pub away_limit: Option<Duration>,
    /// How long it runs at most.
    pub duration: Option<Duration>,
}

impl RoomPlan {
    /// The `RoomType` a room of `zone` carries ([`Self::room_type`]): the zone's `zone_definition.room_type`,
    /// `RoomType::None` for a zone without a row.
    pub fn room_type_of(content: &Content, zone: ZoneId) -> RoomType {
        content
            .zones
            .definition(zone)
            .map_or(RoomType::None, |definition| definition.room_type)
    }
}

/// A running instance for a room, and how it is reached.
#[derive(Debug)]
pub struct SpawnedRoom {
    /// The zone's name.
    pub name: String,
    /// The rules of the zone's first channel.
    pub rules: ChannelRules,
    /// The channel of the endpoint row that serves the zone: what the client is told at the entry (K349).
    pub channel: crate::world::ChannelNo,
    /// The endpoint that serves the zone.
    pub endpoint: EndpointId,
    /// Its advertised address.
    pub address: Option<std::net::SocketAddr>,
    /// The instance.
    pub handle: crate::instance::InstanceHandle,
}

/// Why no instance was started for a room.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RoomSpawnError {
    /// No endpoint of this server serves the zone: the operator adds it with the game-server command.
    #[error("no endpoint of this server serves zone {}", .0.0)]
    NoEndpoint(ZoneId),
    /// The content cannot open the zone or the level.
    #[error("{0}")]
    Content(String),
}

/// Starts the instance of a room (R-ARCH-8): the server's wiring, or a fake of the tests. It may take a
/// while (the level's monsters are placed), so the keeper calls it off the async threads.
pub trait RoomSpawner: Send + Sync {
    /// Starts an instance of `plan`'s zone and level.
    ///
    /// # Errors
    /// [`RoomSpawnError`]; nothing runs then.
    fn spawn(&self, plan: &RoomPlan, room: i32) -> Result<SpawnedRoom, RoomSpawnError>;
}

/// An open room.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenedRoom {
    /// Its row.
    pub run: EventRoomRunId,
    /// Its zone and number.
    pub key: RoomKey,
    /// Its event.
    pub event: EventId,
    /// The `RoomType` of its zone ([`RoomPlan::room_type`]).
    pub room_type: RoomType,
}

/// Why a room was not opened. Nothing of it is left then.
#[derive(Debug, thiserror::Error)]
pub enum OpenRoomError {
    /// Its instance could not be started.
    #[error(transparent)]
    Spawn(#[from] RoomSpawnError),
    /// World refused it.
    #[error(transparent)]
    Refused(#[from] RoomRefusal),
    /// Its record could not be written.
    #[error(transparent)]
    Record(#[from] OpenRoomRunError),
    /// The task that opens it ended without an answer (the server stops).
    #[error("the room was not opened: its task ended")]
    Aborted,
}

/// One member of a group that enters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoomMember {
    /// Who, which team, where in the room, and where to when the old zone is full.
    pub entrant: RoomEntrant,
    /// What it pays.
    pub charge: EntryCharge,
}

/// Why nobody of a group entered. Whatever they had paid is back, or comes back as soon as the database
/// answers.
#[derive(Debug, thiserror::Error)]
pub enum EnterRoomError {
    /// The records or the charges were refused.
    #[error(transparent)]
    Record(#[from] EnterError),
    /// World moved nobody.
    #[error(transparent)]
    Refused(#[from] RoomRefusal),
    /// The task that moves them ended without an answer (the server stops); the next boot settles it.
    #[error("the entry was not finished: its task ended")]
    Aborted,
}

/// What [`release_rooms_of_last_run`] found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ReleasedRooms {
    /// Rooms that had no end.
    pub rooms: usize,
    /// Characters that were in them and had arrived: nothing came back.
    pub arrived: usize,
    /// Characters that never arrived: their charges are back.
    pub unused: usize,
    /// Records left of rooms that had ended.
    pub leftover: u64,
}

/// The boot's step for rooms (D7, steps 1 and 2): no room outlives its server, so every run without an end
/// is ended with `server_stop`, and every character is free to enter the game at its saved place. Runs
/// before anybody can log in. Each room is one transaction: a stop in between is finished by the next boot.
///
/// # Errors
/// [`DbError`]: the server must not let players in then.
pub async fn release_rooms_of_last_run(
    ledger: &dyn RoomLedger,
    clock: &dyn Clock,
) -> Result<ReleasedRooms, DbError> {
    let mut released = ReleasedRooms::default();
    for open in ledger.open_ones().await? {
        let end = ledger
            .end(open.run, EndReason::ServerStop, wall_time(clock))
            .await?;
        if let RoomEnd::Ended(entries) = end {
            let arrived = entries.iter().filter(|entry| entry.arrived).count();
            released.rooms = released.rooms.saturating_add(1);
            released.arrived = released.arrived.saturating_add(arrived);
            released.unused = released
                .unused
                .saturating_add(entries.len().saturating_sub(arrived));
        }
    }
    released.leftover = ledger.clear_ended().await?;
    Ok(released)
}

/// Opens rooms, lets groups in and keeps the records. One per server, shared by whoever opens rooms.
pub struct RoomKeeper {
    world: WorldHandle,
    ledger: Arc<dyn RoomLedger>,
    spawner: Arc<dyn RoomSpawner>,
    clock: Arc<dyn Clock>,
    /// The number of the last opened room. One count for all zones: no two rooms of this server run share
    /// a number.
    last_room: AtomicI32,
    finishing: Finishing,
}

impl RoomKeeper {
    /// The keeper of `world`'s rooms.
    pub fn new(
        world: WorldHandle,
        ledger: Arc<dyn RoomLedger>,
        spawner: Arc<dyn RoomSpawner>,
        clock: Arc<dyn Clock>,
    ) -> Arc<Self> {
        Arc::new(Self {
            world,
            ledger,
            spawner,
            clock,
            last_room: AtomicI32::new(0),
            finishing: Finishing::default(),
        })
    }

    pub(super) fn world(&self) -> &WorldHandle {
        &self.world
    }

    pub(super) fn ledger(&self) -> &dyn RoomLedger {
        &*self.ledger
    }

    pub(super) fn finishing(&self) -> &Finishing {
        &self.finishing
    }

    pub(super) fn now(&self) -> Timestamp {
        wall_time(&*self.clock)
    }

    /// Opens a room: its record, its instance, its place in World.
    ///
    /// # Errors
    /// [`OpenRoomError`]; the instance is stopped and the record ended (`cancelled`) then.
    pub async fn open(self: &Arc<Self>, plan: RoomPlan) -> Result<OpenedRoom, OpenRoomError> {
        let keeper = Arc::clone(self);
        tokio::spawn(async move { keeper.open_now(plan).await })
            .await
            .unwrap_or(Err(OpenRoomError::Aborted))
    }

    async fn open_now(&self, plan: RoomPlan) -> Result<OpenedRoom, OpenRoomError> {
        // Before anything is started: a zone the client has no number for (World checks it again).
        if plan.zone.0 <= 0 {
            return Err(RoomRefusal::NoWireNumber(plan.zone).into());
        }
        // Room numbers start at 1 and never wrap in the life of a server; a wrapped one would be refused by
        // the table while its room is open.
        let room = self
            .last_room
            .fetch_add(1, Ordering::Relaxed)
            .wrapping_add(1);
        let at = self.now();
        let run = self
            .ledger
            .open(&NewRoomRun {
                event: plan.event,
                occurrence: plan.occurrence,
                zone: plan.zone,
                room,
                difficulty: plan.difficulty.map(i16::from),
                opened_by: plan.opened_by,
                state: i16::from(u8::from(EevtRoomStatement::WaitingTeleport)),
                ends_at: plan.duration.and_then(|length| at.checked_add(length).ok()),
                at,
            })
            .await?;
        match self.start(run, room, plan).await {
            Ok(opened) => Ok(opened),
            Err(error) => {
                tracing::warn!(room_run = run.0, %error, "room not opened; its record is ended");
                self.end(run, EndReason::Cancelled).await;
                Err(error)
            }
        }
    }

    async fn start(
        &self,
        run: EventRoomRunId,
        room: i32,
        plan: RoomPlan,
    ) -> Result<OpenedRoom, OpenRoomError> {
        let opened = OpenedRoom {
            run,
            key: RoomKey {
                zone: plan.zone,
                room,
            },
            event: plan.event,
            room_type: plan.room_type,
        };
        let (capacity, away_limit) = (plan.capacity, plan.away_limit);
        let spawner = Arc::clone(&self.spawner);
        let spawned = tokio::task::spawn_blocking(move || spawner.spawn(&plan, room))
            .await
            .map_err(|_| OpenRoomError::Aborted)??;
        let instance = spawned.handle.tx.clone();
        let open = RoomOpen {
            run,
            key: opened.key,
            event: opened.event,
            room_type: opened.room_type,
            name: spawned.name,
            rules: spawned.rules,
            channel: spawned.channel,
            endpoint: spawned.endpoint,
            address: spawned.address,
            capacity,
            away_limit,
            handle: spawned.handle,
        };
        if let Err(refusal) = self.world.open_room(open).await {
            // World does not know the instance: nobody else would stop it.
            let _ = instance.send(InstanceInput::Shutdown).await;
            return Err(refusal.into());
        }
        Ok(opened)
    }

    /// Lets a group into `room`: all of them or nobody. The records and charges are committed first; when
    /// World then cannot move one of them, everybody's record is released and paid back.
    ///
    /// # Errors
    /// [`EnterRoomError`].
    pub async fn enter(
        self: &Arc<Self>,
        room: OpenedRoom,
        members: Vec<RoomMember>,
    ) -> Result<(), EnterRoomError> {
        let keeper = Arc::clone(self);
        tokio::spawn(async move { keeper.enter_now(room, members).await })
            .await
            .unwrap_or(Err(EnterRoomError::Aborted))
    }

    async fn enter_now(
        &self,
        room: OpenedRoom,
        members: Vec<RoomMember>,
    ) -> Result<(), EnterRoomError> {
        let batch = self.batch(room, &members);
        let entered = self.ledger.enter(&batch).await;
        if let Err(error) = entered {
            if let EnterError::Db(DbError::CommitUnknown(_)) = &error {
                // The records may be there; whoever has none is not touched.
                self.release_all(&batch).await;
            }
            return Err(error.into());
        }
        self.move_in(room, &batch, &members).await
    }

    /// The records of a group that is to enter `room` now.
    pub fn batch(&self, room: OpenedRoom, members: &[RoomMember]) -> EnterBatch {
        EnterBatch {
            run: room.run,
            room_type: i16::from(u8::from(room.room_type)),
            members: members
                .iter()
                .map(|member| EnteringCharacter {
                    character: member.entrant.character,
                    team: member.entrant.team.map_or(0, |team| i16::from(team.get())),
                    charge: member.charge,
                })
                .collect(),
            at: self.now(),
        }
    }

    /// Moves a group into `room` whose records are committed already: a member that paid with a key wrote
    /// them with its own item transaction. When World cannot move one of them, everybody's record is
    /// released and paid back.
    ///
    /// # Errors
    /// [`EnterRoomError`].
    pub async fn enter_paid(
        self: &Arc<Self>,
        room: OpenedRoom,
        members: Vec<RoomMember>,
    ) -> Result<(), EnterRoomError> {
        let keeper = Arc::clone(self);
        tokio::spawn(async move {
            let batch = keeper.batch(room, &members);
            keeper.move_in(room, &batch, &members).await
        })
        .await
        .unwrap_or(Err(EnterRoomError::Aborted))
    }

    async fn move_in(
        &self,
        room: OpenedRoom,
        batch: &EnterBatch,
        members: &[RoomMember],
    ) -> Result<(), EnterRoomError> {
        let entrants = members.iter().map(|member| member.entrant).collect();
        if let Err(refusal) = self.world.enter_room(room.run, entrants).await {
            tracing::info!(room_run = room.run.0, %refusal, "nobody enters the room; entries go back");
            self.release_all(batch).await;
            return Err(refusal.into());
        }
        Ok(())
    }

    async fn release_all(&self, batch: &EnterBatch) {
        for member in &batch.members {
            self.release(batch.run, member.character).await;
        }
    }

    /// Closes a room without paying: its end is written, then everybody inside goes home. `false` = it had
    /// ended before. Safe to call twice, and while it closes already.
    pub async fn close(&self, run: EventRoomRunId, reason: EndReason) -> bool {
        let ended = self.end(run, reason).await;
        // Also when the end was written before: a room that pays writes its own end ([`super::finish`]).
        let _ = self.world.close_room(run).await;
        self.finishing.forget(run);
        ended
    }

    /// Writes what World reports, in order, and has it sweep its rooms. Ends when World is gone.
    pub async fn serve(self: Arc<Self>, mut notices: mpsc::UnboundedReceiver<RoomNotice>) {
        // A task of its own: a write that waits for the database must not stop the deadlines.
        let world = self.world.clone();
        let sweeper = tokio::spawn(async move {
            let mut interval = tokio::time::interval(SWEEP_INTERVAL);
            interval.set_missed_tick_behavior(MissedTickBehavior::Delay);
            loop {
                interval.tick().await;
                if world.sweep_rooms().await.is_err() {
                    break;
                }
            }
        });
        while let Some(notice) = notices.recv().await {
            self.write(notice).await;
        }
        sweeper.abort();
    }

    /// Writes one report of World.
    pub async fn write(&self, notice: RoomNotice) {
        match notice {
            RoomNotice::EntryUnused { run, character } => self.release(run, character).await,
            // The room is being paid: its record goes with the end, or right after it.
            RoomNotice::Left { run, character }
                if self.finishing.leaves_while_paid(run, character) => {}
            RoomNotice::Left { run, character } => self.leave(run, character).await,
            RoomNotice::LateReturn { run, character } => self.pay_late(run, character).await,
            RoomNotice::Empty { run } => {
                self.end(run, EndReason::Empty).await;
            }
            RoomNotice::Failed { run, panicked } => {
                tracing::error!(
                    room_run = run.0,
                    panicked,
                    "room failed; its records are released"
                );
                self.end(run, EndReason::InstanceFailed).await;
                // A room paid before: its late members' places were given up with World's notices.
                self.finishing.instance_ended(run);
            }
        }
    }

    /// Gives the entry of a character that never arrived back; nothing happens for one without a record.
    pub async fn release(&self, run: EventRoomRunId, character: CharacterId) {
        let released = retried("release of a room entry", || {
            self.ledger.release(run, character)
        })
        .await;
        match released {
            Some(Release::Released(charge)) => {
                tracing::info!(
                    character_id = character.0,
                    room_run = run.0,
                    ?charge,
                    "unused room entry given back"
                );
                if matches!(charge, EntryCharge::Item { .. }) {
                    tell_parked(&self.world, &[character]).await;
                }
            }
            // The arrival was written while World thought otherwise (its answer was lost): spent.
            Some(Release::Arrived) => self.leave(run, character).await,
            Some(Release::NoRecord) | None => {}
        }
    }

    /// Tells who gets a key back that it waits.
    pub(super) async fn tell_returned_keys(&self, released: &[ReleasedEntry]) {
        let keys: Vec<CharacterId> = released
            .iter()
            .filter(|entry| !entry.arrived && matches!(entry.charge, EntryCharge::Item { .. }))
            .map(|entry| entry.character)
            .collect();
        tell_parked(&self.world, &keys).await;
    }

    pub(super) async fn leave(&self, run: EventRoomRunId, character: CharacterId) {
        let _ = retried("leave of a room", || self.ledger.leave(run, character)).await;
    }

    /// `true` when this call ended the run.
    pub(super) async fn end(&self, run: EventRoomRunId, reason: EndReason) -> bool {
        let at = self.now();
        match retried("end of a room", || self.ledger.end(run, reason, at)).await {
            Some(RoomEnd::Ended(entries)) => {
                tracing::info!(
                    room_run = run.0,
                    reason = reason.as_str(),
                    records = entries.len(),
                    unused = entries.iter().filter(|entry| !entry.arrived).count(),
                    "room ended"
                );
                self.tell_returned_keys(&entries).await;
                true
            }
            Some(RoomEnd::AlreadyEnded) | None => false,
        }
    }
}

/// Runs `write` until it succeeds; `None` when the database refuses it for good. Only for writes that
/// change nothing the second time.
pub(super) async fn retried<'a, T>(
    what: &'static str,
    write: impl Fn() -> super::LedgerFuture<'a, Result<T, DbError>>,
) -> Option<T> {
    let mut wait = RETRY_INITIAL;
    loop {
        match write().await {
            Ok(done) => return Some(done),
            Err(error) if error.is_transient() => {
                tracing::warn!(what, %error, wait_ms = wait.as_millis(), "room record not written; tried again");
                tokio::time::sleep(wait).await;
                wait = wait.saturating_mul(2).min(RETRY_MAX);
            }
            Err(error) => {
                tracing::error!(what, %error, "room record not written; the next boot settles it");
                return None;
            }
        }
    }
}

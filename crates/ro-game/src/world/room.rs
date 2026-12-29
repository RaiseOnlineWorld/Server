//! Rooms (Phase 7 Task 4a; plan decisions D3 to D5): what World is asked and what it answers. The moves
//! themselves are in `room_moves.rs`, the durable side in [`super::event`].
//!
//! A room is an instance of an event's or a dungeon's zone, opened at runtime behind the endpoint that
//! serves the zone. Several rooms share one endpoint: the credential a client logs in with is bound to one
//! instance, so it decides which room the client enters (K12). A room is no channel: it is in no channel
//! list, no selection and no gate leads to it, and only a member of it is admitted.
//!
//! **Where a member is.** World keeps every member of every open room, from the paid entry until it is
//! home:
//!
//! | The member | Its connection ends | It logs in again |
//! |---|---|---|
//! | is on the way, never arrived | the entry comes back once its credential is gone | into the room while it is a member, else at the old place |
//! | is inside | the place is kept: [`RoomOpen::away_limit`], or until the room ends | into the room |
//! | goes home, or the room closes | the record goes | at the old place |
//! | is inside when the result is decided ([`RoomRoll`]) | it was paid | at the old place |
//! | lost its connection a moment before that | the record waits 60 s | at the old place, and is paid |
//!
//! World's memory decides, never the database: rooms do not outlive the process, and the next boot releases
//! every record ([`super::event::release_rooms_of_last_run`]).

use std::net::SocketAddr;
use std::num::NonZeroU8;
use std::time::Duration;

use glam::Vec3;
use ro_content::{EventSettingKey as Key, EventSettings, Nation};
use ro_db::EventRoomRunId;
use ro_protocol::enums::{EevtRoomType, RoomType};
use ro_util::{CharacterId, EventId, ZoneId};

use super::channels::{ChannelNo, ChannelRules};
use super::routing::EndpointId;
use super::transfer::{TransferIssued, TransferRefusal};
use super::{AdmissionId, WorldError};
use crate::instance::{InstanceHandle, InstanceId};

/// One room: the zone it is an instance of and its number there (`RoomID`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RoomKey {
    /// The zone's main number. Every room of the zone has this number on the wire.
    pub zone: ZoneId,
    /// The room's number, from 1. The 0x31 block tells it to the client.
    pub room: i32,
}

/// The limits of rooms. All guessed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoomLimits {
    /// Rooms open at once on this server.
    pub maximum_open_rooms: usize,
    /// How long a room stays open with nobody inside or on the way.
    pub empty_room_grace: Duration,
    /// How long a closing room waits for its players to go home before it stops with them.
    pub room_close_force: Duration,
}

impl RoomLimits {
    /// The numbers of `content.mechanic_setting`.
    pub fn of(settings: &EventSettings) -> Self {
        Self {
            maximum_open_rooms: usize::try_from(settings.count(Key::EventMaximumOpenRooms))
                .unwrap_or(1),
            empty_room_grace: settings.duration(Key::EventEmptyRoomGraceMs),
            room_close_force: settings.duration(Key::EventRoomCloseForceMs),
        }
    }
}

impl Default for RoomLimits {
    fn default() -> Self {
        Self::of(&EventSettings::seeded())
    }
}

/// A room World opens: a running instance and how it is reached.
#[derive(Debug)]
pub struct RoomOpen {
    /// Its row of `game.event_room_run`.
    pub run: EventRoomRunId,
    /// Its zone and number.
    pub key: RoomKey,
    /// Its event.
    pub event: EventId,
    /// `EEVTRoomType`; `None` = none the client knows.
    pub room_type: Option<EevtRoomType>,
    /// The zone's name, for the logs and the client's zone name.
    pub name: String,
    /// The rules of the zone's first channel.
    pub rules: ChannelRules,
    /// The channel the client is told at the entry (`ZoneKanalID`): the channel of the endpoint row that
    /// serves the zone. The client is told the zone's own number in every case (K349: the official snowball
    /// room is zone 18501, channel 6, and the client shows 18501).
    pub channel: ChannelNo,
    /// The endpoint that serves the zone.
    pub endpoint: EndpointId,
    /// The endpoint's advertised address.
    pub address: Option<SocketAddr>,
    /// The most members at once, the ones without a connection included.
    pub capacity: u32,
    /// How long a member without a connection keeps its place (D5: 60 s in a war event); `None` = until
    /// the room ends (a dungeon).
    pub away_limit: Option<Duration>,
    /// The running instance.
    pub handle: InstanceHandle,
}

/// A position with the direction the player looks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoomPlace {
    /// Centimetres.
    pub position: Vec3,
    /// Degrees.
    pub rotation_yaw: f32,
}

/// Where a member goes when it leaves the room.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HomePlace {
    /// The zone.
    pub zone: ZoneId,
    /// The channel it was on; another one is taken when this one is full or closed.
    pub channel: Option<ChannelNo>,
    /// The spot.
    pub place: RoomPlace,
}

/// One character that is to enter a room. Its record and its charge are committed already.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoomEntrant {
    /// The character.
    pub character: CharacterId,
    /// Its team; `None` outside team events.
    pub team: Option<NonZeroU8>,
    /// Where it stands in the room, at every entry.
    pub start: RoomPlace,
    /// Where it goes when no channel of its old zone takes it: the start place of its nation.
    pub fallback: Option<HomePlace>,
}

/// What a player inside a room knows of it, from its admission to its leave.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoomSeat {
    /// The room's row.
    pub run: EventRoomRunId,
    /// Its zone and number.
    pub key: RoomKey,
    /// Its event.
    pub event: EventId,
    /// `EEVTRoomType`; `None` = none the client knows.
    pub room_type: Option<EevtRoomType>,
    /// The player's team; `None` outside team events.
    pub team: Option<NonZeroU8>,
    /// Where the character is saved while it is inside: the place it came from (rule 10 of the plan).
    pub home: HomePlace,
}

/// Team A of a room with two teams (`myTeamNumber` 1, RE 7-03).
pub const TEAM_A: u8 = 1;
/// Team B of a room with two teams (`myTeamNumber` 2, RE 7-03).
pub const TEAM_B: u8 = 2;

/// The nation whose start and town points `team` of a room stands at: team A at the Karus ones, team B at
/// the El Morad ones, as the levels place them (the entry, and the town revive: P9-482). `None` for no team
/// of two.
pub fn side_of_team(team: NonZeroU8) -> Option<Nation> {
    match team.get() {
        TEAM_A => Some(Nation::Karus),
        TEAM_B => Some(Nation::Elmorad),
        _ => None,
    }
}

impl RoomSeat {
    /// The nation whose points the player's team uses ([`side_of_team`]); `None` outside team events.
    pub fn side(&self) -> Option<Nation> {
        self.team.and_then(side_of_team)
    }

    /// The `RoomType` of a room, as the 0x31 block and `game.character_event_room` carry it. Which of its
    /// values goes with which event is guessed: `Dungeon` for the dungeons and clan bosses of
    /// `EEVTRoomType` (100 and above), `Event` for the rest.
    pub fn room_type_of(kind: Option<EevtRoomType>) -> RoomType {
        const FIRST_DUNGEON: u8 = 100;
        match kind {
            Some(kind) if u8::from(kind) >= FIRST_DUNGEON => RoomType::Dungeon,
            _ => RoomType::Event,
        }
    }

    /// The 0x31 block's `RoomType` ([`Self::room_type_of`]).
    pub fn wire_room_type(&self) -> RoomType {
        Self::room_type_of(self.room_type)
    }

    /// The event's number on the wire: a provisional (negative) one is never sent, its positive
    /// counterpart stands for it (guessed, G-P7-01).
    pub fn wire_event_id(&self) -> i32 {
        self.event.0.saturating_abs()
    }
}

/// Why World refused a request about a room. Nothing was changed then.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum RoomRefusal {
    /// The zone's number is provisional: no client could be sent there (G-P7-05).
    #[error("zone {} has no number the client knows", .0.0)]
    NoWireNumber(ZoneId),
    /// `RoomLimits::maximum_open_rooms` rooms are open.
    #[error("too many rooms are open")]
    TooManyRooms,
    /// The room, its run or its instance is registered already.
    #[error("the room is open already")]
    AlreadyOpen,
    /// The endpoint has no advertised IPv4 address.
    #[error("the endpoint has no advertised IPv4 address")]
    NoAddress,
    /// The room is not open, or closes.
    #[error("the room is not open")]
    NotOpen,
    /// The room has not enough free places for all of them.
    #[error("the room is full")]
    Full,
    /// The character cannot be moved now: it is not in the game, moves already, is in a room, or its
    /// account has no live session. Nobody of its group was moved.
    #[error("character {} cannot be moved now", .0.0)]
    NotReady(CharacterId),
    /// The character is in no room.
    #[error("the character is in no room")]
    NotInRoom,
    /// No place outside takes the character.
    #[error("no way home: {0}")]
    NoWayHome(TransferRefusal),
    /// The RNG kept producing values that are already in use.
    #[error("no unused TeleportHash could be drawn")]
    CredentialCollision,
    /// The server stops: no room is opened and nobody enters one.
    #[error("the server is stopping")]
    Stopping,
    /// World has ended.
    #[error("world is shut down")]
    WorldGone,
}

impl From<WorldError> for RoomRefusal {
    fn from(_: WorldError) -> Self {
        // A request about a room has no other World error: every refusal is a value of this enum.
        Self::WorldGone
    }
}

/// What World tells the keeper of the rooms' records ([`super::event::RoomKeeper`]), in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoomNotice {
    /// The credential of an entry is gone and the member never arrived, as far as World knows: its record
    /// goes and its charge comes back, unless the database knows of an arrival.
    EntryUnused {
        /// The room.
        run: EventRoomRunId,
        /// The character.
        character: CharacterId,
    },
    /// A member left for good: its record goes, nothing comes back.
    Left {
        /// The room.
        run: EventRoomRunId,
        /// The character.
        character: CharacterId,
    },
    /// A member of a settled room logged in again in time ([`RoomRoll::late`]): it is on its way to its old
    /// zone, no member any more, and still to be paid.
    LateReturn {
        /// The room.
        run: EventRoomRunId,
        /// The character.
        character: CharacterId,
    },
    /// Nobody was inside for too long; World closes the room.
    Empty {
        /// The room.
        run: EventRoomRunId,
    },
    /// The room's instance ended without being asked to.
    Failed {
        /// The room.
        run: EventRoomRunId,
        /// Whether it panicked.
        panicked: bool,
    },
}

/// World moves a player into a room or out of it (`InstanceInput::Room`).
#[derive(Debug, Clone, PartialEq)]
pub struct RoomOrder {
    /// The player.
    pub character: CharacterId,
    /// Its admission; an order for an older one is dropped.
    pub admission: AdmissionId,
    /// The move.
    pub step: RoomStep,
}

/// The move of a [`RoomOrder`].
#[derive(Debug, Clone, PartialEq)]
pub enum RoomStep {
    /// Into a room. The final save keeps the place the player leaves.
    Enter(TransferIssued),
    /// Home. A dead player is revived first.
    Return {
        /// Where the client goes.
        issued: TransferIssued,
        /// Where it stands there.
        place: RoomPlace,
    },
    /// No zone takes the player: it is disconnected, saved alive at its old place, and logs in there.
    Disconnect(TransferRefusal),
}

/// Who is in a room when its result is decided.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RoomRoll {
    /// Connected and inside, dead or alive.
    pub inside: Vec<CharacterId>,
    /// They had arrived and lost the connection a moment ago.
    pub late: Vec<CharacterId>,
}

/// One open room, for the admin view and the tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoomView {
    /// The room's row.
    pub run: EventRoomRunId,
    /// Its zone and number.
    pub key: RoomKey,
    /// Its instance.
    pub instance: InstanceId,
    /// Its members, wherever they are.
    pub members: usize,
    /// The members inside.
    pub inside: usize,
    /// Whether its result is decided: nobody comes in or back.
    pub settled: bool,
    /// Whether it closes.
    pub closing: bool,
}

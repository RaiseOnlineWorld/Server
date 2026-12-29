//! What World shows outside the game: the admin API's `GET /sessions` and `GET /world/instances`
//! (spec 14) and the side services' view of a login session (the clan socket's acting character,
//! `ro_social::ActorDirectory`). Built by World from its own records on request; no credential value
//! is ever part of it (R-SEC-1).

use ro_db::EventRoomRunId;
use ro_util::{AccountId, CharacterId, ZoneId};
use serde::Serialize;

use super::ChannelEntry;
use crate::instance::{InstanceHandle, InstanceId};

/// The character a live login session plays or has selected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionCharacter {
    /// The account of the session.
    pub account: AccountId,
    /// The character: the one in the game, else the one being admitted, else the one the session's
    /// zone ticket names.
    pub character: CharacterId,
}

/// The player in the game behind a peer address (the chat socket's development binding, Phase 2
/// Task 18): its admission's identity and where it plays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerCharacter {
    /// The account.
    pub account: AccountId,
    /// `game.account.authority` at the admission.
    pub authority: i32,
    /// The character.
    pub character: CharacterId,
    /// The character name.
    pub name: String,
    /// The character's nation (catalog enum `Nation`).
    pub nation: i32,
    /// The instance the character plays in.
    pub instance: InstanceId,
    /// The zone of the instance.
    pub zone: ZoneId,
    /// The wire zone number of the instance: channel n of zone M is M + n - 1 (K113 Q2).
    pub zone_number: i32,
}

/// One account World knows of: a live login session, a player in the game, or both.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SessionView {
    /// The account id.
    pub account_id: i64,
    /// The login name, while the account has a live session.
    pub login_name: Option<String>,
    /// Whether the account has a live login session.
    pub session_live: bool,
    /// The character in the game, if any.
    pub character_id: Option<i64>,
    /// The instance the character is in.
    pub instance_id: Option<u32>,
    /// The admission the character came in with.
    pub admission: Option<u64>,
}

/// An open channel or room and where it stands, for the event service.
#[derive(Debug, Clone)]
pub struct InstancePlace {
    /// The instance.
    pub handle: InstanceHandle,
    /// The zone.
    pub zone: ZoneId,
    /// The channel; the zone's first one for a room.
    pub channel: u16,
    /// The room's row; `None` for a channel.
    pub room: Option<EventRoomRunId>,
}

/// One registered instance (channel).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InstanceView {
    /// The instance id.
    pub instance_id: u32,
    /// Its zone.
    pub zone_id: i32,
    /// The endpoint (ZonePort pair) that serves it.
    pub endpoint_id: u32,
    /// Its channel number within the zone, from 1.
    pub channel: u32,
    /// Characters admitted to it whose leave World has not been told of.
    pub players: usize,
    /// Seats held by live zone tickets and admissions in progress.
    pub reserved: usize,
}

/// World's records at one moment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WorldOverview {
    /// Accounts with a live session or a player in the game, in account order.
    pub sessions: Vec<SessionView>,
    /// Registered instances in registration (channel) order.
    pub instances: Vec<InstanceView>,
}

/// One channel and how full it is (the GM panel's zone list, Phase 8 Task 21).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelLoad {
    /// Its entry in the zone's channel list.
    pub entry: ChannelEntry,
    /// The players in it.
    pub players: u32,
    /// Its seats.
    pub capacity: u32,
    /// The UDP port players reach it at.
    pub port: Option<u16>,
}

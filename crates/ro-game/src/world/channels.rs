//! Channels (spec 8 as amended by Phase 2 Task 2; K113 Q2/Q3, K119 (1)).
//!
//! Channel *n* of the zone with main number *M* is its own instance with its own zone endpoint (its
//! own ZonePort pair) and the wire zone number *M + n − 1*: Dorion 1 = 7000, Dorion 2 = 7001
//! (official session, Task 13). The channels of a server are rows of the game-server tables
//! (`game.game_server_endpoint_zone`, K116); the server wiring opens one per row at boot
//! ([`super::WorldHandle::open_channel`]). Inside the zone the client lists the channels from
//! `SocialGameState_C.zoneChannelInfo` (wire zone number, "`<Zone> n`", the channel's rules; no
//! load), which World sends to every instance of the zone when a channel opens or closes
//! ([`ChannelEntry`]).

use std::net::SocketAddr;
use std::num::NonZeroU16;

use ro_util::ZoneId;

use super::routing::EndpointId;
use crate::instance::InstanceHandle;

/// A channel number, from 1 (the `ChannelId` of `ChannelSpesificRulesData`, the "n" of
/// "`<Zone> n`").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ChannelNo(NonZeroU16);

impl ChannelNo {
    /// Channel 1, the only channel of a single-channel zone.
    pub const FIRST: Self = Self(NonZeroU16::MIN);

    /// Channel `n`; `None` for 0.
    pub const fn new(n: u16) -> Option<Self> {
        match NonZeroU16::new(n) {
            Some(n) => Some(Self(n)),
            None => None,
        }
    }

    /// The number.
    pub const fn get(self) -> u16 {
        self.0.get()
    }
}

impl std::fmt::Display for ChannelNo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

/// One channel: a zone (its main number) and the channel number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ChannelKey {
    /// The zone's main number (`content.zone_definition.zone_id`).
    pub zone: ZoneId,
    /// The channel number.
    pub channel: ChannelNo,
}

impl ChannelKey {
    /// Channel `channel` of `zone`.
    pub const fn new(zone: ZoneId, channel: ChannelNo) -> Self {
        Self { zone, channel }
    }

    /// The zone number the client is sent for this channel ([`wire_zone_number`]).
    pub fn wire_zone_number(self) -> Option<ZoneId> {
        wire_zone_number(self.zone, self.channel)
    }
}

/// The wire zone number of channel `channel` of `zone`: `zone + channel − 1` (K113 Q2; 0x35
/// `zoneNumber`, `zoneChannelInfo.m_nZoneNumber`); `None` when it does not fit an `i32`, and for a
/// provisional zone number ([`ZoneId::is_provisional`], Phase 5 Task 5b): such a number is ours, never the
/// client's, so it never goes on the wire.
pub fn wire_zone_number(zone: ZoneId, channel: ChannelNo) -> Option<ZoneId> {
    if zone.is_provisional() {
        return None;
    }
    // channel >= 1, so `channel - 1` cannot underflow; only the addition can overflow
    let offset = i32::from(channel.get()) - 1;
    zone.0.checked_add(offset).map(ZoneId)
}

/// The display name of channel `channel` of a zone named `zone_name`: "`<Zone> n`" (official 0x35
/// "Dorion 1" and, byte-exact in official session 2, "Dorion 2").
pub fn channel_name(zone_name: &str, channel: ChannelNo) -> String {
    format!("{zone_name} {channel}")
}

/// The name a room's server gives itself on the wire: "`<Name>-<zone>`", the zone name in one word (each word
/// begun with a capital, the blanks dropped) and the room's zone number (K409 (11)). Observed: the official 0x35
/// `zone_name` and `SetZoneName` "LandOfDespair-15000" (recording of 2026-12-26) and "SnowWar-18501" (recording of
/// 2026-12-25). Both name parts are also spellings of the client's `EGameLevelNameGroup`; that the official server
/// takes them from there is not known, so the one-word rule is `guessed` (R-PROTO-10) for every other room zone.
pub fn room_name(zone_name: &str, zone: ZoneId) -> String {
    let mut name = String::with_capacity(zone_name.len().saturating_add(12));
    for word in zone_name.split_whitespace() {
        let mut letters = word.chars();
        if let Some(first) = letters.next() {
            name.extend(first.to_uppercase());
            name.push_str(letters.as_str());
        }
    }
    name.push('-');
    name.push_str(&zone.0.to_string());
    name
}

/// The rules of one channel (`content.zone_channel_rule`, `ChannelSpesificRulesData` without its
/// `ChannelId`): the content's row type. A channel without a row has every flag false (as
/// observed on the first channels of the official hunting zones, `zone_channel_rule.md` section 7).
pub type ChannelRules = ro_content::ChannelRule;

/// One row of a zone's channel list (`zoneChannelInfo`): what the client is told of a channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelEntry {
    /// The channel.
    pub key: ChannelKey,
    /// Its wire zone number ([`wire_zone_number`]).
    pub wire_zone: ZoneId,
    /// Its display name ([`channel_name`]).
    pub name: String,
    /// Its rules.
    pub rules: ChannelRules,
}

impl ChannelEntry {
    /// The entry of channel `key` of a zone named `zone_name` with `rules`; `None` when the wire
    /// zone number does not fit.
    pub fn new(key: ChannelKey, zone_name: &str, rules: ChannelRules) -> Option<Self> {
        Some(Self {
            key,
            wire_zone: key.wire_zone_number()?,
            name: channel_name(zone_name, key.channel),
            rules,
        })
    }
}

/// A zone's channel list as World sent it (`InstanceInput::ChannelList`): every change carries a
/// higher generation than the one before, and an instance ignores a list older than the last it
/// applied. World sends each change from its own task, and tasks are not ordered, so two changes in
/// quick succession may arrive in either order (Task 17 review I-1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelListUpdate {
    /// World's change counter: higher is newer.
    pub generation: u64,
    /// The zone's open channels, in channel-number order.
    pub list: Vec<ChannelEntry>,
}

/// A channel the server opens: its instance, endpoint, seats and list entry
/// ([`super::WorldHandle::open_channel`], `WorldRequest::OpenChannel`).
#[derive(Debug)]
pub struct ChannelOpen {
    /// The channel's list entry (its key, wire zone number, name and rules).
    pub entry: ChannelEntry,
    /// The endpoint (ZonePort pair) that serves it.
    pub endpoint: EndpointId,
    /// The endpoint's advertised UDP address (the `ZoneIP`/`ZonePort` the login API hands out):
    /// what a zone transfer into this channel names in `BeaconTeleportUser` (`ZoneAdress`,
    /// `ZonePort`; K116, Phase 2 Task 27). `None`: no transfer can lead here.
    pub address: Option<SocketAddr>,
    /// Its seats; a full channel sends the next player to the next channel (K34). `None`: World's
    /// default, `world.instance_capacity`.
    pub capacity: Option<u32>,
    /// The running instance.
    pub handle: InstanceHandle,
}

impl ChannelOpen {
    /// Channel `key` of a zone named `zone_name`, served by `endpoint` (without an advertised
    /// address), with World's default seats and the rules of a channel without a rule row; `None`
    /// when its wire zone number does not fit.
    pub fn new(
        key: ChannelKey,
        zone_name: &str,
        endpoint: EndpointId,
        handle: InstanceHandle,
    ) -> Option<Self> {
        Some(Self {
            entry: ChannelEntry::new(key, zone_name, ChannelRules::default())?,
            endpoint,
            address: None,
            capacity: None,
            handle,
        })
    }
}

//! The instance registry and the channel choice (spec 8 "Capacity", "Network routing"; K12, K34,
//! K113 Q2/Q3).
//!
//! Each running instance is registered as one channel of its zone ([`ChannelKey`]: the zone's main
//! number and the channel number of its game-server row), with the endpoint (ZonePort pair) that
//! serves it and its seats. A selection takes the channel World prefers when it has a free seat
//! (`placement.rs`), else the first channel, in channel-number order, that has a free seat ("fill
//! first").
//!
//! The rooms of events and dungeons (Phase 7 Task 4a, [`super::room`]) are registered beside the
//! channels: credentials, admissions and messages find them by their instance, while every question about
//! channels (a zone's list, a free channel, whether a zone is served) leaves them out.

use super::WorldError;
use super::channels::{ChannelEntry, ChannelKey, ChannelNo};
use crate::instance::{InstanceHandle, InstanceId};
use ro_util::ZoneId;
use serde::Deserialize;
use std::net::SocketAddr;

/// A zone endpoint: one configured ZonePort pair (UDP port and TCP port), which can serve several
/// instances (K12). The server wiring maps it to the address the login API hands to the client.
/// The endpoint passes its id with every login it resolves, so World admits a login only at the
/// endpoint that serves the bound instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Deserialize)]
#[serde(transparent)]
pub struct EndpointId(pub u32);

/// Where a selected character will enter the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    /// The channel World picked; the zone ticket is bound to it.
    pub instance: InstanceId,
    /// The endpoint the client connects to: the channel's own ZonePort pair.
    pub zone_endpoint: EndpointId,
    /// The zone of the channel (the character's saved zone, its main number).
    pub zone: ZoneId,
    /// The channel's number (its game-server row's, never the registration order): "Dorion 2" for
    /// channel 2. The login API copies it into the zone ticket.
    pub channel: ChannelNo,
}

/// A registered instance: one open channel, or one open room (its entry then names the zone's first
/// channel, whose number it has on the wire).
#[derive(Debug, Clone)]
pub(super) struct Registered {
    /// The channel's list entry (its key, wire zone number, name and rules).
    pub entry: ChannelEntry,
    pub endpoint: EndpointId,
    /// The endpoint's advertised UDP address ([`super::ChannelOpen::address`]).
    pub address: Option<SocketAddr>,
    /// The channel's seats.
    pub capacity: u32,
    pub handle: InstanceHandle,
}

impl Registered {
    pub fn key(&self) -> ChannelKey {
        self.entry.key
    }

    pub fn zone(&self) -> ZoneId {
        self.entry.key.zone
    }
}

/// The open channels, ordered by zone, then channel number, and the open rooms in opening order.
#[derive(Debug, Default)]
pub(super) struct Registry {
    channels: Vec<Registered>,
    rooms: Vec<Registered>,
}

impl Registry {
    /// Adds an open channel; an instance id or a channel that is already registered is refused.
    pub fn register(&mut self, registered: Registered) -> Result<(), WorldError> {
        if self.get(registered.handle.id).is_some() {
            return Err(WorldError::DuplicateInstance(registered.handle.id));
        }
        let key = registered.key();
        if self.by_key(key).is_some() {
            return Err(WorldError::ChannelOpen {
                zone: key.zone,
                channel: key.channel,
            });
        }
        let at = self.channels.partition_point(|r| r.key() < key);
        self.channels.insert(at, registered);
        Ok(())
    }

    /// Adds an open room; an instance id that is already registered is refused.
    pub fn register_room(&mut self, registered: Registered) -> Result<(), WorldError> {
        if self.get(registered.handle.id).is_some() {
            return Err(WorldError::DuplicateInstance(registered.handle.id));
        }
        self.rooms.push(registered);
        Ok(())
    }

    /// Removes an instance (it has ended, or its channel closed).
    pub fn remove(&mut self, id: InstanceId) -> Option<Registered> {
        for list in [&mut self.channels, &mut self.rooms] {
            if let Some(index) = list.iter().position(|r| r.handle.id == id) {
                return Some(list.remove(index));
            }
        }
        None
    }

    /// The channel or room with this instance.
    pub fn get(&self, id: InstanceId) -> Option<&Registered> {
        self.iter().find(|r| r.handle.id == id)
    }

    /// The open channel `key`.
    pub fn by_key(&self, key: ChannelKey) -> Option<&Registered> {
        self.channels.iter().find(|r| r.key() == key)
    }

    /// Whether a login bound to `instance` may be admitted at `endpoint`: the endpoint serves the
    /// instance, or the instance has ended (the admission then fails with `InstanceGone`). A
    /// client never connects to another endpoint than the one its selection named, so a login at
    /// a wrong endpoint is refused (spec 8 "Network routing").
    pub fn admits(&self, instance: InstanceId, endpoint: EndpointId) -> bool {
        self.get(instance).is_none_or(|r| r.endpoint == endpoint)
    }

    /// Every open instance: the channels, ordered by zone, then channel number, then the rooms.
    pub fn iter(&self) -> impl Iterator<Item = &Registered> {
        self.channels.iter().chain(&self.rooms)
    }

    /// The open channels, ordered by zone, then channel number.
    pub fn channels(&self) -> impl Iterator<Item = &Registered> {
        self.channels.iter()
    }

    /// The open rooms, in opening order.
    pub fn rooms(&self) -> impl Iterator<Item = &Registered> {
        self.rooms.iter()
    }

    /// The open channels of `zone`, in channel-number order.
    pub fn of_zone(&self, zone: ZoneId) -> impl Iterator<Item = &Registered> {
        self.channels.iter().filter(move |r| r.zone() == zone)
    }

    /// Whether any channel of the zone is open here.
    pub fn hosts(&self, zone: ZoneId) -> bool {
        self.of_zone(zone).next().is_some()
    }

    /// The first channel of the zone, in channel-number order, whose taken seats are below its
    /// capacity.
    pub fn fill_first(
        &self,
        zone: ZoneId,
        taken: impl Fn(InstanceId) -> u32,
    ) -> Option<&Registered> {
        self.of_zone(zone).find(|r| taken(r.handle.id) < r.capacity)
    }

    /// The channel a player enters: the first of `wanted` that is open in `zone` and has a free seat
    /// (World's order: the asked channel, the companions' channels of K298 (3), the stored channel of
    /// K127), otherwise [`Self::fill_first`].
    pub fn pick(
        &self,
        zone: ZoneId,
        wanted: impl IntoIterator<Item = ChannelNo>,
        taken: impl Fn(InstanceId) -> u32,
    ) -> Option<&Registered> {
        wanted
            .into_iter()
            .filter_map(|channel| self.by_key(ChannelKey::new(zone, channel)))
            .find(|registered| taken(registered.handle.id) < registered.capacity)
            .or_else(|| self.fill_first(zone, &taken))
    }

    /// The zone's channel list (`zoneChannelInfo` rows), in channel-number order.
    pub fn channel_list(&self, zone: ZoneId) -> Vec<ChannelEntry> {
        self.of_zone(zone).map(|r| r.entry.clone()).collect()
    }
}

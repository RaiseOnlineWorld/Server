//! World's presence updates (Phase 2 Task 30): every admission to a channel and every leave, for
//! the side services that follow the players (the chat bindings, `ro-social`, through the server
//! wiring). World sends them on a broadcast channel without waiting; a subscriber that falls behind
//! learns that it lost updates (`RecvError::Lagged`) and checks its state again.

use super::channels::ChannelKey;
use crate::instance::InstanceId;
use ro_util::{CharacterId, ZoneId};
use std::net::IpAddr;

/// A change of where a character plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PresenceUpdate {
    /// The character.
    pub character: CharacterId,
    /// Where it plays now.
    pub presence: Presence,
}

/// Where a character plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    /// Admitted to a channel: a login, a zone change or a channel change (each is a zone TCP
    /// admission to the new channel).
    Online {
        /// The channel (zone and channel number).
        channel: ChannelKey,
        /// The channel's wire zone number (`zone + channel - 1`, K113 Q2).
        zone_number: ZoneId,
        /// The channel's instance.
        instance: InstanceId,
        /// The address the zone TCP login came from, when the endpoint gave it: the chat sockets
        /// of that address are the ones the admission can bind (K128).
        peer: Option<IpAddr>,
    },
    /// Its admission left the game: a logout, a kick or ban, a lost connection, a replaced login,
    /// or the leave of a zone or channel change before the next admission.
    Offline,
}

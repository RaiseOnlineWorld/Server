//! Dungeons (Phase 7 Tasks 10 and 11a). The rules are pure: who may enter ([`entry`]), the pool that makes
//! groups of players without one ([`pool`]), who stops being one of the group ([`group`]), the run inside
//! ([`run`]), its waves ([`waves`]), its objects ([`objects`]) and the key gates of Dragon's Lair ([`lair`]).
//!
//! **The way in.** The player asks its instance ([`wire`]), the instance asks the desk ([`port`],
//! [`desk`]). The desk asks the instances of everybody concerned, checks, opens the room, and lets the
//! room's keeper write entry and charge in one transaction before anybody moves
//! ([`crate::world::event::RoomKeeper`]). The checks answer the player; the transaction is the guard.
//!
//! **The way out.** The room's instance reports the death of the final boss. The desk has the keeper settle,
//! pay and, a minute later, close the room ([`crate::world::event::finish`]).

pub mod desk;
pub mod entry;
pub mod group;
pub mod lair;
pub mod objects;
pub mod parties;
pub mod pool;
pub mod port;
pub mod run;
pub mod waves;
pub mod wire;

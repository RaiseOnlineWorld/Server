//! Parties without a client (plan Phase 5 Task 7a): the rules of [`PartyBook`] (`party/book.rs`) and
//! World's side, its delivery to the instances included (`party/world.rs`). What an instance and its
//! clients make of it is in `party_wire.rs`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

#[path = "party/book.rs"]
mod book;
#[path = "party/world.rs"]
mod world;

use ro_game::party::{PartyMember, PartyVitals};
use ro_game::world::{ChannelKey, ChannelNo};
use ro_util::{CharacterId, ZoneId};

const DORION: ZoneId = ZoneId(7000);
const LUNASKAR: ZoneId = ZoneId(2000);

fn channel_of(zone: ZoneId) -> ChannelKey {
    ChannelKey::new(zone, ChannelNo::FIRST)
}

/// The character `n` of a test, in Dorion.
fn member(n: i32) -> PartyMember {
    PartyMember {
        character: CharacterId(i64::from(n)),
        player_id: n,
        name: format!("Hero{n}"),
        class: 101,
        level: 60,
        awake_level: 0,
        channel: Some(channel_of(DORION)),
        vitals: PartyVitals {
            max_hp: 1000,
            hp: 900,
            max_mp: 500,
            mp: 400,
            needs_equipment_repair: false,
            needs_weapon_repair: false,
        },
    }
}

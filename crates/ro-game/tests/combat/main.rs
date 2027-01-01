//! The combat core (plan Phase 3 Task 24; K141): the ports of the client's damage bodies against the
//! specifications' worked examples and the captured anchors (`docs/phase-3/formulas-attack-defence.md`
//! = `fad`, `formulas-skill-damage.md` = `fsd`, `formulas-progression-loot.md` = `fpl`), the gates of
//! a basic attack, the HP change, and the request flow through a hand-ticked instance at 20 Hz with an
//! injected clock and a seeded RNG (R-ARCH-8); the wire records through the simulated engine client
//! (`common/remote.rs`). No database, no fixture.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

#[path = "../common/mod.rs"]
mod common;
#[path = "../common/item_rows.rs"]
mod item_rows;
#[path = "../common/log_lines.rs"]
mod log_lines;
#[path = "../common/remote.rs"]
mod remote;
#[path = "../common/ue_client.rs"]
mod ue_client;
#[path = "../common/zone_join.rs"]
mod zone_join;

mod branches;
mod content_change;
mod drains;
mod flow;
mod gates;
mod hit_log;
mod hp;
mod load;
mod ports;
mod races;
mod seam;
mod wire;
mod world;

use ro_game::combat::CombatSettings;
use ro_game::combat::stats::{CombatFields, WornItem, WornRow};
use ro_protocol::enums::UnitType;

/// The settings of the seeded mechanic rows (content `0029`: the compiled values, K151).
pub fn settings() -> CombatSettings {
    CombatSettings::from_mechanics(&common::content().mechanics)
}

/// `0x42513333` = 52.3: P57's hit rate and evasion (`fad` §1.9).
pub const P57_RATE: f32 = 52.3;

/// A class-112 player (priest line) of `level` with `total_hit` and `total_ac`, rates 52.3.
pub fn player(level: u8, total_hit: i32, total_ac: i32) -> CombatFields {
    CombatFields {
        unit_type: UnitType::UnitPlayer,
        class_id: 112,
        level,
        hp: 766,
        max_hp: 766,
        mana: 1914,
        max_mana: 1914,
        total_hit,
        total_ac,
        hit_rate: P57_RATE,
        evasion_rate: P57_RATE,
        ..CombatFields::default()
    }
}

/// A monster with `total_ac`, `m_sACPercent` 100, rates 52.3.
pub fn monster(total_ac: i32) -> CombatFields {
    CombatFields {
        unit_type: UnitType::UnitMonster,
        level: 10,
        hp: 5000,
        max_hp: 5000,
        total_ac,
        hit_rate: P57_RATE,
        evasion_rate: P57_RATE,
        ..CombatFields::default()
    }
}

/// A worn item of `kind` with `durability` left; `bonus` the nine bonus amounts (index 1 fire … 8
/// mirror).
pub fn worn(num: i32, kind: u8, delay: i32, range: i32, bonus: [i16; 9]) -> WornItem {
    WornItem {
        item_num: num,
        duration: 1000,
        row: WornRow {
            num,
            kind,
            damage: 88,
            delay,
            range,
            duration: 12_000,
            bonus,
        },
        drains: Default::default(),
    }
}

/// `Paladin Club` (`observation-offline.md` §1.1): kind 42 (a mace), `Delay` 149, `PoisonDamage` 42.
pub fn paladin_club() -> WornItem {
    worn(974_190_236, 42, 149, 0, [0, 0, 0, 0, 42, 0, 0, 0, 0])
}

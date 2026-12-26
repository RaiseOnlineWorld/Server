//! Runes, sets, titles and the gear score in the stat recalc (plan Phase 4 Task 12; G-P3-65,
//! G-P3-130): the ports of the client's appliers against their bodies (`docs/phase-4/re-sets-runes.md`),
//! the captured values of the official Priest, and the recalc's triggers through a hand-ticked instance.
//! No database, no fixture.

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
#[path = "../common/remote.rs"]
mod remote;
#[path = "../common/ue_client.rs"]
mod ue_client;
#[path = "../combat/world.rs"]
#[allow(dead_code)]
mod world;
#[path = "../common/zone_join.rs"]
mod zone_join;

mod awake;
mod entry;
mod flow;
mod held_titles;
mod low_hp;
mod official;
mod runes;
mod sets;
mod titles;

use ro_content::{
    BonusLimitTable, ClassCoefficient, ItemDef, PlayerClass, Race, RuneScoreTable, SetBonusTable,
};
use ro_game::combat::stats::ExternalBonuses;
use ro_game::item::ItemInstance;
use ro_game::player::stats::{DerivedStats, RecalcInput, RecalcTerms, WornItem, recalc};
use ro_game::player::{RuneSlot, Stats};
use ro_protocol::enums::{ERuinLimitedSlotType, ERuinType, PlayerResHpType};

/// The server's time in the recalc tests.
const NOW: i64 = 1_765_000_000;

/// What the recalc reads of the character and the content besides the worn items.
struct Setup {
    class: PlayerClass,
    coefficient: ClassCoefficient,
    level: i32,
    stats: Stats,
    limits: BonusLimitTable,
    sets: SetBonusTable,
    scores: RuneScoreTable,
    external: ExternalBonuses,
    terms: RecalcTerms,
    now: i64,
    /// The awake row whose bonuses the character gets (Phase 4 Task 27).
    awake: Option<ro_content::AwakeRow>,
}

impl Setup {
    /// A level-82 Paladin with the base stats of the official Priest and limits nothing reaches.
    fn new() -> Self {
        Self {
            class: PlayerClass::Paladin,
            // The client's `COEFFICIENT` row of class 112 (P4-C39): the weapon factors as the table holds them.
            coefficient: ClassCoefficient {
                sword: 0.000_25,
                club: 0.000_25,
                pole: 0.000_1,
                staff: 0.000_15,
                defense_factor: 1.0,
                hit_rate: 0.015,
                evasion_rate: 0.015,
                ..common::coefficient(PlayerClass::Paladin, 0.0015, 0.0015, 0.0)
            },
            level: 82,
            stats: Stats {
                strength: 255,
                stamina: 152,
                dexterity: 55,
                intelligence: 75,
                charisma: 50,
            },
            limits: unlimited(),
            sets: SetBonusTable::default(),
            scores: RuneScoreTable::default(),
            external: ExternalBonuses::default(),
            terms: RecalcTerms::neutral(true, 85),
            now: NOW,
            awake: None,
        }
    }

    /// The recalc wearing `worn` = (equipment slot, item, instance).
    fn derive(&self, worn: &[(u16, &ItemDef, ItemInstance)]) -> DerivedStats {
        let worn: Vec<WornItem<'_>> = worn
            .iter()
            .map(|(slot, def, instance)| WornItem {
                slot: *slot,
                instance,
                def,
            })
            .collect();
        recalc(&RecalcInput {
            class: self.class,
            coefficient: &self.coefficient,
            shield_defense_rate: 100,
            bonus_limits: &self.limits,
            set_bonuses: &self.sets,
            rune_scores: &self.scores,
            external: &self.external,
            now_unix_s: self.now,
            level: self.level,
            race: Race::OrcPriestMale,
            stats: self.stats,
            posture: PlayerResHpType::PlayerUserStanding,
            worn: &worn,
            terms: &self.terms,
            awake: self.awake.as_ref(),
        })
        .unwrap()
    }
}

/// The limit rows the recalc reads, each at the highest value.
fn unlimited() -> BonusLimitTable {
    BonusLimitTable::new((38..=56).map(|id| (id, i32::MAX)))
}

/// An open socket with a rune of `kind` and `value` for any slot that never expires.
fn rune(kind: ERuinType, value: i32) -> RuneSlot {
    RuneSlot {
        is_open: true,
        kind,
        value,
        limited: ERuinLimitedSlotType::None,
        ..RuneSlot::default()
    }
}

/// A worn instance of `def` with `runes` in its first sockets.
fn socketed(def: &ItemDef, runes: &[RuneSlot]) -> ItemInstance {
    let mut instance = item_rows::instance(1, def, 100);
    for (socket, rune) in instance.runes.iter_mut().zip(runes) {
        *socket = *rune;
    }
    instance
}

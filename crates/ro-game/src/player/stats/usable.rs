//! The usable test `usable(self, row)` (`0x14579EDD0`, `fad` §1.2 condition 3): the item sums
//! count only what the character may use, and the equip rules refuse in the same order
//! ([`crate::equipment::rules`]).

use ro_content::{ItemDef, PlayerClass, Race};
use ro_protocol::enums::PlayerResHpType;

use super::arith::low_u8;
use super::class_category;
use super::terms::RecalcInput;
use crate::player::Stats;

/// `Kind / 10` of a shield (`fad` §1.2).
pub const SHIELD_KIND: i32 = 6;
/// `m_bResHpType` values of a gathering character, which cannot use a shield (`fad` §1.2).
const GATHERING: std::ops::RangeInclusive<u8> = 3..=10;
/// `race` codes that name a race: `ClassRace` + 10 (`fad` §1.2, item.md).
const RACE_CODES: std::ops::RangeInclusive<i32> = 10..=26;
/// The offset of a race code over its `ClassRace` value.
const RACE_CODE_OFFSET: i32 = 10;

/// `usable(self, row)` (`0x14579EDD0`, `fad` §1.2 condition 3): the level range, rank, title, class
/// category, the five base-stat requirements, race, and no shield while gathering, in this order.
pub fn usable(input: &RecalcInput<'_>, def: &ItemDef) -> bool {
    usable_refusal(&input.wearer(), def).is_none()
}

/// Which requirement of the usable test fails first (the order of `0x14579EDD0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Requirement {
    /// `ReqLevel ≤ m_bLevel ≤ ReqLevelMax`.
    Level,
    /// `ReqRank ≤ rank`.
    Rank,
    /// `ReqTitle ≤ Title`.
    Title,
    /// `Class == 0` or its category equals the own category.
    Class,
    /// Base STR ≥ `ReqStr`.
    Strength,
    /// Base STA ≥ `ReqSta`.
    Stamina,
    /// Base DEX ≥ `ReqDex`.
    Dexterity,
    /// Base INT ≥ `ReqIntel`.
    Intelligence,
    /// Base CHA ≥ `ReqCha`.
    Charisma,
    /// `Race` outside 10..=26, or `Race − 10` equals the own race.
    Race,
    /// A shield while gathering (`m_bResHpType` 3..=10).
    ShieldWhileGathering,
}

/// What the usable test reads of a character (`0x14579EDD0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wearer {
    /// `PlayerClass`.
    pub class: PlayerClass,
    /// `m_bRace`.
    pub race: Race,
    /// `m_bLevel`.
    pub level: i32,
    /// The five base stats.
    pub stats: Stats,
    /// `m_bResHpType`.
    pub posture: PlayerResHpType,
    /// The rank (`ReqRank ≤ rank`).
    pub rank: i32,
    /// The title (`ReqTitle ≤ Title`).
    pub title: i32,
}

impl RecalcInput<'_> {
    /// The character the usable test reads.
    pub fn wearer(&self) -> Wearer {
        Wearer {
            class: self.class,
            race: self.race,
            level: self.level,
            stats: self.stats,
            posture: self.posture,
            rank: self.terms.rank,
            title: self.terms.title,
        }
    }
}

/// The first requirement of the usable test `def` fails for `wearer`, in the order of the body.
pub fn usable_refusal(wearer: &Wearer, def: &ItemDef) -> Option<Requirement> {
    let item = &def.item;
    let level = wearer.level;
    if !(item.required_level..=def.required_maximum_level).contains(&level) {
        return Some(Requirement::Level);
    }
    if def.required_rank > wearer.rank {
        return Some(Requirement::Rank);
    }
    if def.required_title > wearer.title {
        return Some(Requirement::Title);
    }
    let own = class_category(u8::from(wearer.class));
    if item.class_code != 0 && class_category(low_u8(item.class_code)) != own {
        return Some(Requirement::Class);
    }
    let s = &wearer.stats;
    for (base, required, requirement) in [
        (s.strength, def.required_strength, Requirement::Strength),
        (s.stamina, def.required_stamina, Requirement::Stamina),
        (s.dexterity, def.required_dexterity, Requirement::Dexterity),
        (
            s.intelligence,
            def.required_intelligence,
            Requirement::Intelligence,
        ),
        (s.charisma, def.required_charisma, Requirement::Charisma),
    ] {
        if base < required {
            return Some(requirement);
        }
    }
    if !race_fits(wearer.race, def) {
        return Some(Requirement::Race);
    }
    if is_shield(def) && GATHERING.contains(&u8::from(wearer.posture)) {
        return Some(Requirement::ShieldWhileGathering);
    }
    None
}

/// Whether the item is for a character of `race`: `Race` outside 10..=26, or `Race − 10` is the race.
pub fn race_fits(race: Race, def: &ItemDef) -> bool {
    let code = def.item.race_code;
    !RACE_CODES.contains(&code) || code - RACE_CODE_OFFSET == i32::from(u8::from(race))
}

/// `Kind / 10 == 6`.
pub fn is_shield(def: &ItemDef) -> bool {
    def.item.kind / 10 == SHIELD_KIND
}

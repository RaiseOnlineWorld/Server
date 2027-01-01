//! The foods and scrolls of the professions (Phase 5, after Task 15b): the 48 type-4 rows of the kinds 182
//! to 206, 209 and 225 of build 2026-12-04 (`docs/data/tables/magic_type_4.md` 4.2). 35 raise a gathering
//! profession, 8 fishing, 5 crafting. Each kind adds one percent ([`super::AppliedAmounts::profession_percent`],
//! its column less the neutral 100; the three `Gathering Speed Scroll`s the percent of their texts, K269 (1)),
//! and its kind says to which profession and to what.
//!
//! **How a percent adds up** is the rule of Phase 4's boosts (K222, [`super::gains`]): the percent joins the
//! other percents of the same sum, beside the premium's, the worn gear's and the title's, never a percent of
//! the raised amount; a percent of an experience is truncated by itself. A food whose item's levels the
//! player has left adds nothing. Where a turn, a catch or a craft adds them: `gathering::rules::turn_s` and
//! `turn_experience`, `craft::fishing::next_wait_s`, `is_caught` and `catch_experience`,
//! `Player::craft_seconds` and `craft_experience`.
//!
//! `guessed`: the bodies of a turn and of a catch read no buff in the client (`docs/phase-5/re-gathering.md`,
//! `docs/phase-4/re-professions-server.md`); the craft body has a speed byte (`+0xACA`, 100 to 150) and an
//! experience percent (`+0x12AA`, above 100) whose writers are not in the client (G-P4-111): the two crafting
//! kinds are taken as their writers. The byte is `m_CraftingProcessSpeedBonus`, which
//! `Client_CraftingProcessSpeedChange` sets on the client (RE, K269): the server sends it at a potion's start
//! and end (`Instance::tell_process_speed`). That the speed of every gathering profession (206) leaves fishing alone
//! and that the crafting kinds raise every crafting profession is read from the texts ("gathering speed",
//! "Crafting XP").

use ro_content::{Content, MagicId, MagicType4};
use ro_protocol::enums::CraftSytemType;

use super::{BuffType, Unbuffed, amounts, columns};
use crate::player::Player;

/// What a profession's food or scroll raises.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Raised {
    /// The speed of a turn, of a bite or of a craft.
    Speed,
    /// The experience of a turn, a catch or a craft.
    Experience,
    /// The chance of a catch (fishing only).
    Success,
}

/// The gathering professions with their experience and speed kinds.
const GATHERING: [(CraftSytemType, BuffType, BuffType); 7] = [
    (
        CraftSytemType::WoodCutter,
        BuffType::WOODCUTTING_EXPERIENCE,
        BuffType::WOODCUTTING_SPEED,
    ),
    // The profession of the hammers (kind 152): quarrying.
    (
        CraftSytemType::FarmCraft,
        BuffType::QUARRYING_EXPERIENCE,
        BuffType::QUARRYING_SPEED,
    ),
    (
        CraftSytemType::MineCraft,
        BuffType::MINING_EXPERIENCE,
        BuffType::MINING_SPEED,
    ),
    (
        CraftSytemType::Archaeology,
        BuffType::ARCHAEOLOGY_EXPERIENCE,
        BuffType::ARCHAEOLOGY_SPEED,
    ),
    (
        CraftSytemType::Harvesting,
        BuffType::HARVESTING_EXPERIENCE,
        BuffType::HARVESTING_SPEED,
    ),
    (
        CraftSytemType::Skinning,
        BuffType::SKINNING_EXPERIENCE,
        BuffType::SKINNING_SPEED,
    ),
    (
        CraftSytemType::Herbalism,
        BuffType::HERBALISM_EXPERIENCE,
        BuffType::HERBALISM_SPEED,
    ),
];

/// The crafting professions (also the ten of the grand master level, [`crate::craft::grandmaster`]).
pub(crate) const CRAFTING: [CraftSytemType; 10] = [
    CraftSytemType::Stonemasonry,
    CraftSytemType::Alchemy,
    CraftSytemType::ArmorSmithing,
    CraftSytemType::Blacksmithing,
    CraftSytemType::Carpentry,
    CraftSytemType::Cooking,
    CraftSytemType::JewelCrafting,
    CraftSytemType::Tailoring,
    CraftSytemType::WeaponCrafting,
    CraftSytemType::Leatherworking,
];

/// The kinds that raise `raised` of `profession`, at most two; none for a profession or a gain no food
/// names.
pub fn kinds(profession: CraftSytemType, raised: Raised) -> [Option<BuffType>; 2] {
    if profession == CraftSytemType::FishCraft {
        let kind = match raised {
            Raised::Speed => BuffType::FISHING_SPEED,
            Raised::Experience => BuffType::FISHING_EXPERIENCE,
            Raised::Success => BuffType::FISHING_SUCCESS,
        };
        return [Some(kind), None];
    }
    if let Some((_, experience, speed)) = GATHERING.iter().find(|(kind, ..)| *kind == profession) {
        return match raised {
            Raised::Speed => [Some(*speed), Some(BuffType::GATHERING_SPEED)],
            Raised::Experience => [Some(*experience), None],
            Raised::Success => [None, None],
        };
    }
    if CRAFTING.contains(&profession) {
        return match raised {
            Raised::Speed => [Some(BuffType::CRAFTING_SPEED), None],
            Raised::Experience => [Some(BuffType::CRAFTING_EXPERIENCE), None],
            Raised::Success => [None, None],
        };
    }
    [None, None]
}

/// The rows whose text wins over their column (K269 (1)): the three `Gathering Speed Scroll`s. Their
/// `AttackSpeed` 100, 200 and 400 name the bonus itself where every other speed row of the professions holds
/// 100 + its bonus (23 of 23, `Delicious Sauteed mussels` 200 for "by 100%" among them), so the one column
/// cannot be read both ways: these three rows take the percent of their texts, marked here and in the
/// register. Magic, the percent of its text.
const TEXT_WINS: [(MagicId, i32); 3] = [
    (MagicId(30_029_206), 100),
    (MagicId(30_029_207), 200),
    (MagicId(30_029_208), 400),
];

/// The percent of the text of `magic` where it wins over the row's column ([`TEXT_WINS`]).
pub fn text_percent(magic: MagicId) -> Option<i32> {
    TEXT_WINS
        .iter()
        .find(|(row, _)| *row == magic)
        .map(|(_, percent)| *percent)
}

/// The neutral value of the client's process speed byte (`Client_CraftingProcessSpeedChange.speedValue`,
/// `+0xACA`: 100 is normal).
pub const PROCESS_SPEED_NEUTRAL: u8 = 100;

/// The most a crafting speed potion adds to that byte: its writer clamps it to 100 ..= 150 (`0x14577E470`,
/// `0x1457825C0`).
pub const PROCESS_SPEED_MOST: i32 = 50;

/// Whether `kind` is one of the professions' kinds.
pub fn is_profession_kind(kind: BuffType) -> bool {
    GATHERING
        .iter()
        .any(|(_, experience, speed)| kind == *experience || kind == *speed)
        || [
            BuffType::FISHING_SPEED,
            BuffType::FISHING_EXPERIENCE,
            BuffType::FISHING_SUCCESS,
            BuffType::GATHERING_SPEED,
            BuffType::CRAFTING_SPEED,
            BuffType::CRAFTING_EXPERIENCE,
        ]
        .contains(&kind)
}

/// Whether `row` is of a profession's kind and adds nothing (its column neutral, no text winning over it). Its
/// item is refused and not used up, as one whose kind changes nothing (K222). No row of the build does since
/// the scrolls follow their texts (K269 (1)); the guard stays for a later build.
pub fn adds_nothing(row: &MagicType4) -> bool {
    let kind = BuffType(row.buff_type);
    is_profession_kind(kind)
        && columns(kind).is_some_and(|set| {
            let unbuffed = Unbuffed { max_health: 0 };
            amounts(set, row, unbuffed).profession_percent == 0
        })
}

impl Player {
    /// The percent the running crafting speed potion adds to a craft, at most [`PROCESS_SPEED_MOST`].
    pub fn crafting_speed_buff_percent(&self, content: &Content) -> i32 {
        self.gain_buff(BuffType::CRAFTING_SPEED, content)
            .map_or(0, |buff| buff.applied.profession_percent)
            .clamp(0, PROCESS_SPEED_MOST)
    }

    /// The client's process speed byte for the running crafting speed potion: 100 + its percent, 100 without
    /// one (K269 RE: `Client_CraftingProcessSpeedChange` sets `m_CraftingProcessSpeedBonus` at `+0xACA`).
    pub fn crafting_process_speed(&self, content: &Content) -> u8 {
        let added = u8::try_from(self.crafting_speed_buff_percent(content)).unwrap_or(0);
        PROCESS_SPEED_NEUTRAL.saturating_add(added)
    }

    /// The percent the running foods and scrolls add to `raised` of `profession`: the percent of each kind
    /// that names it, added up (a gathering profession's own speed food beside a gathering speed scroll); a
    /// negative one counts as 0.
    pub fn profession_buff_percent(
        &self,
        profession: CraftSytemType,
        raised: Raised,
        content: &Content,
    ) -> i32 {
        kinds(profession, raised)
            .into_iter()
            .flatten()
            .filter_map(|kind| self.gain_buff(kind, content))
            .fold(0, |sum, buff| {
                sum.saturating_add(buff.applied.profession_percent.max(0))
            })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    /// The 20 kinds are each reached by some profession's gain, and only they count as profession kinds.
    #[test]
    fn every_profession_kind_is_reached_and_no_other() {
        let mut reached = BTreeSet::new();
        for value in 0..=u8::MAX {
            let Ok(profession) = CraftSytemType::try_from(value) else {
                continue;
            };
            for raised in [Raised::Speed, Raised::Experience, Raised::Success] {
                reached.extend(kinds(profession, raised).into_iter().flatten());
            }
        }
        assert_eq!(reached.len(), 20);
        for kind in 1..=253 {
            let kind = BuffType(kind);
            assert_eq!(
                is_profession_kind(kind),
                reached.contains(&kind),
                "{kind:?}"
            );
        }
    }
}

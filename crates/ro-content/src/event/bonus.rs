//! The settings of a bonus event (module `bonus`, Phase 7 Task 24): what is raised and by how much, for
//! as long as the event runs. The five kinds are the client's (`GMBonusEventTypes`) and the official
//! ones (PN 8.0.0); no kind raises the chance of a drop.
//!
//! The rate is a percentage on top of the normal amount: 100 = double (guessed: the client shows the
//! number as it is and computes nothing, RE 7-19).

use std::num::NonZeroU16;

use ro_protocol::enums::GmBonusEventTypes;
use serde::Deserialize;

use super::EventProblem;

/// The highest rate, percent (guessed, our bound against a typing error).
pub const BONUS_PERCENT_MAXIMUM: u16 = 1000;

/// What a bonus event raises.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum BonusKind {
    /// The experience of monsters.
    Experience,
    /// The gold of loot boxes.
    Gold,
    /// The battle points of a kill.
    BattlePoints,
    /// The experience of gathering professions.
    GatheringExperience,
    /// The experience of crafting professions.
    CraftingExperience,
}

impl BonusKind {
    /// Every kind.
    pub const ALL: [Self; 5] = [
        Self::Experience,
        Self::Gold,
        Self::BattlePoints,
        Self::GatheringExperience,
        Self::CraftingExperience,
    ];

    /// The kind of a value of the client; `None` for "none".
    pub const fn from_client(value: GmBonusEventTypes) -> Option<Self> {
        match value {
            GmBonusEventTypes::GmbonuseventNone => None,
            GmBonusEventTypes::GmbonuseventExperience => Some(Self::Experience),
            GmBonusEventTypes::GmbonuseventCoin => Some(Self::Gold),
            GmBonusEventTypes::GmbonuseventBattlepoint => Some(Self::BattlePoints),
            GmBonusEventTypes::GmbonuseventGatheringxp => Some(Self::GatheringExperience),
            GmBonusEventTypes::GmbonuseventCraftingxp => Some(Self::CraftingExperience),
        }
    }

    /// `event_definition.code` of the event a game master starts for this kind (migration content/0360).
    pub const fn event_code(self) -> &'static str {
        match self {
            Self::Experience => "bonus_experience",
            Self::Gold => "bonus_gold",
            Self::BattlePoints => "bonus_battle_points",
            Self::GatheringExperience => "bonus_gathering_experience",
            Self::CraftingExperience => "bonus_crafting_experience",
        }
    }
}

/// The settings as written.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct StoredBonus {
    /// `GMBonusEventTypes`, 1 to 5.
    bonus_type: u8,
    /// Percent on top.
    bonus_rate: NonZeroU16,
}

/// `bonus`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BonusConfig {
    /// What is raised.
    pub kind: BonusKind,
    /// By how much, percent, 1 to [`BONUS_PERCENT_MAXIMUM`]. A game master's start brings its own.
    pub percent: u16,
}

impl BonusConfig {
    pub(super) fn checked(stored: StoredBonus) -> Result<Self, EventProblem> {
        let kind = GmBonusEventTypes::try_from(stored.bonus_type)
            .ok()
            .and_then(BonusKind::from_client)
            .ok_or_else(|| {
                EventProblem::Configuration(format!(
                    "bonus_type: {} is no bonus",
                    stored.bonus_type
                ))
            })?;
        let percent = stored.bonus_rate.get();
        if percent > BONUS_PERCENT_MAXIMUM {
            return Err(EventProblem::Configuration(format!(
                "bonus_rate: {percent} is above {BONUS_PERCENT_MAXIMUM}"
            )));
        }
        Ok(Self { kind, percent })
    }
}

//! The skill quests (`content.skill_quest`, `content.skill_quest_cost_item`): a skill that a player
//! opens once, by paying items and gold. They have no task and no NPC and share nothing with the
//! quests but the client's folder.

use ro_util::{Gold, ItemId};

use crate::magic::MagicId;
use crate::{Nation, PlayerClass};

/// One of the two ways to pay (`item_group` 1 `RewardItem`, 2 `SecondaryRewardItem`; the client names
/// it in `NativeServerPlayerSkillQuest`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillQuestCost {
    /// The gold taken.
    pub gold: Gold,
    /// The items taken with their amounts, in `item_number` order.
    pub items: Vec<(ItemId, u32)>,
}

/// A skill quest (`skill_quest.md`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillQuest {
    /// `magic_id`: the skill it opens.
    pub magic: MagicId,
    /// `asset_path`: the object the client sends.
    pub asset_path: String,
    /// `quest_nation`.
    pub nation: Nation,
    /// `quest_class_player`: exactly this class.
    pub class: PlayerClass,
    /// `quest_player_level`: the lowest level.
    pub minimum_level: i32,
    /// Item group 1 with `gold_cost`.
    pub primary: SkillQuestCost,
    /// Item group 2 with `secondary_gold_cost`.
    pub secondary: SkillQuestCost,
}

impl SkillQuest {
    /// The asset's own name, the part after the last dot.
    fn asset_name(&self) -> &str {
        self.asset_path.rsplit('.').next().unwrap_or_default()
    }

    /// Whether `other` opens the same skill for the other nation. The data names no pair, but each nation
    /// has 70 skill quests, and they pair off one to one by asset name, class and level; the skills' names,
    /// point categories, needed points and prices agree in all 70 pairs of build 2026-12-04. The client's own table
    /// (`GetOppositeQuestedSkillBySkillNum`, [`super::opposite_quested_skill`]) wins over this rule; it is kept only
    /// for a skill the table does not name.
    pub(super) fn is_counterpart_of(&self, other: &Self) -> bool {
        self.nation != other.nation
            && counterpart_class(self.class) == Some(other.class)
            && self.minimum_level == other.minimum_level
            && self.asset_name().eq_ignore_ascii_case(other.asset_name())
    }
}

/// The class of the other nation with the same job: 101 to 112 are of the one nation, 201 to 212 of the
/// other (`EPlayerClass`).
fn counterpart_class(class: PlayerClass) -> Option<PlayerClass> {
    const NATION_STEP: u8 = 100;
    let number = u8::from(class);
    let other = match number / NATION_STEP {
        1 => number.checked_add(NATION_STEP)?,
        2 => number.checked_sub(NATION_STEP)?,
        _ => return None,
    };
    PlayerClass::try_from(other).ok()
}

//! What a finished quest gives (`content.quest_reward_item` and the reward columns of
//! `content.quest`).

use ro_protocol::enums::ItemFlag;
use ro_util::{Exp, Gold, ItemId};

use crate::drop::Expiration;
use crate::{CharacterClass, PlayerClass};

/// Who gets a reward item (`player_class_type`; client code 0x1455CDA00).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RewardClass {
    /// 0: every class.
    All,
    /// 1 to 4: warrior, rogue, mage or priest, in every stage of the class.
    Family(CharacterClass),
    /// Above 100: exactly this class. No row of build 2026-12-04 has one.
    Exact(PlayerClass),
}

impl RewardClass {
    /// Reads the stored number; `None` for one that is no class.
    pub fn from_stored(value: i32) -> Option<Self> {
        Some(match value {
            0 => Self::All,
            1 => Self::Family(CharacterClass::Warrior),
            2 => Self::Family(CharacterClass::Rogue),
            3 => Self::Family(CharacterClass::Mage),
            4 => Self::Family(CharacterClass::Priest),
            exact => {
                let class = PlayerClass::try_from(u8::try_from(exact).ok()?).ok()?;
                if class == PlayerClass::PlayerClassMax {
                    return None;
                }
                Self::Exact(class)
            }
        })
    }

    /// Whether a player of `class`, whose class family is `family`, gets the item.
    pub fn includes(self, class: PlayerClass, family: CharacterClass) -> bool {
        match self {
            Self::All => true,
            Self::Family(wanted) => wanted == family,
            Self::Exact(wanted) => wanted == class,
        }
    }
}

/// One reward item. Its place in [`QuestRewards::items`] is the `RewardIndex` the client names when
/// the player chooses. `give_hours` is not loaded: 0 in every row, and the turn-in never reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RewardItem {
    /// `item_id`: the full item number.
    pub item: ItemId,
    /// `amount`.
    pub amount: u32,
    /// `duration`: the durability or uses of the new item; `None` (stored 0) = the item's own value.
    pub duration: Option<u32>,
    /// `player_class_type`.
    pub class: RewardClass,
    /// `give_flag`: the flag of the new item (10 no trade, 21 no trade and no bank).
    pub flag: ItemFlag,
    /// `expiration_time`: the life of the new item (`re-quests.md` R11).
    pub expiration: Expiration,
}

/// Everything a finished quest gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestRewards {
    /// `experience`: without a premium.
    pub experience: Exp,
    /// `experience_with_premium`; `None` (stored 0) = the same as without one.
    pub premium_experience: Option<Exp>,
    /// `gold`.
    pub gold: Gold,
    /// `battle_point` (Rise `RP`, the loyalty of `N-16`).
    pub battle_points: i64,
    /// `is_all_item_give`: `true` gives every item of the player's class, `false` the one the player
    /// chose.
    pub gives_all_items: bool,
    /// The items, in `reward_number` order from 0.
    pub items: Vec<RewardItem>,
}

impl QuestRewards {
    /// The experience of a player with or without a premium (0x1455E7060).
    pub fn experience_for(&self, has_premium: bool) -> Exp {
        self.premium_experience
            .filter(|_| has_premium)
            .unwrap_or(self.experience)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_class_column_is_a_family_or_an_exact_class() {
        for (stored, class) in [
            (0, RewardClass::All),
            (1, RewardClass::Family(CharacterClass::Warrior)),
            (2, RewardClass::Family(CharacterClass::Rogue)),
            (3, RewardClass::Family(CharacterClass::Mage)),
            (4, RewardClass::Family(CharacterClass::Priest)),
            (106, RewardClass::Exact(PlayerClass::Warlord)),
        ] {
            assert_eq!(RewardClass::from_stored(stored), Some(class), "{stored}");
        }
        for bad in [-1, 5, 99, 255, 256, 362] {
            assert_eq!(RewardClass::from_stored(bad), None, "{bad}");
        }
        let warlord = (PlayerClass::Warlord, CharacterClass::Warrior);
        assert!(RewardClass::All.includes(warlord.0, warlord.1));
        assert!(RewardClass::Family(CharacterClass::Warrior).includes(warlord.0, warlord.1));
        assert!(!RewardClass::Family(CharacterClass::Mage).includes(warlord.0, warlord.1));
        assert!(RewardClass::Exact(PlayerClass::Warlord).includes(warlord.0, warlord.1));
        assert!(!RewardClass::Exact(PlayerClass::Warrior).includes(warlord.0, warlord.1));
    }

    #[test]
    fn a_missing_premium_experience_is_the_plain_one() {
        let mut rewards = QuestRewards {
            experience: Exp(100),
            premium_experience: Some(Exp(150)),
            gold: Gold(0),
            battle_points: 0,
            gives_all_items: true,
            items: Vec::new(),
        };
        assert_eq!(rewards.experience_for(false), Exp(100));
        assert_eq!(rewards.experience_for(true), Exp(150));
        rewards.premium_experience = None;
        assert_eq!(rewards.experience_for(true), Exp(100));
    }
}

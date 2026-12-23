//! The professions (group 14i, Phase 4 Task 32): their levels, the crafting recipes and the dismantle
//! rules, as the server bodies read them (`docs/phase-4/re-professions-server.md`):
//! `content.profession`, `profession_level`, `crafting_recipe` with its inputs, required experience and
//! rewards, `dismantle_rule` with its rewards, and `gathering_class_bonus`.
//!
//! Assets are keyed by their object path in lower case: the engine's names ignore case.

use std::collections::{BTreeMap, BTreeSet};

use ro_protocol::enums::{
    CraftSytemType, ERuinFlagType, ERuinLimitedSlotType, ERuinType, ItemFlag,
};
use ro_protocol::structs::Itemtable;
use ro_util::{Gold, ItemId};

use crate::ItemDef;

/// The highest profession level the craft body yields (`min(level, 50)`).
pub const MAXIMUM_PROFESSION_LEVEL: i32 = 50;

/// The sum the `Droprate`s of a drawn reward list must have.
pub const REWARD_RATE_SUM: i32 = 10_000;

/// One `content.profession_level` row (`CareerLevelUP`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProfessionLevel {
    /// `CraftLevel`.
    pub level: i32,
    /// `MinXp`.
    pub minimum_experience: i64,
    /// `MaxXp`.
    pub maximum_experience: i64,
}

/// The profession level of `experience` on the list `levels` (in its order), as the craft body finds it:
/// at or above the last row's maximum the last row's level, else the first row that holds the experience,
/// else 1; always 1 ..= [`MAXIMUM_PROFESSION_LEVEL`].
pub fn level_of(levels: &[ProfessionLevel], experience: i64) -> i32 {
    let level = match levels.last() {
        Some(last) if experience >= last.maximum_experience => last.level,
        _ => levels
            .iter()
            .find(|row| (row.minimum_experience..=row.maximum_experience).contains(&experience))
            .map_or(1, |row| row.level),
    };
    level.clamp(1, MAXIMUM_PROFESSION_LEVEL)
}

/// An item and how many pieces of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecipeInput {
    /// `ItemNum`.
    pub item: ItemId,
    /// `Amount`.
    pub amount: u32,
}

/// One rune socket of a reward (`ItemRuinSlot`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RewardRune {
    /// `isSlotEmpty`.
    pub is_empty: bool,
    /// `isSlotOpen`.
    pub is_open: bool,
    /// `SlotType`.
    pub kind: ERuinType,
    /// `SlotValue`.
    pub value: i32,
    /// `LimitedSlot`.
    pub limited: ERuinLimitedSlotType,
    /// `RuinFlag`.
    pub flag: ERuinFlagType,
    /// `RuinExpirationTime`.
    pub expiration_time: i32,
}

/// One reward (`ExchangeRewardItemInfo`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProfessionReward {
    /// `ItemNum`; `None` for 0, no item.
    pub item: Option<ItemId>,
    /// `Amount`.
    pub amount: u32,
    /// `Duration` of the item given.
    pub duration: i32,
    /// `RemainingRentalTime`.
    pub remaining_rental_time: i32,
    /// `ExpirationTime`: minutes the item lives (`guessed`); 0 = for ever.
    pub expiration_time: i32,
    /// `bFlag`: the flag of the item given.
    pub flag: ItemFlag,
    /// The rune sockets.
    pub runes: [RewardRune; 4],
    /// `Droprate`: the share of [`REWARD_RATE_SUM`] when one reward is drawn.
    pub drop_rate: i32,
}

impl ProfessionReward {
    /// How many pieces of `def`, the reward's item, are given: `Amount` of a stack, one of a single item.
    /// Two recipes (`MaterialBag7`, `MaterialBag30`) name 720 pieces of a single item whose `Duration` is
    /// 720 as well: read as the hours of the one bag (`guessed`).
    pub fn pieces(&self, def: &ItemDef) -> u32 {
        if def.is_stack() {
            self.amount
        } else {
            self.amount.min(1)
        }
    }
}

/// The rewards of a recipe or a rule.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RewardList {
    /// Whether every reward is given (`bGiveAllReward`); else one is drawn.
    pub gives_all: bool,
    /// The rewards in their order.
    pub rewards: Vec<ProfessionReward>,
}

impl RewardList {
    /// How many free slots the list asks for (`bGiveAllReward ? count : 1`; none for an empty list).
    pub fn slots(&self) -> usize {
        if self.gives_all {
            self.rewards.len()
        } else {
            self.rewards.len().min(1)
        }
    }

    /// The reward the number `drawn` (0 ..< [`REWARD_RATE_SUM`]) falls on; `None` when the rates do not
    /// add up to the sum, or are negative (the bodies refuse such a list).
    pub fn drawn(&self, drawn: i32) -> Option<&ProfessionReward> {
        let sum = self.rewards.iter().try_fold(0_i32, |sum, reward| {
            (reward.drop_rate >= 0).then(|| sum.checked_add(reward.drop_rate))?
        })?;
        if sum != REWARD_RATE_SUM {
            return None;
        }
        let mut end = 0_i32;
        self.rewards.iter().find(|reward| {
            end = end.saturating_add(reward.drop_rate);
            drawn < end
        })
    }
}

/// One `content.crafting_recipe` row (`CraftingExchangeAsset`).
#[derive(Debug, Clone, PartialEq)]
pub struct CraftingRecipe {
    /// The object path of the asset.
    pub asset: String,
    /// `bIsActive`: the crafting window hides a recipe without it.
    pub is_active: bool,
    /// `cType`; `None` is a recipe outside the professions.
    pub crafting_type: CraftSytemType,
    /// `CraftLevelInfo`: the asset of the level list.
    pub profession_asset: Option<String>,
    /// `NeedWeight`.
    pub required_weight: i32,
    /// `MinCraftLevel`.
    pub minimum_crafting_level: i32,
    /// `SuccesTime`, seconds (the body compares it with the seconds since the start).
    pub success_time_s: f32,
    /// `TimeMinutes`: the cooldown of the profession; 0 = none.
    pub cooldown_minutes: i32,
    /// `NeedReqLevel`; 0 = none.
    pub required_level: i32,
    /// `GainCraftingExp`.
    pub gained_experience: i64,
    /// `LoseCraftingExp`.
    pub lost_experience: i64,
    /// `cLoseType`.
    pub lost_crafting_type: CraftSytemType,
    /// `LoseGold`.
    pub price: Gold,
    /// `NeedItemArray`.
    pub inputs: Vec<RecipeInput>,
    /// `NeedCraftTypeAndXPInfo`.
    pub required_experience: Vec<(CraftSytemType, i64)>,
    /// `RewardItemArray`.
    pub rewards: RewardList,
    /// `RewardItemExArray`.
    pub extra_rewards: RewardList,
}

/// One `content.dismantle_rule` row (`DismantleExchangeAsset`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DismantleRule {
    /// The object path of the asset.
    pub asset: String,
    /// `bIsActive` and an `EquipType` other than 0.
    pub is_active: bool,
    /// `OwnerItemClass`: the quality the item must have.
    pub item_class: i32,
    /// `NeedWeight`.
    pub required_weight: i32,
    /// `LoseGold`.
    pub price: Gold,
    /// `RewardItemArray`.
    pub rewards: RewardList,
}

/// The turn speed percents of a profession by class category 1 ..= 4 (`GATHERING_BONUS`).
pub type ClassSpeeds = [i32; 4];

/// The rows of a [`ProfessionTable`].
#[derive(Debug, Default)]
pub struct ProfessionRows {
    /// Which profession each profession asset is (`content.profession`).
    pub kinds: Vec<(CraftSytemType, String)>,
    /// The level list of each profession asset.
    pub levels: Vec<(String, ProfessionLevel)>,
    /// The recipes.
    pub recipes: Vec<CraftingRecipe>,
    /// The recipe lists: the client's list table and a recipe asset (`content.crafting_recipe_list`).
    pub lists: Vec<(String, String)>,
    /// The dismantle rules.
    pub dismantle_rules: Vec<DismantleRule>,
    /// The class speeds by profession.
    pub class_speeds: Vec<(CraftSytemType, ClassSpeeds)>,
    /// The client's own item row of every craft reward.
    pub reward_items: Vec<Itemtable>,
}

/// The professions of the content.
#[derive(Debug, Default)]
pub struct ProfessionTable {
    kinds: BTreeMap<u8, String>,
    levels: BTreeMap<String, Vec<ProfessionLevel>>,
    recipes: BTreeMap<String, CraftingRecipe>,
    /// The recipe keys of each list table.
    lists: BTreeMap<String, BTreeSet<String>>,
    dismantle_rules: BTreeMap<String, DismantleRule>,
    class_speeds: BTreeMap<u8, ClassSpeeds>,
    reward_items: BTreeMap<ItemId, Itemtable>,
}

impl ProfessionTable {
    /// The table of `rows`; the levels of a list keep their order.
    pub fn new(rows: ProfessionRows) -> Self {
        let mut levels: BTreeMap<String, Vec<ProfessionLevel>> = BTreeMap::new();
        for (asset, level) in rows.levels {
            levels.entry(key(&asset)).or_default().push(level);
        }
        let mut lists: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (list, asset) in rows.lists {
            lists.entry(list).or_default().insert(key(&asset));
        }
        Self {
            kinds: rows
                .kinds
                .into_iter()
                .map(|(kind, asset)| (u8::from(kind), asset))
                .collect(),
            levels,
            recipes: rows
                .recipes
                .into_iter()
                .map(|recipe| (key(&recipe.asset), recipe))
                .collect(),
            lists,
            dismantle_rules: rows
                .dismantle_rules
                .into_iter()
                .map(|rule| (key(&rule.asset), rule))
                .collect(),
            class_speeds: rows
                .class_speeds
                .into_iter()
                .map(|(kind, speeds)| (u8::from(kind), speeds))
                .collect(),
            reward_items: rows
                .reward_items
                .into_iter()
                .map(|row| (ItemId(row.num), row))
                .collect(),
        }
    }

    /// The level list of the profession asset `asset`.
    pub fn levels(&self, asset: &str) -> Option<&[ProfessionLevel]> {
        self.levels.get(&key(asset)).map(Vec::as_slice)
    }

    /// The level list of the profession `kind`.
    pub fn levels_of(&self, kind: CraftSytemType) -> Option<&[ProfessionLevel]> {
        self.levels(self.kinds.get(&u8::from(kind))?)
    }

    /// The recipe of the asset `asset` (`package.object`).
    pub fn recipe(&self, asset: &str) -> Option<&CraftingRecipe> {
        self.recipes.get(&key(asset))
    }

    /// The recipe of the asset `asset`, if the crafting window of a client on the server number `server`
    /// shows it (K65 27-A; `docs/data/tables/crafting_recipe_list.md` 1c): an active recipe of the
    /// number's list or of the list every server has.
    pub fn offered(&self, asset: &str, server: i64) -> Option<&CraftingRecipe> {
        let recipe = self.recipe(asset).filter(|recipe| recipe.is_active)?;
        let lists = |list: &str| {
            self.lists
                .get(list)
                .is_some_and(|recipes| recipes.contains(&key(asset)))
        };
        (lists(EVERY_SERVERS_LIST) || server_list(server).is_some_and(lists)).then_some(recipe)
    }

    /// Distinct recipes of each list, added up.
    pub fn list_row_count(&self) -> usize {
        self.lists.values().map(BTreeSet::len).sum()
    }

    /// The dismantle rule of the asset `asset`.
    pub fn dismantle_rule(&self, asset: &str) -> Option<&DismantleRule> {
        self.dismantle_rules.get(&key(asset))
    }

    /// The speed percent of `kind` for the class category `category` (1 ..= 4), 0 without a row.
    pub fn class_speed(&self, kind: CraftSytemType, category: u8) -> i32 {
        let index = usize::from(category).checked_sub(1);
        self.class_speeds
            .get(&u8::from(kind))
            .zip(index)
            .and_then(|(speeds, index)| speeds.get(index))
            .copied()
            .unwrap_or(0)
    }

    /// The client's own row of the craft reward `item` (`Client_CraftExchangeResult`).
    pub fn reward_item(&self, item: ItemId) -> Option<&Itemtable> {
        self.reward_items.get(&item)
    }

    /// Every recipe.
    pub fn recipes(&self) -> impl Iterator<Item = &CraftingRecipe> {
        self.recipes.values()
    }

    /// Every dismantle rule.
    pub fn dismantle_rules(&self) -> impl Iterator<Item = &DismantleRule> {
        self.dismantle_rules.values()
    }
}

/// The list table every server's crafting window shows beside its own.
const EVERY_SERVERS_LIST: &str = "DT_NonCareer_Craft_ExchangeDB";

/// The list table of a server number, as the client's window picks it (`Set_DBInfo`); `None` for a
/// number without one.
fn server_list(server: i64) -> Option<&'static str> {
    Some(match server {
        0 => "DT_CraftExchange_DefaultDB",
        1 => "DT_CraftExchange_AArvadDB",
        2 => "DT_CraftExchange_TournamentDB",
        3 => "DT_CraftExchange_TestServerDB",
        4..=7 => "DT_CraftExchange_GalantisDB",
        _ => return None,
    })
}

/// The key of an object path.
fn key(asset: &str) -> String {
    asset.to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(level: i32, minimum_experience: i64, maximum_experience: i64) -> ProfessionLevel {
        ProfessionLevel {
            level,
            minimum_experience,
            maximum_experience,
        }
    }

    #[test]
    fn the_level_is_the_row_that_holds_the_experience() {
        let levels = [row(1, 0, 99), row(2, 100, 299), row(60, 400, 500)];
        for (experience, level) in [
            (0, 1),
            (99, 1),
            (100, 2),
            (299, 2),
            // A gap of the list: no row, level 1.
            (350, 1),
            (-1, 1),
            // Level 60 is cut to 50; at and above the last maximum too.
            (400, 50),
            (500, 50),
            (i64::MAX, 50),
        ] {
            assert_eq!(level_of(&levels, experience), level, "{experience}");
        }
        assert_eq!(level_of(&levels[..2], 5_000), 2, "the last row's level");
        assert_eq!(level_of(&[], 5_000), 1);
    }

    fn reward(item: i32, drop_rate: i32) -> ProfessionReward {
        let rune = RewardRune {
            is_empty: false,
            is_open: false,
            kind: ERuinType::Lock,
            value: 0,
            limited: ERuinLimitedSlotType::None,
            flag: ERuinFlagType::None,
            expiration_time: 0,
        };
        ProfessionReward {
            item: Some(ItemId(item)),
            amount: 1,
            duration: 1,
            remaining_rental_time: 0,
            expiration_time: 0,
            flag: ItemFlag::ItemFlagNone,
            runes: [rune; 4],
            drop_rate,
        }
    }

    #[test]
    fn a_draw_falls_on_each_reward_as_often_as_its_rate() {
        let list = RewardList {
            gives_all: false,
            rewards: vec![reward(1, 7_000), reward(2, 0), reward(3, 3_000)],
        };
        let mut hits = BTreeMap::new();
        for drawn in 0..REWARD_RATE_SUM {
            let item = list.drawn(drawn).unwrap().item.unwrap();
            *hits.entry(item.0).or_insert(0) += 1;
        }
        assert_eq!(hits, BTreeMap::from([(1, 7_000), (3, 3_000)]));
        assert_eq!(list.slots(), 1);
    }

    #[test]
    fn a_list_whose_rates_do_not_add_up_is_never_drawn() {
        for rates in [
            &[7_000, 2_999][..],
            &[10_000, 10_000],
            &[10_001, -1],
            &[i32::MAX, 1],
            &[],
        ] {
            let list = RewardList {
                gives_all: false,
                rewards: rates.iter().map(|rate| reward(1, *rate)).collect(),
            };
            assert_eq!(list.drawn(0), None, "{rates:?}");
        }
    }
}

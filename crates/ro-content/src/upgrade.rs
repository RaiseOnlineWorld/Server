//! The upgrade tables (Phase 4 Task 11b; `docs/phase-4/upgrade-tables.md`): what a scroll does to an
//! item, what one attempt costs, its chance, and the item a success gives.
//!
//! - [`UpgradeTable::anvil`]: the classic anvil (grade, refinement, refined grade, restoration,
//!   enchant), from `content.upgrade_cost`, `upgrade_enchant_scroll`, `upgrade_material` and
//!   `upgrade_rate`;
//! - [`UpgradeTable::accessory`]: one grade up or down, from `content.jewelry_upgrade` and
//!   `upgrade_rate`;
//! - [`UpgradeTable::recipe`]: the relic and Nyra recipes, from `content.rewindable_upgrade` and
//!   `rewindable_upgrade_material`;
//! - [`UpgradeTable::external_booster`]: the paid extra chance, from
//!   `content.upgrade_external_booster`.
//!
//! **The result item** has no column in any table: it follows from the items' names, classes, kinds
//! and stats ([`results`], `docs/data/tables/upgrade_rate.md` §7d, §7e), and is computed once, when
//! the content is loaded. An operation without a result, a fee or a chance is no operation
//! ([`NoUpgrade`]): the server refuses it.

use std::collections::{BTreeMap, HashMap, HashSet};

use ro_protocol::enums::SpinBoardPriceType;
use ro_protocol::facts;
use ro_util::{Gold, ItemId};

use crate::item::{ItemDef, ItemTable};
use crate::{ContentError, InvalidValue};

mod results;
mod rows;

pub use results::{EnchantStat, ResultCounts};
use results::{Results, graded_name};
pub use rows::{
    AccessoryRow, BoosterRow, CostRow, EVERY_SERVER, EnchantRow, MaterialRow, RateRow,
    RecipeScroll, RewindableRecipe, UpgradeRows,
};

/// An item number of the facts; a value that is no item number fails the build.
const fn fact_item(value: i64) -> ItemId {
    assert!(value > 0 && value <= i32::MAX as i64, "not an item number");
    #[expect(
        clippy::cast_possible_truncation,
        reason = "range checked by the assert above"
    )]
    let id = value as i32;
    ItemId(id)
}

/// The Refinement Scroll: a +7 to +10 item into the refined class.
const REFINEMENT_SCROLL: ItemId = fact_item(facts::UDP_UPGRADE_ITEM_REFINEMENT_SCROLL);
/// The Refined Item Upgrade Scroll: one step of the refined ladder.
const REFINED_UPGRADE_SCROLL: ItemId = fact_item(facts::UDP_UPGRADE_ITEM_REFINED_UPGRADE_SCROLL);
/// The Restoration Scroll: the first refined step back to the plain item.
const RESTORATION_SCROLL: ItemId = fact_item(facts::UDP_UPGRADE_ITEM_RESTORATION_SCROLL);

/// The item groups of the upgrade tables (`upgrade_rate.item_type`; the client's
/// `GetItemUpgradeItemType` 0x145739FF0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum UpgradeGroup {
    /// 1: the armor kinds 210, 220, 230 and 240.
    Armor,
    /// 2: the weapon kinds (`0x1456DC780`: the tens 1 to 8, 11, 14 and 18).
    Weapon,
    /// 3: the accessory kinds 91 to 94.
    Accessory,
    /// 4: the gathering tools 150 to 157.
    Tool,
}

impl UpgradeGroup {
    /// The group of an item kind (`content.item.kind`); `None` for a kind the client does not
    /// upgrade.
    pub fn of_kind(kind: i32) -> Option<Self> {
        match kind {
            210 | 220 | 230 | 240 => Some(Self::Armor),
            10..=89 | 110..=119 | 140..=149 | 180..=189 => Some(Self::Weapon),
            91..=94 => Some(Self::Accessory),
            150..=157 => Some(Self::Tool),
            _ => None,
        }
    }

    /// The stored number.
    pub const fn code(self) -> i32 {
        match self {
            Self::Armor => 1,
            Self::Weapon => 2,
            Self::Accessory => 3,
            Self::Tool => 4,
        }
    }
}

/// What a scroll does at the anvil.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AnvilOperation {
    /// One grade up (+1 to +10).
    Grade,
    /// The same grade in the refined class (+7 becomes +7.1).
    Refinement,
    /// One step of the refined ladder (+7.1 to +10).
    RefinedGrade,
    /// The first refined step back to the plain item (+7.1 becomes +7).
    Restoration,
    /// The same item with a stat.
    Enchant,
}

impl AnvilOperation {
    /// Whether the operation raises the grade on the item's own ladder (the client's "grade
    /// update" list, `getItemUpgradeRequiredItems`).
    pub const fn raises_the_grade(self) -> bool {
        matches!(self, Self::Grade | Self::RefinedGrade)
    }
}

/// Shards an attempt takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpgradeMaterial {
    /// The shard.
    pub item: ItemId,
    /// Pieces per attempt.
    pub count: u32,
}

/// A chance of success with its booster's addition, in ten-thousandths.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpgradeRate {
    /// `rate_basis_points`.
    pub base: i32,
    /// `boosted_rate_basis_points`: added with a booster.
    pub booster: i32,
}

/// One operation of the anvil: an item with a scroll.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnvilUpgrade {
    /// What it does.
    pub operation: AnvilOperation,
    /// The fee of one attempt, before the discounts.
    pub gold: Gold,
    /// The chance.
    pub rate: UpgradeRate,
    /// The shards.
    pub material: Option<UpgradeMaterial>,
    /// The item a success gives.
    pub result: ItemId,
    /// The grade of the result.
    pub result_grade: i32,
}

/// One change of an accessory: an item with a scroll.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccessoryUpgrade {
    /// One grade down instead of up.
    pub is_degrade: bool,
    /// The fee of one attempt, before the discounts.
    pub gold: Gold,
    /// The chance.
    pub rate: UpgradeRate,
    /// The shards.
    pub material: Option<UpgradeMaterial>,
    /// The item a success gives.
    pub result: ItemId,
}

/// The paid extra chance of one item group and currency (`content.upgrade_external_booster`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExternalBooster {
    /// The most a player can pay.
    pub maximum_price: i32,
    /// The bonus at the most, in percent of the chance.
    pub maximum_bonus: f32,
}

/// Why an item and a scroll make no upgrade.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum NoUpgrade {
    /// The item's kind cannot be upgraded.
    #[error("the item's kind cannot be upgraded")]
    Kind,
    /// No fee: the scroll does not fit the item (or its grade).
    #[error("the scroll does not fit the item")]
    Scroll,
    /// No chance is stored for the item and the scroll.
    #[error("no chance is stored for the item and the scroll")]
    Rate,
    /// No item is the result.
    #[error("no item is the result of the operation")]
    Result,
}

/// Number of rows of each table, for the tests' vacuum guards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpgradeCounts {
    /// `content.upgrade_rate`.
    pub rates: usize,
    /// `content.upgrade_cost`.
    pub costs: usize,
    /// `content.upgrade_material`.
    pub materials: usize,
    /// `content.upgrade_enchant_scroll`.
    pub enchants: usize,
    /// `content.jewelry_upgrade`.
    pub accessories: usize,
    /// `content.rewindable_upgrade`.
    pub recipes: usize,
    /// `content.rewindable_upgrade_material`.
    pub recipe_scrolls: usize,
    /// `content.upgrade_external_booster`.
    pub boosters: usize,
    /// The result items.
    pub results: ResultCounts,
}

/// Group, class, grade, sub grade, scroll.
type RateKey = (i32, i32, i32, i32, ItemId);

/// The upgrade tables of one build.
#[derive(Debug, Default)]
pub struct UpgradeTable {
    rates: HashMap<RateKey, UpgradeRate>,
    /// By class, grade and scroll, ordered, so that the scrolls of an item come in one order.
    costs: BTreeMap<(i32, i32, ItemId), (Option<i32>, Gold)>,
    materials: HashMap<(i32, i32, i32), UpgradeMaterial>,
    /// By class, kind and scroll.
    enchants: BTreeMap<(i32, i32, ItemId), (Gold, EnchantStat)>,
    /// The enchant scrolls left out: no item has their number.
    unknown_enchants: Vec<ItemId>,
    /// By class, grade and scroll.
    accessories: BTreeMap<(i32, i32, ItemId), AccessoryRow>,
    recipes: HashMap<ItemId, RewindableRecipe>,
    boosters: HashMap<i32, BoosterRow>,
    /// Every shard of the two material columns.
    shards: HashSet<ItemId>,
    results: Results,
}

impl UpgradeTable {
    /// The table of the loaded rows and items. An enchant scroll the items do not hold can never be
    /// laid in the anvil and is left out.
    ///
    /// # Errors
    /// [`ContentError::InvalidValue`] for an enchant scroll whose name names no stat: which item its
    /// enchants give would be unknown.
    pub(crate) fn new(rows: UpgradeRows, items: &ItemTable) -> Result<Self, ContentError> {
        let mut enchants = BTreeMap::new();
        let mut unknown_enchants = Vec::new();
        for row in rows.enchants {
            let Some(scroll) = items.get(row.scroll) else {
                unknown_enchants.push(row.scroll);
                continue;
            };
            let stat = EnchantStat::of_scroll_name(&scroll.item.name).ok_or_else(|| {
                ContentError::InvalidValue {
                    table: "item",
                    column: "name",
                    value: InvalidValue::Text(scroll.item.name.clone()),
                }
            })?;
            enchants.insert((row.class, row.kind, row.scroll), (row.gold, stat));
        }
        let shards = rows
            .materials
            .iter()
            .map(|row| row.material.item)
            .chain(rows.accessories.iter().map(|row| row.material.item))
            .collect();
        Ok(Self {
            shards,
            rates: rows
                .rates
                .into_iter()
                .map(|r| ((r.group, r.class, r.grade, r.sub_grade, r.scroll), r.rate))
                .collect(),
            costs: rows
                .costs
                .into_iter()
                .map(|r| ((r.class, r.grade, r.scroll), (r.sub_grade, r.gold)))
                .collect(),
            materials: rows
                .materials
                .into_iter()
                .map(|r| ((r.group, r.class, r.grade), r.material))
                .collect(),
            enchants,
            unknown_enchants,
            accessories: rows
                .accessories
                .into_iter()
                .map(|r| ((r.class, r.grade, r.scroll), r))
                .collect(),
            recipes: rows.recipes.into_iter().map(|r| (r.item, r)).collect(),
            boosters: rows.boosters.into_iter().map(|r| (r.id, r)).collect(),
            results: Results::new(items, &rows.links),
        })
    }

    /// Number of rows of each table.
    pub fn counts(&self) -> UpgradeCounts {
        UpgradeCounts {
            rates: self.rates.len(),
            costs: self.costs.len(),
            materials: self.materials.len(),
            enchants: self.enchants.len(),
            accessories: self.accessories.len(),
            recipes: self.recipes.len(),
            recipe_scrolls: self.recipes.values().map(|r| r.scrolls.len()).sum(),
            boosters: self.boosters.len(),
            results: self.results.counts(),
        }
    }

    /// The items of `content.rewindable_upgrade` without a scroll (`content.rewindable_upgrade_material`).
    pub fn recipes_without_a_scroll(&self) -> impl Iterator<Item = ItemId> {
        self.recipes
            .values()
            .filter(|recipe| recipe.scrolls.is_empty())
            .map(|recipe| recipe.item)
    }

    /// The scrolls of `content.upgrade_enchant_scroll` that are no item: their rows are left out.
    pub fn unknown_enchant_scrolls(&self) -> &[ItemId] {
        &self.unknown_enchants
    }

    /// What `scroll` does to `def` at the anvil.
    ///
    /// # Errors
    /// [`NoUpgrade`]: the operation does not exist, and the server refuses it.
    pub fn anvil(&self, def: &ItemDef, scroll: ItemId) -> Result<AnvilUpgrade, NoUpgrade> {
        let group = UpgradeGroup::of_kind(def.item.kind)
            .filter(|group| *group != UpgradeGroup::Accessory)
            .ok_or(NoUpgrade::Kind)?;
        let class = def.gear.quality;
        let (grade, sub_grade) =
            graded_name(&def.item.name).map_or((0, 0), |name| (name.grade, name.sub_grade));
        let id = def.item.item_id;
        let (operation, gold, result) = if let Some((gold, stat)) =
            self.enchants.get(&(class, def.item.kind, scroll))
        {
            let result = self.results.enchanted(id, *stat);
            (AnvilOperation::Enchant, *gold, result)
        } else {
            let (only_sub_grade, gold) = self
                .costs
                .get(&(class, grade, scroll))
                .ok_or(NoUpgrade::Scroll)?;
            if only_sub_grade.is_some_and(|only| only != sub_grade) {
                return Err(NoUpgrade::Scroll);
            }
            let (operation, result) = match scroll {
                REFINEMENT_SCROLL => (AnvilOperation::Refinement, self.results.refined(id)),
                REFINED_UPGRADE_SCROLL => (AnvilOperation::RefinedGrade, self.results.raised(id)),
                RESTORATION_SCROLL => (AnvilOperation::Restoration, self.results.restored(id)),
                _ => (AnvilOperation::Grade, self.results.raised(id)),
            };
            (operation, *gold, result)
        };
        let rate = *self
            .rates
            .get(&(group.code(), class, grade, sub_grade, scroll))
            .ok_or(NoUpgrade::Rate)?;
        let (result, result_grade) = result.ok_or(NoUpgrade::Result)?;
        let material = if operation == AnvilOperation::Grade {
            self.materials.get(&(group.code(), class, grade)).copied()
        } else {
            None
        };
        Ok(AnvilUpgrade {
            operation,
            gold,
            rate,
            material,
            result,
            result_grade,
        })
    }

    /// What `scroll` does to the accessory `def`.
    ///
    /// # Errors
    /// [`NoUpgrade`]: the change does not exist, and the server refuses it.
    pub fn accessory(&self, def: &ItemDef, scroll: ItemId) -> Result<AccessoryUpgrade, NoUpgrade> {
        if UpgradeGroup::of_kind(def.item.kind) != Some(UpgradeGroup::Accessory) {
            return Err(NoUpgrade::Kind);
        }
        let class = def.gear.quality;
        let grade = graded_name(&def.item.name).map_or(0, |name| name.grade);
        let row = self
            .accessories
            .get(&(class, grade, scroll))
            .ok_or(NoUpgrade::Scroll)?;
        let rate = *self
            .rates
            .get(&(UpgradeGroup::Accessory.code(), class, grade, 0, scroll))
            .ok_or(NoUpgrade::Rate)?;
        let id = def.item.item_id;
        let result = if row.is_degrade {
            self.results.lowered(id)
        } else {
            self.results.raised(id)
        };
        Ok(AccessoryUpgrade {
            is_degrade: row.is_degrade,
            gold: row.gold,
            rate,
            material: (row.material.count > 0).then_some(row.material),
            result: result.ok_or(NoUpgrade::Result)?.0,
        })
    }

    /// The scrolls the anvil takes for `def`: those of its fees in item order, then its enchants.
    pub fn anvil_scrolls(&self, def: &ItemDef) -> Vec<ItemId> {
        let class = def.gear.quality;
        let grade = graded_name(&def.item.name).map_or(0, |name| name.grade);
        let kind = def.item.kind;
        let all =
            |second: i32| (class, second, ItemId(i32::MIN))..=(class, second, ItemId(i32::MAX));
        self.costs
            .range(all(grade))
            .map(|((_, _, scroll), _)| *scroll)
            .chain(
                self.enchants
                    .range(all(kind))
                    .map(|((_, _, scroll), _)| *scroll),
            )
            .collect()
    }

    /// The scrolls the accessory `def` takes, in item order.
    pub fn accessory_scrolls(&self, def: &ItemDef) -> Vec<ItemId> {
        let class = def.gear.quality;
        let grade = graded_name(&def.item.name).map_or(0, |name| name.grade);
        self.accessories
            .range((class, grade, ItemId(i32::MIN))..=(class, grade, ItemId(i32::MAX)))
            .map(|((_, _, scroll), _)| *scroll)
            .collect()
    }

    /// The +1 form of `item` (K412 (3), the New Year pool of broken items): the item of its ladder at grade 1; a refined
    /// item goes down its refined steps, is restored to its plain form at the first one (`+7.1` → `+7`, guessed for
    /// the pool) and goes on down. `None` when its ladder reaches no plain +1.
    pub fn first_grade(&self, item: ItemId) -> Option<ItemId> {
        self.results.first_grade(item)
    }

    /// The grade in the name of `def` (`Sunshard (+7.2)` is 7); 0 for a name without one.
    pub fn grade(def: &ItemDef) -> i32 {
        graded_name(&def.item.name).map_or(0, |name| name.grade)
    }

    /// Whether `item` is a shard that some upgrade takes.
    pub fn is_shard(&self, item: ItemId) -> bool {
        self.shards.contains(&item)
    }

    /// The relic or Nyra recipe of `item`.
    pub fn recipe(&self, item: ItemId) -> Option<&RewindableRecipe> {
        self.recipes.get(&item)
    }

    /// The paid extra chance for an item of quality `class` in the currency `price`
    /// (`GetItemUpgradeExBoosterTableID` 0x145739E60: the class's base number plus the currency).
    /// `None`: not offered.
    pub fn external_booster(
        &self,
        class: i32,
        price: SpinBoardPriceType,
    ) -> Option<&ExternalBooster> {
        let base = match class {
            1 => 0,
            2 => 100,
            3 | 5 => 200,
            33..=35 => 300,
            36..=38 => 500,
            39..=41 => 600,
            _ => return None,
        };
        let id = i32::from(u8::from(price)).checked_add(base)?;
        self.boosters
            .get(&id)
            .filter(|row| row.price == price && row.booster.maximum_price > 0)
            .map(|row| &row.booster)
    }
}

#[cfg(test)]
mod tests;

//! The rows of the upgrade tables, as the loader reads them ([`super::UpgradeTable`] is built from
//! them).

use ro_protocol::enums::SpinBoardPriceType;
use ro_util::{Gold, ItemId};

use super::{ExternalBooster, UpgradeMaterial, UpgradeRate};

/// `upgrade_rate.server_id` of a chance that holds on every server, as the client reads it
/// (`getItemUpgradeRate` 0x14574D8B0). The loader refuses any other list: a chance for one server
/// only is not served.
pub const EVERY_SERVER: &str = "0";

/// `content.upgrade_rate`, without the row number and the basis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateRow {
    /// `item_type`.
    pub group: i32,
    /// `item_class`.
    pub class: i32,
    /// `item_grade`.
    pub grade: i32,
    /// `item_sub_grade`.
    pub sub_grade: i32,
    /// `required_item_id`.
    pub scroll: ItemId,
    /// The two chances.
    pub rate: UpgradeRate,
}

/// `content.upgrade_cost`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CostRow {
    /// `scroll_item_id`.
    pub scroll: ItemId,
    /// `item_class`.
    pub class: i32,
    /// `item_grade`.
    pub grade: i32,
    /// `required_item_sub_grade`: the only sub grade the fee holds for; `None` = any.
    pub sub_grade: Option<i32>,
    /// `gold_cost`.
    pub gold: Gold,
}

/// `content.upgrade_material`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaterialRow {
    /// `item_type`.
    pub group: i32,
    /// `item_class`.
    pub class: i32,
    /// `item_grade`.
    pub grade: i32,
    /// The shard and its count.
    pub material: UpgradeMaterial,
}

/// `content.upgrade_enchant_scroll`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnchantRow {
    /// `item_class`.
    pub class: i32,
    /// `item_kind`.
    pub kind: i32,
    /// `scroll_item_id`.
    pub scroll: ItemId,
    /// `gold_cost`.
    pub gold: Gold,
}

/// `content.jewelry_upgrade`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccessoryRow {
    /// `item_class`.
    pub class: i32,
    /// `item_grade`.
    pub grade: i32,
    /// `is_degrade`.
    pub is_degrade: bool,
    /// `scroll_item_id`.
    pub scroll: ItemId,
    /// `gold_cost`.
    pub gold: Gold,
    /// The shard; a count of 0 is none.
    pub material: UpgradeMaterial,
}

/// What one scroll gives a relic or Nyra recipe (`content.rewindable_upgrade_material`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecipeScroll {
    /// The scroll.
    pub scroll: ItemId,
    /// The chance; the booster adds its part.
    pub rate: UpgradeRate,
    /// The fee of one attempt, before the discounts.
    pub gold: Gold,
}

/// A relic or Nyra recipe (`content.rewindable_upgrade`). Its `is_active` is not loaded: the server
/// accepts an inactive recipe (K188).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RewindableRecipe {
    /// The item laid in the window.
    pub item: ItemId,
    /// The level after a success; a pass coupon counts only for its own level.
    pub next_grade: i32,
    /// The booster.
    pub booster: ItemId,
    /// What a success gives.
    pub success: ItemId,
    /// What a failure gives: never nothing.
    pub fail: ItemId,
    /// The scrolls it takes.
    pub scrolls: Vec<RecipeScroll>,
}

/// `content.upgrade_external_booster`, the columns the lookup reads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoosterRow {
    /// `upgrade_external_booster_id`.
    pub id: i32,
    /// `price_type`.
    pub price: SpinBoardPriceType,
    /// The most price and bonus.
    pub booster: ExternalBooster,
}

/// The rows a [`super::UpgradeTable`] is built from.
#[derive(Debug, Clone, Default)]
pub struct UpgradeRows {
    /// `content.upgrade_rate`.
    pub rates: Vec<RateRow>,
    /// `content.upgrade_cost`.
    pub costs: Vec<CostRow>,
    /// `content.upgrade_material`.
    pub materials: Vec<MaterialRow>,
    /// `content.upgrade_enchant_scroll`.
    pub enchants: Vec<EnchantRow>,
    /// `content.jewelry_upgrade`.
    pub accessories: Vec<AccessoryRow>,
    /// `content.rewindable_upgrade` with its materials.
    pub recipes: Vec<RewindableRecipe>,
    /// `content.upgrade_external_booster`.
    pub boosters: Vec<BoosterRow>,
    /// `content.item.effect1` of the items whose name carries a grade: the last tie break of a
    /// result item (`upgrade_rate.md` §7d). Nothing else reads the column, its meaning is open.
    pub links: Vec<(ItemId, i32)>,
}

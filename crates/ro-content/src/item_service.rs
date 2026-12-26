//! The tables of the item services beside the upgrade (Phase 4 Task 11c;
//! `docs/phase-4/re-item-services.md`): the costume groups of the cross exchange
//! (`content.item_cross_exchange`, `content.item_cross_exchange_item`), the recovery list
//! (`content.item_recovery`) and the recipes of the Item Combine window (`content.item_change`).
//!
//! A row that asks for something the server does not serve stops the boot, naming the table and the
//! column: every such column is constant in build 2026-12-04, so it can only come from a later client.

use std::collections::{BTreeMap, BTreeSet};

use ro_protocol::enums::{
    ERuinFlagType, ERuinLimitedSlotType, ERuinType, ItemFlag, SpinBoardPriceType,
};
use ro_util::{Gold, ItemId};

use crate::{ContentError, InvalidValue};

/// The certain chance of `content.item_change.rate`: the unit is a ten-thousandth (`guessed`,
/// `docs/phase-3/guessed-values.md`; 2,500 of the 2,681 recipes have 10,000).
pub const ITEM_CHANGE_RATE_SCALE: u32 = 10_000;

/// One `content.item_cross_exchange` row: costumes that can be swapped for one another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrossExchangeGroup {
    /// The object path of the client's data asset (table key).
    pub asset: String,
    /// The currency of the price; the table takes gold only.
    pub price_type: SpinBoardPriceType,
    /// The price of one swap.
    pub price: Gold,
    /// The items of the group (the client's list names one of them twice).
    pub items: BTreeSet<ItemId>,
}

/// One `content.item_recovery` row: a bound item and its free version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemRecovery {
    /// The object path of the client's list.
    pub asset: String,
    /// The item given.
    pub item: ItemId,
    /// The flag it must carry.
    pub flag: ItemFlag,
    /// The item received.
    pub recovered: ItemId,
    /// Its flag.
    pub recovered_flag: ItemFlag,
    /// The price (`RecovedCostPrice`, gold).
    pub price: Gold,
    /// Whether the list asks for an active premium (`NeedPremiumForExchange`, a member of the list, not of
    /// its rows): false for every list of the build, whose assets do not store it (the class default,
    /// `docs/phase-4/RE-queue.md` Q-UP-2), so it is not imported.
    pub needs_premium: bool,
}

/// One `content.item_change` row: a recipe of the Item Combine window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemChange {
    /// `item_change_id`.
    pub id: i32,
    /// The items it uses up, one entry per piece, in the order of the row: the first one is the item
    /// that is changed (the same item may be asked for several times).
    pub required: Vec<ItemId>,
    /// The item received.
    pub given: ItemId,
    /// The chance of success in ten-thousandths ([`ITEM_CHANGE_RATE_SCALE`]).
    pub rate: u32,
    /// The item given back when the change fails: one of [`Self::required`].
    pub kept_on_failure: Option<ItemId>,
}

/// One `content.costume_rune` row: the bonus a coupon gives a costume (Phase 4 Task 35).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CostumeRune {
    /// The coupon.
    pub coupon: ItemId,
    /// The index of the rune slot the bonus goes into: its place less one (`guessed`).
    pub slot_index: usize,
    /// `content.item.kind` of the items that take it.
    pub item_kind: i32,
    /// The price.
    pub price: Gold,
    /// The bonus.
    pub kind: ERuinType,
    /// Its value.
    pub value: i32,
    /// Its flag.
    pub flag: ERuinFlagType,
    /// The equipment slot it is limited to.
    pub limited: ERuinLimitedSlotType,
}

/// The item service tables, looked up as the requests name them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ItemServiceTable {
    groups: Vec<CrossExchangeGroup>,
    /// The group of each item: an item is in one group at most.
    group_of: BTreeMap<ItemId, usize>,
    recoveries: BTreeMap<ItemId, ItemRecovery>,
    changes: BTreeMap<i32, ItemChange>,
    costume_runes: BTreeMap<ItemId, CostumeRune>,
}

fn refused(table: &'static str, column: &'static str, value: impl Into<i64>) -> ContentError {
    ContentError::InvalidValue {
        table,
        column,
        value: InvalidValue::Number(value.into()),
    }
}

impl ItemServiceTable {
    /// The table with the coupons `rows`, one row per coupon (the table's key).
    pub fn with_costume_runes(mut self, rows: impl IntoIterator<Item = CostumeRune>) -> Self {
        self.costume_runes = rows.into_iter().map(|row| (row.coupon, row)).collect();
        self
    }

    /// The bonus of `coupon`.
    pub fn costume_rune(&self, coupon: ItemId) -> Option<&CostumeRune> {
        self.costume_runes.get(&coupon)
    }

    /// How many coupons there are.
    pub fn costume_rune_count(&self) -> usize {
        self.costume_runes.len()
    }

    /// The tables of the three lists.
    ///
    /// # Errors
    /// [`ContentError::InvalidValue`] for a price that is not gold or is negative, an item in two
    /// groups or in the recovery list twice, a chance above 100 %, a recipe without an input, and an
    /// item kept on a failure that the recipe does not ask for exactly once.
    pub fn new(
        groups: Vec<CrossExchangeGroup>,
        recoveries: Vec<ItemRecovery>,
        changes: Vec<ItemChange>,
    ) -> Result<Self, ContentError> {
        let mut table = Self::default();
        for (index, group) in groups.iter().enumerate() {
            let name = "item_cross_exchange";
            if group.price_type != SpinBoardPriceType::PriceGold {
                let price_type = u8::from(group.price_type);
                return Err(refused(name, "price_type", price_type));
            }
            if group.price.0 < 0 {
                return Err(refused(name, "price", group.price.0));
            }
            for item in &group.items {
                if table.group_of.insert(*item, index).is_some() {
                    return Err(refused("item_cross_exchange_item", "item_id", item.0));
                }
            }
        }
        table.groups = groups;
        for recovery in recoveries {
            let (name, item) = ("item_recovery", recovery.item);
            if recovery.price.0 < 0 {
                return Err(refused(name, "gold_cost", recovery.price.0));
            }
            if table.recoveries.insert(item, recovery).is_some() {
                return Err(refused(name, "item_id", item.0));
            }
        }
        for change in changes {
            let name = "item_change";
            if change.rate > ITEM_CHANGE_RATE_SCALE {
                return Err(refused(name, "rate", change.rate));
            }
            if change.required.is_empty() {
                return Err(refused(name, "required_item_id1", 0));
            }
            if let Some(kept) = change.kept_on_failure
                && change.required.iter().filter(|item| **item == kept).count() != 1
            {
                return Err(refused(name, "recover_item_id", kept.0));
            }
            let id = change.id;
            if table.changes.insert(id, change).is_some() {
                return Err(refused(name, "item_change_id", id));
            }
        }
        Ok(table)
    }

    /// The costume groups, by asset.
    pub fn cross_exchanges(&self) -> &[CrossExchangeGroup] {
        &self.groups
    }

    /// The costume group `item` belongs to.
    pub fn cross_exchange_of(&self, item: ItemId) -> Option<&CrossExchangeGroup> {
        self.groups.get(*self.group_of.get(&item)?)
    }

    /// The recovery of `item`.
    pub fn recovery_of(&self, item: ItemId) -> Option<&ItemRecovery> {
        self.recoveries.get(&item)
    }

    /// The recipe `id`.
    pub fn change(&self, id: i32) -> Option<&ItemChange> {
        self.changes.get(&id)
    }

    /// How many groups, grouped items, recoveries and recipes there are.
    pub fn counts(&self) -> [usize; 4] {
        [
            self.groups.len(),
            self.group_of.len(),
            self.recoveries.len(),
            self.changes.len(),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(asset: &str, items: &[i32]) -> CrossExchangeGroup {
        CrossExchangeGroup {
            asset: asset.to_owned(),
            price_type: SpinBoardPriceType::PriceGold,
            price: Gold(100_000),
            items: items.iter().copied().map(ItemId).collect(),
        }
    }

    fn recovery(item: i32) -> ItemRecovery {
        ItemRecovery {
            asset: "list".to_owned(),
            item: ItemId(item),
            flag: ItemFlag::ItemFlagSoulbound,
            recovered: ItemId(2),
            recovered_flag: ItemFlag::ItemFlagNone,
            price: Gold(50_000),
            needs_premium: false,
        }
    }

    fn change(id: i32) -> ItemChange {
        ItemChange {
            id,
            required: [5, 5, 6].map(ItemId).to_vec(),
            given: ItemId(7),
            rate: 1_500,
            kept_on_failure: None,
        }
    }

    #[track_caller]
    fn column(
        groups: Vec<CrossExchangeGroup>,
        recoveries: Vec<ItemRecovery>,
        changes: Vec<ItemChange>,
    ) -> &'static str {
        match ItemServiceTable::new(groups, recoveries, changes) {
            Err(ContentError::InvalidValue { column, .. }) => column,
            other => panic!("expected a refused column, got {other:?}"),
        }
    }

    #[test]
    fn every_list_is_found_by_what_a_request_names() {
        let table = ItemServiceTable::new(
            vec![group("a", &[1, 2]), group("b", &[3])],
            vec![recovery(9)],
            vec![change(4)],
        )
        .unwrap();
        assert_eq!(table.counts(), [2, 3, 1, 1]);
        assert_eq!(table.cross_exchange_of(ItemId(2)).unwrap().asset, "a");
        assert_eq!(table.cross_exchange_of(ItemId(3)).unwrap().asset, "b");
        assert_eq!(table.cross_exchange_of(ItemId(4)), None);
        assert_eq!(table.recovery_of(ItemId(9)), Some(&recovery(9)));
        assert_eq!(table.recovery_of(ItemId(1)), None);
        assert_eq!(table.change(4), Some(&change(4)));
        assert_eq!(table.change(5), None);
    }

    #[test]
    fn a_row_the_server_does_not_serve_is_refused_by_its_column() {
        let none = || (Vec::new(), Vec::new());
        let (r, c) = none();
        let priced = CrossExchangeGroup {
            price_type: SpinBoardPriceType::PriceRiseCash,
            ..group("a", &[1])
        };
        assert_eq!(column(vec![priced], r, c), "price_type");
        let (r, c) = none();
        let negative = CrossExchangeGroup {
            price: Gold(-1),
            ..group("a", &[1])
        };
        assert_eq!(column(vec![negative], r, c), "price");
        let (r, c) = none();
        let twice = vec![group("a", &[1]), group("b", &[1])];
        assert_eq!(column(twice, r, c), "item_id");

        let recovered = |rows| column(Vec::new(), rows, Vec::new());
        assert_eq!(recovered(vec![recovery(1), recovery(1)]), "item_id");
        let negative = ItemRecovery {
            price: Gold(-1),
            ..recovery(1)
        };
        assert_eq!(recovered(vec![negative]), "gold_cost");

        let changed = |row| column(Vec::new(), Vec::new(), vec![row]);
        let above = ItemChange {
            rate: ITEM_CHANGE_RATE_SCALE + 1,
            ..change(1)
        };
        assert_eq!(changed(above), "rate");
        let empty = ItemChange {
            required: Vec::new(),
            ..change(1)
        };
        assert_eq!(changed(empty), "required_item_id1");
        for kept in [5, 7] {
            let kept = ItemChange {
                kept_on_failure: Some(ItemId(kept)),
                ..change(1)
            };
            assert_eq!(changed(kept), "recover_item_id", "twice, or not at all");
        }
        let same = vec![change(1), change(1)];
        assert_eq!(column(Vec::new(), Vec::new(), same), "item_change_id");
    }
}

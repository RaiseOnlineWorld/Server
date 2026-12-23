//! NPC shop lists (`content.npc_shop_item`, `docs/data/tables/npc_shop_item.md`).
//!
//! An NPC sells the list whose number equals its `m_iSellingGroup`. The list holds item numbers only:
//! the `buy_price` column of the table is not the price paid (the client reads the item's `BuyPrice`,
//! E-5), so it is not loaded. Group 1000 is the test shop (K55). The boot refuses lists that would
//! let a player earn gold by selling back ([`check_sell_back`], npc_shop_item.md 2d.1, R-RUST-3).

use std::collections::BTreeMap;

use ro_util::ItemId;

use crate::{ContentError, ItemTable};

/// `content.npc_shop_item.selling_group_id`: the number of a list of goods.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SellingGroupId(pub i32);

/// The test shop: not an NPC list (npc_shop_item.md 2, K55).
pub const TEST_SHOP: SellingGroupId = SellingGroupId(1000);

/// Pieces a test-shop row hands out when its `sell_price` is 0 (npc_shop_item.md 2d.4).
const DEFAULT_TEST_SHOP_PIECES: u32 = 1;

/// One shop list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShopList {
    group: SellingGroupId,
    /// Item -> `sell_price` as stored (the pieces a test-shop row hands out; 0 in every NPC list).
    rows: BTreeMap<ItemId, u32>,
}

impl ShopList {
    /// The list's number.
    pub fn group(&self) -> SellingGroupId {
        self.group
    }

    /// `true` if the list sells `item`.
    pub fn offers(&self, item: ItemId) -> bool {
        self.rows.contains_key(&item)
    }

    /// The items of the list, ascending.
    pub fn items(&self) -> impl Iterator<Item = ItemId> + '_ {
        self.rows.keys().copied()
    }

    /// Number of items in the list.
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// `true` if the list has no item.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Most pieces one `Server_TestShopGiveRewardItem` may give of `item`: the row's `sell_price`,
    /// 1 when it is 0 (npc_shop_item.md 2d.4). `None` if this is not the test shop or it does not
    /// offer `item`.
    pub fn test_shop_pieces(&self, item: ItemId) -> Option<u32> {
        if self.group != TEST_SHOP {
            return None;
        }
        self.rows
            .get(&item)
            .map(|pieces| (*pieces).max(DEFAULT_TEST_SHOP_PIECES))
    }
}

/// The shop lists by number.
#[derive(Debug, Default)]
pub struct ShopTable {
    lists: BTreeMap<SellingGroupId, ShopList>,
    /// The highest `premium_type.item_sell_percent` of any premium kind (0 with none).
    highest_sell_percent: i32,
}

impl ShopTable {
    /// Builds the table from `(group, item, stored sell_price)` rows.
    pub(crate) fn new(
        rows: impl IntoIterator<Item = (SellingGroupId, ItemId, u32)>,
        highest_sell_percent: i32,
    ) -> Self {
        let mut lists: BTreeMap<SellingGroupId, ShopList> = BTreeMap::new();
        for (group, item, pieces) in rows {
            lists
                .entry(group)
                .or_insert_with(|| ShopList {
                    group,
                    rows: BTreeMap::new(),
                })
                .rows
                .insert(item, pieces);
        }
        Self {
            lists,
            highest_sell_percent,
        }
    }

    /// The highest `item_sell_percent` of any premium kind: what the boot check of the sell-back
    /// invariant assumed (npc_shop_item.md 2d.1).
    pub fn highest_sell_percent(&self) -> i32 {
        self.highest_sell_percent
    }

    /// The list with this number, if it exists.
    pub fn list(&self, group: SellingGroupId) -> Option<&ShopList> {
        self.lists.get(&group)
    }

    /// `true` if `group` is the test shop (list 1000, K55).
    pub fn is_test_shop(&self, group: SellingGroupId) -> bool {
        group == TEST_SHOP
    }

    /// Every list, ascending by number.
    pub fn lists(&self) -> impl Iterator<Item = &ShopList> {
        self.lists.values()
    }

    /// Number of lists.
    pub fn list_count(&self) -> usize {
        self.lists.len()
    }

    /// Number of `(list, item)` rows.
    pub fn row_count(&self) -> usize {
        self.lists.values().map(ShopList::len).sum()
    }
}

/// The most an NPC pays for one piece of an item that costs `price`: the full price for an item
/// that sells at full price, else `price / 5 x (100 + sell_percent) / 100` (E-6, npc_shop_item.md
/// 2d.1). `None` on overflow.
fn pay_back(price: i64, sells_at_full_price: bool, sell_percent: i32) -> Option<i128> {
    if sells_at_full_price {
        return Some(i128::from(price));
    }
    i128::from(price / SELL_DIVISOR)
        .checked_mul(i128::from(PERCENT_BASE).checked_add(i128::from(sell_percent))?)?
        .checked_div(i128::from(PERCENT_BASE))
}

/// An NPC pays one fifth of the item's `BuyPrice` (E-6).
const SELL_DIVISOR: i64 = 5;
/// 100 percent.
const PERCENT_BASE: i32 = 100;

/// Refuses a list that buys an item back above its price, for the highest `item_sell_percent` of any
/// premium kind (`ShopTable::highest_sell_percent`), and a list that names an item no row holds. The test shop is
/// not an NPC list and is skipped (npc_shop_item.md 2d.1).
pub(crate) fn check_sell_back(shops: &ShopTable, items: &ItemTable) -> Result<(), ContentError> {
    let max_sell_percent = shops.highest_sell_percent();
    for list in shops.lists() {
        for item_id in list.items() {
            let Some(item) = items.get(item_id) else {
                return Err(ContentError::UnknownItem {
                    table: "npc_shop_item",
                    item_id: item_id.0,
                });
            };
            if list.group() == TEST_SHOP {
                continue;
            }
            let price = item.buy_price.0;
            let paid = pay_back(price, item.sells_at_full_price, max_sell_percent);
            if paid.is_none_or(|paid| paid > i128::from(price)) {
                return Err(ContentError::ShopSellBack {
                    selling_group: list.group().0,
                    item_id: item_id.0,
                    price,
                    sell_percent: max_sell_percent,
                });
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pay_back_follows_the_client_formula() {
        assert_eq!(pay_back(600, false, 0), Some(120));
        assert_eq!(pay_back(600, false, 15), Some(138));
        // The full-price flag decides: the normal formula would pay 1,200,000 at 500 percent.
        assert_eq!(pay_back(1_000_000, true, 500), Some(1_000_000));
        assert_eq!(pay_back(1_000_000, false, 500), Some(1_200_000));
        assert_eq!(
            pay_back(i64::MAX, false, i32::MAX),
            Some(i128::from(i64::MAX / 5) * (i128::from(i32::MAX) + 100) / 100)
        );
    }

    #[test]
    fn test_shop_pieces_default_to_one() {
        let table = ShopTable::new(
            [
                (TEST_SHOP, ItemId(1), 0),
                (TEST_SHOP, ItemId(2), 5),
                (SellingGroupId(201), ItemId(3), 0),
            ],
            0,
        );
        let test = table.list(TEST_SHOP).unwrap();
        assert_eq!(test.test_shop_pieces(ItemId(1)), Some(1));
        assert_eq!(test.test_shop_pieces(ItemId(2)), Some(5));
        assert_eq!(test.test_shop_pieces(ItemId(9)), None);
        assert_eq!(
            table
                .list(SellingGroupId(201))
                .unwrap()
                .test_shop_pieces(ItemId(3)),
            None
        );
    }
}

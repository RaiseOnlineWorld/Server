//! The products of the web shop (`content.cash_shop_product` and its four children, K196, K199,
//! K200; `docs/data/tables/cash_shop_product.md`): what a product costs, who may buy it, and what a
//! purchase gives. Read by the shop's pages and by the purchase (Phase 4 Task 28, K203).

use std::collections::BTreeMap;

use ro_protocol::enums::{CashShopCategory, CashShopCurrency, ClassType, ECharacterGender, Nation};
use ro_util::ItemId;

use crate::PremiumKind;

/// `cash_shop_product_id`: the shop's own product number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CashShopProductId(pub i32);

/// One item a purchase gives (`content.cash_shop_product_item`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CashShopItem {
    /// The item.
    pub item: ItemId,
    /// How many of it, at least 1.
    pub count: u32,
    /// Uses each given item holds; `None`: the item's own number (`item.duration`).
    pub use_count: Option<i32>,
    /// Hours the item lasts from the purchase on; `None`: no limit.
    pub duration_hours: Option<u32>,
    /// Hours the piece stays bound to its character from the delivery on (K249); 0: not bound.
    pub bound_hours: u32,
    /// Whether the piece may be traded between players once it is not bound (K252 (1)); a player's
    /// stall takes it then either way.
    pub is_tradable: bool,
    /// Whether the piece may ever be sold, by a stall or to an NPC (K255 (1)). `false` only with
    /// [`Self::is_tradable`] false and no hours (the table's check).
    pub is_sellable: bool,
    /// Whether the piece may lie in the account's bank (K255 (1)). `false` only with [`Self::is_sellable`]
    /// false.
    pub is_bankable: bool,
}

/// One premium a purchase gives (`content.cash_shop_product_premium`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CashShopPremium {
    /// The premium kind (`EPremiumType`).
    pub kind: PremiumKind,
    /// How much longer it lasts, in hours, at least 1.
    pub hours: u32,
}

/// Who may buy a product: every `None` is "anyone".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CashShopLimits {
    /// The nation (the game's `Nation`, not the shop's filter number).
    pub nation: Option<Nation>,
    /// The class family (`ClassType` 1 warrior, 2 rogue, 3 mage, 4 priest: the game's numbers,
    /// not the shop's filter numbers).
    pub class: Option<ClassType>,
    /// The gender.
    pub gender: Option<ECharacterGender>,
    /// The lowest level.
    pub required_level: Option<i32>,
}

/// One product with its children.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CashShopProduct {
    /// The product number.
    pub id: CashShopProductId,
    /// The name the shop shows.
    pub name: String,
    /// The shop's details, one line per line feed.
    pub description: String,
    /// The price in `currency`, above 0.
    pub price: i64,
    /// What the price is paid in.
    pub currency: CashShopCurrency,
    /// The struck-through price of a discount.
    pub old_price: Option<i64>,
    /// Pieces left at load; `None` = unlimited. The purchase checks the stored stock again.
    pub stock: Option<i32>,
    /// Who may buy it.
    pub limits: CashShopLimits,
    /// The shop offers it.
    pub is_on_sale: bool,
    /// The shop lets it be given as a gift (Phase 4 Task 36; a gift is paid with Cash besides).
    pub is_giftable: bool,
    /// Its place in the shop's full list.
    pub sort_order: i32,
    /// The pages that list it, with its place there.
    pub categories: Vec<(CashShopCategory, i32)>,
    /// Its pictures' file names, in order.
    pub images: Vec<String>,
    /// The items a purchase gives.
    pub items: Vec<CashShopItem>,
    /// The premiums a purchase gives.
    pub premiums: Vec<CashShopPremium>,
}

impl CashShopProduct {
    /// Whether a page lists it.
    pub fn is_in(&self, category: CashShopCategory) -> bool {
        self.categories.iter().any(|(c, _)| *c == category)
    }

    /// The free pieces a premium brings: its item rows. A purchase writes one order for each, beside the
    /// premium's own (K256 (3)); empty for a product without a premium.
    pub fn rewards(&self) -> &[CashShopItem] {
        if self.premiums.is_empty() {
            &[]
        } else {
            &self.items
        }
    }

    /// The items one order of the product delivers: for the order of the free piece `reward` that row
    /// alone; for the product's own order every row, but none for a premium, whose pieces have orders of
    /// their own. `None` when the product has no such free piece.
    pub fn delivered_items(&self, reward: Option<ItemId>) -> Option<&[CashShopItem]> {
        match reward {
            Some(item) => {
                let rows = self.rewards();
                let at = rows.iter().position(|given| given.item == item)?;
                rows.get(at..=at)
            }
            None if self.premiums.is_empty() => Some(&self.items),
            None => Some(&[]),
        }
    }

    /// Its first picture.
    pub fn first_image(&self) -> Option<&str> {
        self.images.first().map(String::as_str)
    }
}

/// Every product by number.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CashShopTable {
    products: BTreeMap<CashShopProductId, CashShopProduct>,
}

impl CashShopTable {
    /// The table of `products`; a later product of a number replaces an earlier one.
    pub fn new(products: impl IntoIterator<Item = CashShopProduct>) -> Self {
        Self {
            products: products.into_iter().map(|p| (p.id, p)).collect(),
        }
    }

    /// The product `id`.
    pub fn get(&self, id: CashShopProductId) -> Option<&CashShopProduct> {
        self.products.get(&id)
    }

    /// Every product in the shop's full-list order (`sort_order`, then the number).
    pub fn in_list_order(&self) -> Vec<&CashShopProduct> {
        let mut all: Vec<&CashShopProduct> = self.products.values().collect();
        all.sort_by_key(|p| (p.sort_order, p.id));
        all
    }

    /// The products the page `category` lists, in the page's order.
    pub fn of_category(&self, category: CashShopCategory) -> Vec<&CashShopProduct> {
        let mut listed: Vec<(i32, &CashShopProduct)> = self
            .products
            .values()
            .filter_map(|p| {
                p.categories
                    .iter()
                    .find(|(c, _)| *c == category)
                    .map(|(_, place)| (*place, p))
            })
            .collect();
        listed.sort_by_key(|(place, p)| (*place, p.id));
        listed.into_iter().map(|(_, p)| p).collect()
    }

    /// The picture of a product that gives `item` and nothing else, the first in number.
    pub fn image_of_item(&self, item: ItemId) -> Option<&str> {
        self.products
            .values()
            .filter(|p| p.premiums.is_empty())
            .filter(|p| matches!(p.items.as_slice(), [only] if only.item == item))
            .find_map(CashShopProduct::first_image)
    }

    /// Number of products.
    pub fn len(&self) -> usize {
        self.products.len()
    }

    /// Whether no product is loaded.
    pub fn is_empty(&self) -> bool {
        self.products.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn product(
        id: i32,
        sort_order: i32,
        categories: Vec<(CashShopCategory, i32)>,
    ) -> CashShopProduct {
        CashShopProduct {
            id: CashShopProductId(id),
            name: format!("p{id}"),
            description: String::new(),
            price: 10,
            currency: CashShopCurrency::RiseCash,
            old_price: None,
            stock: None,
            limits: CashShopLimits::default(),
            is_on_sale: true,
            is_giftable: true,
            sort_order,
            categories,
            images: vec![format!("{id}.png")],
            items: Vec::new(),
            premiums: Vec::new(),
        }
    }

    #[test]
    fn the_full_list_follows_sort_order_and_a_page_its_own_places() {
        let table = CashShopTable::new([
            product(3, 0, vec![(CashShopCategory::Pets, 1)]),
            product(1, 2, vec![(CashShopCategory::Pets, 0)]),
            product(2, 1, vec![(CashShopCategory::Mounts, 0)]),
        ]);
        assert_eq!(table.len(), 3);
        let ids = |list: Vec<&CashShopProduct>| list.iter().map(|p| p.id.0).collect::<Vec<_>>();
        assert_eq!(ids(table.in_list_order()), [3, 2, 1]);
        assert_eq!(ids(table.of_category(CashShopCategory::Pets)), [1, 3]);
        assert_eq!(
            ids(table.of_category(CashShopCategory::Costumes)),
            Vec::<i32>::new()
        );
        let one = table.get(CashShopProductId(1));
        assert!(one.is_some_and(|p| p.is_in(CashShopCategory::Pets)));
        assert_eq!(one.and_then(CashShopProduct::first_image), Some("1.png"));
        assert!(table.get(CashShopProductId(9)).is_none());
    }

    /// K256 (3): the order of a premium delivers none of its rows, each row has an order of its own; a
    /// product without a premium is one order.
    #[test]
    fn only_a_premium_is_delivered_piece_by_piece() {
        let given = |item: i32| CashShopItem {
            item: ItemId(item),
            count: 1,
            use_count: None,
            duration_hours: None,
            bound_hours: 0,
            is_tradable: true,
            is_sellable: true,
            is_bankable: true,
        };
        let mut costume = product(1, 0, Vec::new());
        costume.items = vec![given(7), given(8)];
        let mut premium = costume.clone();
        premium.id = CashShopProductId(2);
        premium.premiums = vec![CashShopPremium {
            kind: PremiumKind(4),
            hours: 720,
        }];
        assert!(costume.rewards().is_empty());
        assert_eq!(costume.delivered_items(None), Some(&costume.items[..]));
        assert_eq!(costume.delivered_items(Some(ItemId(7))), None);
        assert_eq!(premium.rewards(), premium.items);
        assert_eq!(premium.delivered_items(None), Some(&[][..]));
        assert_eq!(
            premium.delivered_items(Some(ItemId(8))),
            Some(&[given(8)][..])
        );
        assert_eq!(premium.delivered_items(Some(ItemId(9))), None);
        // The picture of a piece is that of the product that sells it alone.
        let mut single = product(3, 0, Vec::new());
        single.items = vec![given(8)];
        let table = CashShopTable::new([costume, premium, single]);
        assert_eq!(table.image_of_item(ItemId(8)), Some("3.png"));
        assert_eq!(table.image_of_item(ItemId(7)), None);
    }
}

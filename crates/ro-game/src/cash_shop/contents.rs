//! What a waiting order gives, as it was sold (Phase 8 Task 12, G-P4-182): the lines the purchase copied
//! into `game.cash_shop_order_item`, so that a product changed later does not change a paid order.
//!
//! The tick reads no database. The shop's page reads the lines with the orders box and hands them to the
//! game inside `HASH` of `ServerSendWebShop(ID, HASH, SECRET)`, whose fields are ours to define; `SECRET`
//! covers the whole text ([`super::token`]), so the client can carry it but not change it.
//!
//! The text: the product number, for a free piece of a premium (K256 (3)) with `/<item>` behind it, then
//! `;i<item>,<count>,<uses>,<hours>,<bound>,<limits>` for each item and `;p<kind>,<hours>` for each premium,
//! `-` for "none". `<bound>` is the item's `bound_hours` (0: not bound) and `<limits>` three digits, `1` for
//! yes: whether it may be traded, sold and banked (K374 (2)); a combination the table refuses is refused.
//! The number alone stands for an order without stored lines: it gives what the product gives now, for a
//! free piece that piece alone ([`OrderContents::of_order`]).
//!
//! **Each order its own lines.** The order of a premium gives its premiums, the order of each of its free
//! pieces that item: never the whole product, else five orders of one premium would give its items five
//! times.

use std::fmt::Write as _;

use ro_content::{CashShopItem, CashShopPremium, CashShopProduct, CashShopProductId, PremiumKind};
use ro_util::ItemId;

/// The longest text that is read; a product of a dozen lines has under 400 characters (guessed).
const MAX_CHARS: usize = 2_048;

/// The items and premiums of one order.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OrderContents {
    /// The items.
    pub items: Vec<CashShopItem>,
    /// The premiums.
    pub premiums: Vec<CashShopPremium>,
}

impl OrderContents {
    /// What `product` gives now.
    pub fn of(product: &CashShopProduct) -> Self {
        Self {
            items: product.items.clone(),
            premiums: product.premiums.clone(),
        }
    }

    /// What one order of `product` gives now: for the free piece `reward` that item alone, for the
    /// product's own order its premiums and, without a premium, its items ([`CashShopProduct::delivered_items`]).
    /// `None` when the product has no such free piece.
    pub fn of_order(product: &CashShopProduct, reward: Option<ItemId>) -> Option<Self> {
        Some(Self {
            items: product.delivered_items(reward)?.to_vec(),
            premiums: if reward.is_none() {
                product.premiums.clone()
            } else {
                Vec::new()
            },
        })
    }

    /// The contents of the stored `lines`; `None` for none, or for a line whose numbers no order can
    /// have (the table's checks refuse them).
    pub fn of_lines(lines: &[ro_db::ShopOrderLine]) -> Option<Self> {
        let mut contents = Self::default();
        for line in lines {
            match *line {
                ro_db::ShopOrderLine::Item {
                    item_id,
                    count,
                    uses,
                    hours,
                    bound_hours,
                    is_tradable,
                    is_sellable,
                    is_bankable,
                } => contents.items.push(sold_item(
                    ItemId(item_id),
                    u32::try_from(count).ok()?,
                    uses,
                    hours.map(u32::try_from).transpose().ok()?,
                    Rules {
                        bound_hours: u32::try_from(bound_hours).ok()?,
                        is_tradable,
                        is_sellable,
                        is_bankable,
                    },
                )?),
                ro_db::ShopOrderLine::Premium { kind, hours } => {
                    contents.premiums.push(CashShopPremium {
                        kind: PremiumKind(u8::try_from(kind).ok()?),
                        hours: u32::try_from(hours).ok()?,
                    });
                }
            }
        }
        (!lines.is_empty()).then_some(contents)
    }

    /// The `HASH` of an order of `product` (of its free piece `reward`) with these contents.
    pub fn hash(&self, product: CashShopProductId, reward: Option<ItemId>) -> String {
        let or_none = |number: Option<i64>| number.map_or("-".to_owned(), |n| n.to_string());
        let mut text = plain_hash(product, reward);
        for item in &self.items {
            // Writing into a String cannot fail.
            let _ = write!(
                text,
                ";i{},{},{},{},{},{}{}{}",
                item.item.0,
                item.count,
                or_none(item.use_count.map(i64::from)),
                or_none(item.duration_hours.map(i64::from)),
                item.bound_hours,
                u8::from(item.is_tradable),
                u8::from(item.is_sellable),
                u8::from(item.is_bankable),
            );
        }
        for premium in &self.premiums {
            let _ = write!(text, ";p{},{}", premium.kind.0, premium.hours);
        }
        text
    }

    /// The product, the free piece and the contents of a `HASH`; no contents for the product number
    /// alone. `None` for any other text.
    pub fn read(hash: &str) -> Option<(CashShopProductId, Option<ItemId>, Option<Self>)> {
        if hash.len() > MAX_CHARS {
            return None;
        }
        let mut parts = hash.split(';');
        let first = parts.next()?;
        let (product, reward) = match first.split_once('/') {
            Some((product, item)) => (product, Some(ItemId(read_number(item)?))),
            None => (first, None),
        };
        let product = read_number::<i32>(product)?;
        let mut contents = Self::default();
        let mut is_plain = true;
        for part in parts {
            is_plain = false;
            if let Some(item) = part.strip_prefix('i') {
                contents.items.push(read_item(item)?);
            } else {
                contents
                    .premiums
                    .push(read_premium(part.strip_prefix('p')?)?);
            }
        }
        Some((
            CashShopProductId(product),
            reward,
            (!is_plain).then_some(contents),
        ))
    }
}

/// The `HASH` of an order without stored lines: the product number, a free piece's item behind a `/`.
pub fn plain_hash(product: CashShopProductId, reward: Option<ItemId>) -> String {
    match reward {
        Some(item) => format!("{}/{}", product.0, item.0),
        None => product.0.to_string(),
    }
}

/// How a delivered piece is bound and what it may do (K249, K252, K255), as the order was sold (K374 (2)).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Rules {
    bound_hours: u32,
    is_tradable: bool,
    is_sellable: bool,
    is_bankable: bool,
}

impl Rules {
    /// Only what a flag of the client can say: the check of `game.cash_shop_order_item` and of the product's
    /// table (`cash_shop_order_item_limits_check`).
    fn fit(self) -> bool {
        (self.is_sellable || (!self.is_tradable && self.bound_hours == 0))
            && (self.is_bankable || !self.is_sellable)
    }
}

/// An item as an order keeps it: how many, its uses, its hours and its rules, never the product's rules at the
/// delivery (K374 (2)). `None` for rules no order can have.
fn sold_item(
    item: ItemId,
    count: u32,
    use_count: Option<i32>,
    duration_hours: Option<u32>,
    rules: Rules,
) -> Option<CashShopItem> {
    rules.fit().then_some(CashShopItem {
        item,
        count,
        use_count,
        duration_hours,
        bound_hours: rules.bound_hours,
        is_tradable: rules.is_tradable,
        is_sellable: rules.is_sellable,
        is_bankable: rules.is_bankable,
    })
}

/// A number above 0, or `-` for none.
fn read_optional<T: std::str::FromStr + PartialOrd + From<u8>>(text: &str) -> Option<Option<T>> {
    if text == "-" {
        return Some(None);
    }
    read_number(text).map(Some)
}

/// A number above 0.
fn read_number<T: std::str::FromStr + PartialOrd + From<u8>>(text: &str) -> Option<T> {
    text.parse::<T>().ok().filter(|n| *n > T::from(0_u8))
}

fn read_item(text: &str) -> Option<CashShopItem> {
    let mut fields = text.split(',');
    let item = ItemId(read_number(fields.next()?)?);
    let count = read_number(fields.next()?)?;
    let use_count = read_optional(fields.next()?)?;
    let duration_hours = read_optional(fields.next()?)?;
    let bound_hours = read_hours(fields.next()?)?;
    let rules = read_limits(fields.next()?, bound_hours)?;
    if fields.next().is_some() {
        return None;
    }
    sold_item(item, count, use_count, duration_hours, rules)
}

/// Hours, 0 or more, in digits only.
fn read_hours(text: &str) -> Option<u32> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// Three digits, `1` yes and `0` no: traded, sold, banked.
fn read_limits(text: &str, bound_hours: u32) -> Option<Rules> {
    let yes = |b: u8| match b {
        b'1' => Some(true),
        b'0' => Some(false),
        _ => None,
    };
    let [traded, sold, banked] = <[u8; 3]>::try_from(text.as_bytes()).ok()?;
    Some(Rules {
        bound_hours,
        is_tradable: yes(traded)?,
        is_sellable: yes(sold)?,
        is_bankable: yes(banked)?,
    })
}

fn read_premium(text: &str) -> Option<CashShopPremium> {
    let (kind, hours) = text.split_once(',')?;
    Some(CashShopPremium {
        kind: PremiumKind(read_number(kind)?),
        hours: read_number(hours)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRODUCT: CashShopProductId = CashShopProductId(54);

    fn product_of(id: CashShopProductId) -> CashShopProduct {
        CashShopProduct {
            id,
            name: String::new(),
            description: String::new(),
            price: 10,
            currency: ro_protocol::enums::CashShopCurrency::RiseCash,
            old_price: None,
            stock: None,
            limits: ro_content::CashShopLimits::default(),
            is_on_sale: true,
            is_giftable: true,
            sort_order: 0,
            categories: Vec::new(),
            images: Vec::new(),
            items: Vec::new(),
            premiums: Vec::new(),
        }
    }

    /// Not bound, every limit open: the columns' defaults.
    const OPEN: Rules = Rules {
        bound_hours: 0,
        is_tradable: true,
        is_sellable: true,
        is_bankable: true,
    };

    #[test]
    fn the_contents_come_back_from_their_text() {
        let lines = [
            ro_db::ShopOrderLine::Item {
                item_id: 389_010,
                count: 3,
                uses: Some(30),
                hours: None,
                bound_hours: 168,
                is_tradable: false,
                is_sellable: true,
                is_bankable: true,
            },
            ro_db::ShopOrderLine::Item {
                item_id: 700,
                count: 1,
                uses: None,
                hours: Some(720),
                bound_hours: 0,
                is_tradable: false,
                is_sellable: false,
                is_bankable: false,
            },
            ro_db::ShopOrderLine::Premium { kind: 4, hours: 24 },
        ];
        let contents = OrderContents::of_lines(&lines).unwrap();
        // K374 (2): the rules of each line are the order's own.
        let rules: Vec<(u32, bool, bool, bool)> = contents
            .items
            .iter()
            .map(|i| (i.bound_hours, i.is_tradable, i.is_sellable, i.is_bankable))
            .collect();
        assert_eq!(rules, [(168, false, true, true), (0, false, false, false)]);
        let text = contents.hash(PRODUCT, None);
        assert_eq!(text, "54;i389010,3,30,-,168,011;i700,1,-,720,0,000;p4,24");
        assert_eq!(
            OrderContents::read(&text),
            Some((PRODUCT, None, Some(contents)))
        );
        assert_eq!(OrderContents::read("54"), Some((PRODUCT, None, None)));
        let piece = OrderContents::of_lines(&lines[1..2]).unwrap();
        let text = piece.hash(PRODUCT, Some(ItemId(700)));
        assert_eq!(text, "54/700;i700,1,-,720,0,000");
        assert_eq!(
            OrderContents::read(&text),
            Some((PRODUCT, Some(ItemId(700)), Some(piece)))
        );
        assert_eq!(
            OrderContents::read("54/700"),
            Some((PRODUCT, Some(ItemId(700)), None))
        );
        assert_eq!(OrderContents::of_lines(&[]), None);
    }

    /// A stored line with rules no order can have (the table's checks refuse them) gives no contents.
    #[test]
    fn a_line_with_rules_no_order_can_have_is_refused() {
        let line = |bound_hours: i32, is_tradable: bool, is_sellable: bool, is_bankable: bool| {
            [ro_db::ShopOrderLine::Item {
                item_id: 700,
                count: 1,
                uses: None,
                hours: None,
                bound_hours,
                is_tradable,
                is_sellable,
                is_bankable,
            }]
        };
        // Vacuum guard: the same line with rules that fit is read.
        assert!(OrderContents::of_lines(&line(168, false, true, true)).is_some());
        for bad in [
            line(-1, true, true, true),
            line(168, false, false, false),
            line(0, true, false, false),
            line(0, true, true, false),
        ] {
            assert_eq!(OrderContents::of_lines(&bad), None, "{bad:?}");
        }
    }

    #[test]
    fn any_other_text_is_refused() {
        for bad in [
            "",
            "x",
            "0",
            "-54",
            "54;",
            "54;q1",
            "54;i1,1,-",
            // The text before K374 (2): an item without its rules.
            "54;i1,1,-,-",
            "54;i1,1,-,-,0",
            "54;i1,1,-,-,0,111,1",
            "54;i1,0,-,-,0,111",
            "54;i1,1,0,-,0,111",
            "54;i1,1,-,-,-1,111",
            "54;i1,1,-,-,+1,111",
            "54;i1,1,-,-,,111",
            "54;i1,1,-,-,-,111",
            "54;i1,1,-,-,0,11",
            "54;i1,1,-,-,0,1111",
            "54;i1,1,-,-,0,112",
            // Rules the table refuses: never sold but bound or tradable, sold but not banked.
            "54;i1,1,-,-,168,001",
            "54;i1,1,-,-,0,100",
            "54;i1,1,-,-,0,110",
            "54;p4",
            "54;p4,0",
            "54;p256,1",
            "54;p4,1,1",
            "54/",
            "54/0",
            "/7;i7,1,-,-,0,111",
            "54/7/7",
        ] {
            assert_eq!(OrderContents::read(bad), None, "{bad}");
        }
        let long = format!("54{}", ";p4,1".repeat(MAX_CHARS));
        assert_eq!(OrderContents::read(&long), None);
    }

    /// The join of Phase 4 batch 4-B and Phase 8 Task 12: an order without stored lines of a premium with
    /// four free pieces gives the premium alone, each piece's order its item alone; all five together give
    /// every item once.
    #[test]
    fn each_order_of_a_premium_gives_its_own_part_only() {
        let item = |id: i32| sold_item(ItemId(id), 1, None, None, OPEN).unwrap();
        let premium = CashShopPremium {
            kind: PremiumKind(4),
            hours: 720,
        };
        let product = CashShopProduct {
            items: (1..=4).map(item).collect(),
            premiums: vec![premium],
            ..product_of(PRODUCT)
        };
        assert_eq!(product.rewards().len(), 4, "vacuum guard");
        let own = OrderContents::of_order(&product, None).unwrap();
        assert_eq!(
            (own.items.len(), own.premiums.as_slice()),
            (0, &[premium][..])
        );
        let mut given: Vec<i32> = Vec::new();
        for piece in product.rewards() {
            let sold = OrderContents::of_order(&product, Some(piece.item)).unwrap();
            assert!(sold.premiums.is_empty());
            given.extend(sold.items.iter().map(|i| i.item.0));
        }
        assert_eq!(given, [1, 2, 3, 4]);
        assert_eq!(OrderContents::of_order(&product, Some(ItemId(5))), None);
        // A product without a premium gives every item in its one order.
        let plain = CashShopProduct {
            premiums: Vec::new(),
            ..product
        };
        assert_eq!(
            OrderContents::of_order(&plain, None).unwrap().items.len(),
            4
        );
    }
}

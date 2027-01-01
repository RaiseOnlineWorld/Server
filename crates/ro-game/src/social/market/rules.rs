//! The numbers of the market and which goods may be sold in it: pure rules.
//!
//! **Tax**: 3 % in the marketplace (PN 9.5.0), 2 % at a hired merchant: the rate the official
//! server replicates for every setup window but the marketplace's (`GameShopTax` 2.0 beside `GameAHTax` 3.0,
//! recording of 2026-12-22, build 2026-12-17). It comes out of the seller's proceeds, rounded up for every
//! purchase of its own (`guessed`).
//! Because each part rounds up, a purchase in parts never pays less tax than the whole, and the buyer
//! always pays the listed price.
//!
//! **A king's title may waive it** (K412 (8); official king guide F 18550): a seller whose title grants
//! `FreeAhTax` pays none in the marketplace, one whose title grants `FreeMerchantTax` none at a hired merchant
//! ([`MarketRules::seller_percent`]). Content 1005 gives both to the Trader (title 13); `FreeAllTax` counts as both
//! ([`ro_content::KingTitle::grants`]). The seller is who gets the price: the owner of a listing of goods, the giver of
//! goods to a buy order. A waived sale has a tax of 0, so the castle owner's share of it is nothing.

use ro_content::{CountKey, GoldKey, KingTitle, MechanicSettings, PercentKey};
use ro_protocol::enums::{EExternalBonusTypes, ItemFlag};
use ro_util::ZoneId;

use crate::item::ItemInstance;
use crate::trade::may_not_be_traded;

/// The parts of a whole.
const PERCENT: i64 = 100;

/// The numbers of the market.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MarketRules {
    /// What the seller does not get in the marketplace, in percent of the price: 3 (PN 9.5.0;
    /// `GameAHTax`).
    pub tax_percent: u32,
    /// The same at a hired merchant: 2 (`GameShopTax`).
    pub merchant_tax_percent: u32,
    /// The hired-merchant tax a room's server replicates as `GameShopTax`: 3 (the official room servers of Land of
    /// Despair and of the Snowball War; `MarketRoomMerchantTaxPercent`). Only the window shows it: a room has no
    /// hired merchant.
    pub room_merchant_tax_percent: u32,
    /// The most gold the open orders of one kind of a character ask for together: 2,100,000,000 (client
    /// text C9).
    pub total_max: i64,
    /// The level from which a player may offer goods in the marketplace: 40 (PN 3.1.1).
    pub seller_level_min: i32,
    /// How long an order stands, in hours: 24 (PN 4.3.0).
    pub order_hours: i64,
    /// The same with the Craft premium or a Complete one: 48 (the official shop).
    pub long_order_hours: i64,
    /// The zone where the marketplace buys and sells: Dorion, 7000 (F 31075).
    pub zone: ZoneId,
    /// The channel of that zone without a marketplace: 10 (F 31075); 0 for none.
    pub closed_channel: u16,
    /// The most open sales by premium.
    pub sales: OrderLimits,
    /// The most open buy orders by premium.
    pub buys: OrderLimits,
}

/// The most open orders of one kind a player may have, by its premium (K351: each a mechanic setting).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OrderLimits {
    /// Without a premium.
    pub none: usize,
    /// With Elite.
    pub elite: usize,
    /// With Royal.
    pub royal: usize,
    /// With Farm, XP or Battle.
    pub farm: usize,
    /// With Craft.
    pub craft: usize,
    /// With a Complete premium (Farm, XP and Battle at once).
    pub complete: usize,
}

impl Default for MarketRules {
    fn default() -> Self {
        Self {
            tax_percent: 3,
            merchant_tax_percent: 2,
            room_merchant_tax_percent: 3,
            total_max: 2_100_000_000,
            seller_level_min: 40,
            order_hours: 24,
            long_order_hours: 48,
            zone: ZoneId(7000),
            closed_channel: 10,
            // Without a premium 8 (`guessed`), Royal 12 (`guessed`), Complete 15 (the shop).
            sales: OrderLimits {
                none: 8,
                elite: 8,
                royal: 12,
                farm: 16,
                craft: 20,
                complete: 15,
            },
            // Without a premium none, Royal 12 and Complete 15 (`guessed`); Elite none (F 31075).
            buys: OrderLimits {
                none: 0,
                elite: 0,
                royal: 12,
                farm: 16,
                craft: 16,
                complete: 15,
            },
        }
    }
}

impl MarketRules {
    /// The rules read from `mechanics` (K351: `content.mechanic_setting`, migration `content/0900`). The
    /// loader's ranges keep every value inside its field; one that still does not fit keeps the default.
    pub fn from_mechanics(mechanics: &MechanicSettings) -> Self {
        let default = Self::default();
        let count = |key| mechanics.count(key);
        let limit = |key, or: usize| usize::try_from(count(key)).unwrap_or(or);
        let limits = |keys: [CountKey; 6], or: OrderLimits| OrderLimits {
            none: limit(keys[0], or.none),
            elite: limit(keys[1], or.elite),
            royal: limit(keys[2], or.royal),
            farm: limit(keys[3], or.farm),
            craft: limit(keys[4], or.craft),
            complete: limit(keys[5], or.complete),
        };
        Self {
            tax_percent: mechanics.percent(PercentKey::MarketTaxPercent),
            merchant_tax_percent: mechanics.percent(PercentKey::MarketMerchantTaxPercent),
            room_merchant_tax_percent: mechanics.percent(PercentKey::MarketRoomMerchantTaxPercent),
            total_max: mechanics.gold(GoldKey::MarketTotalMax).0,
            seller_level_min: i32::try_from(count(CountKey::MarketSellerLevelMin))
                .unwrap_or(default.seller_level_min),
            order_hours: count(CountKey::MarketOrderHours),
            long_order_hours: count(CountKey::MarketOrderLongHours),
            zone: i32::try_from(count(CountKey::MarketZone)).map_or(default.zone, ZoneId),
            closed_channel: u16::try_from(count(CountKey::MarketClosedChannel))
                .unwrap_or(default.closed_channel),
            sales: limits(
                [
                    CountKey::MarketSalesLimitNone,
                    CountKey::MarketSalesLimitElite,
                    CountKey::MarketSalesLimitRoyal,
                    CountKey::MarketSalesLimitFarm,
                    CountKey::MarketSalesLimitCraft,
                    CountKey::MarketSalesLimitComplete,
                ],
                default.sales,
            ),
            buys: limits(
                [
                    CountKey::MarketBuyLimitNone,
                    CountKey::MarketBuyLimitElite,
                    CountKey::MarketBuyLimitRoyal,
                    CountKey::MarketBuyLimitFarm,
                    CountKey::MarketBuyLimitCraft,
                    CountKey::MarketBuyLimitComplete,
                ],
                default.buys,
            ),
        }
    }

    /// Whether the marketplace buys and sells on `channel` of `zone`: its zone, not on its closed channel.
    pub fn trades_here(&self, zone: ZoneId, channel: u16) -> bool {
        zone == self.zone && channel != self.closed_channel
    }

    /// The rate for a line of a merchant (`in_stall`) or an order of the marketplace.
    pub fn percent(&self, in_stall: bool) -> u32 {
        if in_stall {
            self.merchant_tax_percent
        } else {
            self.tax_percent
        }
    }

    /// The rate a seller holding the king's title `title` pays for a line of a merchant (`in_stall`) or an order of
    /// the marketplace: 0 when the title grants the privilege of that place ([`tax_waiver`]), else [`Self::percent`].
    pub fn seller_percent(&self, in_stall: bool, title: Option<&KingTitle>) -> u32 {
        if title.is_some_and(|title| title.grants(tax_waiver(in_stall))) {
            0
        } else {
            self.percent(in_stall)
        }
    }

    /// The tax of `percent` for a sale of `total` gold: rounded up, never more than the total. `None` for a total no
    /// sale has.
    pub fn tax(total: i64, percent: u32) -> Option<i64> {
        let product = total
            .checked_mul(i64::from(percent))
            .filter(|product| *product >= 0)?;
        let whole = product / PERCENT;
        let up = i64::from(product % PERCENT > 0);
        Some(whole.checked_add(up)?.min(total))
    }

    /// Price times pieces, both above 0 and the product inside the limit.
    pub fn total(&self, unit_price: i64, pieces: i32) -> Option<i64> {
        if unit_price <= 0 || pieces <= 0 {
            return None;
        }
        unit_price
            .checked_mul(i64::from(pieces))
            .filter(|total| *total <= self.total_max)
    }
}

/// The privilege of a king's title that spares a seller the tax of a line of a merchant (`in_stall`,
/// `FreeMerchantTax`) or of an order of the marketplace (`FreeAhTax`).
pub fn tax_waiver(in_stall: bool) -> EExternalBonusTypes {
    if in_stall {
        EExternalBonusTypes::FreeMerchantTax
    } else {
        EExternalBonusTypes::FreeAhTax
    }
}

/// Whether `item` may not be sold to another player at a stall or in the marketplace: everything that may
/// not be traded (bound, protected, timed, rented, of the test shop: K59, K193, K195), and what its flag
/// keeps from merchants alone.
pub fn may_not_be_sold(item: &ItemInstance) -> bool {
    may_not_be_traded(item).is_some() || item.flag == ItemFlag::ItemFlagNotMerchant
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test code")]
mod tests {
    use super::*;
    use ro_util::{ItemId, ItemSerial};

    fn tax(total: i64) -> Option<i64> {
        MarketRules::tax(total, 3)
    }

    /// The numbers a player wrote down (F 21245).
    #[test]
    fn sale_of_38850000_pays_37684500() {
        assert_eq!(38_850_000 - tax(38_850_000).unwrap(), 37_684_500);
    }

    #[test]
    fn the_tax_rounds_up_and_never_passes_the_price() {
        for (total, taken) in [(0, 0), (1, 1), (33, 1), (34, 2), (100, 3), (101, 4)] {
            assert_eq!(tax(total), Some(taken), "{total}");
        }
        assert_eq!(tax(2_100_000_000), Some(63_000_000));
        assert_eq!(tax(i64::MAX), None);
        assert_eq!(tax(-100), None);
        assert_eq!(MarketRules::tax(10, 250), Some(10));
        assert_eq!(MarketRules::tax(10, 0), Some(0));
        // The two rates of the recording of 2026-12-22.
        let rules = MarketRules::default();
        assert_eq!((rules.percent(false), rules.percent(true)), (3, 2));
    }

    /// Nobody pays less by splitting: every way to cut a purchase in two.
    #[test]
    fn a_purchase_in_parts_never_pays_less_tax() {
        let mut dearer = 0;
        for price in [1, 7, 33, 34, 100, 999] {
            for pieces in 2..=60 {
                let whole = tax(price * pieces).unwrap();
                for first in 1..pieces {
                    let parts =
                        tax(price * first).unwrap() + tax(price * (pieces - first)).unwrap();
                    assert!(parts >= whole, "{price} x {first} of {pieces}");
                    dearer += i32::from(parts > whole);
                }
            }
        }
        assert!(dearer > 0, "vacuum guard: rounding was met");
    }

    /// K412 (8): the Trader (both privileges, as content 1005 seeds it) and a title with `FreeAllTax` pay nothing in
    /// either place; a title with one privilege pays in the other place; a title without one, or none, pays as before.
    #[test]
    fn a_title_waives_the_tax_of_the_place_it_names() {
        use EExternalBonusTypes as Kind;
        use ro_content::king_title::KingTitleRow;
        use ro_content::{KingTitleId, KingTitleTable, TitleBonus};
        const TRADER: i16 = 13;
        const ALL: i16 = 3;
        const AUCTION: i16 = 5;
        const PLAIN: i16 = 2;
        let row = |title| KingTitleRow {
            title,
            name: format!("Title {title}"),
            required_class: None,
            required_gender: None,
        };
        let privilege = |title, kind| {
            let bonus = TitleBonus {
                kind,
                value: 1,
                is_percent: false,
            };
            (title, bonus)
        };
        let table = KingTitleTable::new(
            [TRADER, ALL, AUCTION, PLAIN].map(row),
            [
                privilege(TRADER, Kind::FreeAhTax),
                privilege(TRADER, Kind::FreeMerchantTax),
                privilege(ALL, Kind::FreeAllTax),
                privilege(AUCTION, Kind::FreeAhTax),
            ],
            [],
        )
        .unwrap();
        let title = |number| KingTitleId::from_stored(number).and_then(|id| table.title(id));
        let rules = MarketRules::default();
        let rates = |held| [false, true].map(|in_stall| rules.seller_percent(in_stall, held));
        assert_eq!(
            rates(None),
            [3, 2],
            "vacuum guard: no title pays both rates"
        );
        assert_eq!(rates(title(TRADER)), [0, 0]);
        assert_eq!(rates(title(ALL)), [0, 0]);
        assert_eq!(rates(title(AUCTION)), [0, 2]);
        assert_eq!(rates(title(PLAIN)), [3, 2]);
        assert_eq!(
            [false, true].map(tax_waiver),
            [Kind::FreeAhTax, Kind::FreeMerchantTax]
        );
    }

    #[test]
    fn a_total_is_above_zero_and_inside_the_limit() {
        for (price, pieces, total) in [
            (0, 1, None),
            (-5, 1, None),
            (5, 0, None),
            (5, -1, None),
            (1, 1, Some(1)),
            (2_100_000_000, 1, Some(2_100_000_000)),
            (2_100_000_001, 1, None),
            (1_050_000_001, 2, None),
            (i64::MAX, 2, None),
            (i64::MAX, i32::MAX, None),
        ] {
            assert_eq!(
                MarketRules::default().total(price, pieces),
                total,
                "{price} x {pieces}"
            );
        }
    }

    #[test]
    fn what_no_merchant_may_sell() {
        let plain = ItemInstance::plain(ItemSerial(1), ItemId(389_010_000), 5, 0);
        assert!(!may_not_be_sold(&plain));
        for flag in [
            ItemFlag::ItemFlagBound,
            ItemFlag::ItemFlagSoulbound,
            ItemFlag::ItemFlagNotTrade,
            ItemFlag::ItemFlagNotMerchant,
            ItemFlag::ItemFlagNotTrademerchant,
            ItemFlag::ItemFlagRented,
            ItemFlag::ItemFlagSealedNone,
            ItemFlag::ItemFlagSealedNotMerchant,
        ] {
            assert!(may_not_be_sold(&ItemInstance { flag, ..plain }), "{flag:?}");
        }
        assert!(may_not_be_sold(&ItemInstance {
            is_test_shop_item: true,
            ..plain
        }));
        assert!(may_not_be_sold(&ItemInstance {
            expires_at: Some(jiff::Timestamp::UNIX_EPOCH),
            ..plain
        }));
    }
}

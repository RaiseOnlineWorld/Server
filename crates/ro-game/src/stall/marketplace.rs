//! The marketplace as a player at its window uses it (Phase 6 Task 17; `docs/phase-6/re-market.md`): who may
//! do what and where, how many orders a premium allows, and the own orders as the window reads them. What an
//! order is and what becomes of it is the market's ([`crate::social::market`]); the instance asks it
//! (`instance::market_desk`), and the lists of everybody's orders go over the auction socket.
//!
//! **Where.** Buying, and giving goods to a buy order, work in Dorion alone and there on every channel but
//! the closed one ([`MarketRules::trades_here`]; both are settings, K351). Making orders needs a place for their figure, as a stall does. Reading works
//! everywhere (`guessed`).
//!
//! **One kind at a time.** The client's window makes orders only while none is open ("First, you need to get
//! the products from the My Orders section."), so the list of own orders is all of one kind.

use ro_content::{ItemTable, PremiumKind};
use ro_db::market::{ListingId, ListingKind};
use ro_protocol::FString;
use ro_protocol::enums::{EAuctionHouseErrorCode as Code, EPazarOpType, EPremiumType};
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::structs::{InventorySlotInfo, PazarAIinfo, PazarSlotInfo, Transform};
use ro_protocol::ue::{Quat, Vector};
use ro_util::{CharacterId, ItemId};

use jiff::SignedDuration;

use super::merchant::shown_line;
use super::price_of;
use super::wire::{StallCall, listed_info};
use crate::item::{Container, Inventory, ItemInstance};
use crate::player::PlayerError;
use crate::premium::Premiums;
use crate::server_zone::ServerZone;
use crate::social::market::{
    MarketRules, Merchant, MerchantKind, MerchantLine, OrderLimits, OrderTerms, Shelf,
    may_not_be_sold,
};

fn kind_of(premium: PremiumKind) -> Option<EPremiumType> {
    EPremiumType::try_from(premium.0).ok()
}

/// Whether the account has a Complete premium: Farm, XP and Battle at once (`docs/phase-4/re-premium.md`,
/// live reading of 2026-12-21).
fn is_complete(premiums: &Premiums, now_s: i64) -> bool {
    let parts = [
        EPremiumType::FarmPremium,
        EPremiumType::XpPremium,
        EPremiumType::BattlePremium,
    ];
    parts.into_iter().all(|part| {
        premiums.entries().iter().any(|entry| {
            premiums.works_here(entry)
                && !entry.has_ended(now_s)
                && kind_of(entry.kind) == Some(part)
        })
    })
}

/// Seconds of an hour.
const SECONDS_PER_HOUR: i64 = 3600;

impl MarketRules {
    /// The conditions of orders of `kind` a player with `premiums` makes at `now_s` (Unix seconds), by the
    /// limits and hours of the rules (K351: settings, today's values as their defaults). They hold for
    /// the order as long as it stands. A limit of 0: none may be made.
    ///
    /// | Premium | sales | buy orders |
    /// |---|---|---|
    /// | none | 8 (`guessed`) | none (`guessed`) |
    /// | Elite | 8 | none |
    /// | Royal | 12 | 12 (`guessed`) |
    /// | Farm, XP, Battle | 16 | 16 |
    /// | Craft | 20 | 16 |
    /// | Complete | 15 | 15 (`guessed`) |
    pub fn order_terms(&self, premiums: &Premiums, kind: ListingKind, now_s: i64) -> OrderTerms {
        let active = premiums
            .active()
            .filter(|active| !active.has_ended(now_s))
            .and_then(|active| kind_of(active.kind));
        let is_complete = is_complete(premiums, now_s);
        let pick = |limits: &OrderLimits| match active {
            Some(EPremiumType::CraftPremium) => limits.craft,
            Some(_) if is_complete => limits.complete,
            Some(
                EPremiumType::FarmPremium | EPremiumType::XpPremium | EPremiumType::BattlePremium,
            ) => limits.farm,
            Some(EPremiumType::RoyalPremium) => limits.royal,
            Some(EPremiumType::ElitePremium) => limits.elite,
            Some(EPremiumType::None) | None => limits.none,
        };
        let is_long = is_complete || active == Some(EPremiumType::CraftPremium);
        OrderTerms {
            open_limit: match kind {
                ListingKind::Sale => pick(&self.sales),
                ListingKind::BuyOrder => pick(&self.buys),
            },
            lasts: SignedDuration::from_secs(
                (if is_long {
                    self.long_order_hours
                } else {
                    self.order_hours
                })
                .saturating_mul(SECONDS_PER_HOUR),
            ),
        }
    }
}

/// The code of the order limit of the premium `active`.
pub fn limit_code(active: Option<PremiumKind>) -> Code {
    match active.and_then(kind_of) {
        Some(EPremiumType::ElitePremium) => Code::PremMaxItemsCountElite,
        Some(EPremiumType::RoyalPremium) => Code::PremMaxItemsCountRoyal,
        Some(EPremiumType::FarmPremium) => Code::PremMaxItemsCountFarm,
        Some(EPremiumType::XpPremium) => Code::PremMaxItemsCountXp,
        Some(EPremiumType::BattlePremium) => Code::PremMaxItemsCountBattle,
        Some(EPremiumType::CraftPremium) => Code::PremMaxItemsCountCraft,
        Some(EPremiumType::None) | None => Code::PremMaxItemsCountUnknown,
    }
}

/// What a player wants of an order somebody else has open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MarketDeal {
    /// It gives goods to a buy order; else it buys.
    pub gives: bool,
    /// Whose order it is, as the client was told.
    pub owner: CharacterId,
    /// The order.
    pub listing: ListingId,
    /// Pieces.
    pub count: i32,
    /// The price of one the client was shown; `None` when it sent none.
    pub price: Option<i64>,
}

impl MarketDeal {
    /// The deal of `AuctionHouse_Buy_Items` or `AuctionHouse_Give_Items`. The entry comes back as it was
    /// listed, and its serial number is the listing.
    pub fn read(
        gives: bool,
        owner: Option<i32>,
        count: Option<i32>,
        entry: Option<&PazarSlotInfo>,
    ) -> Self {
        Self {
            gives,
            owner: CharacterId(i64::from(owner.unwrap_or(0))),
            listing: ListingId(entry.map_or(0, |entry| entry.items.serial_num)),
            count: count.unwrap_or(0),
            price: entry.and_then(|entry| price_of(&entry.price)),
        }
    }
}

/// The stack of `inventory` a player gives `count` pieces of `item` from: the smallest that has them, so that
/// full stacks stay whole (`guessed`: the client names none). `None` when no single stack does.
pub fn stack_to_give(inventory: &Inventory, item: ItemId, count: u32) -> Option<ItemInstance> {
    inventory
        .entries(Container::Inventory)
        .filter(|entry| entry.item.item == item && entry.item.amount >= count)
        .filter(|entry| !inventory.is_locked(entry.at) && !may_not_be_sold(entry.item))
        .min_by_key(|entry| entry.item.amount)
        .map(|entry| *entry.item)
}

fn entries(lines: &[MerchantLine], items: &ItemTable, zone: ServerZone) -> Vec<PazarSlotInfo> {
    let record = |(index, line): (usize, &MerchantLine)| {
        let shown = shown_line(line, items)?;
        listed_info(index, &shown, line.listing?, zone)
            .inspect_err(|error| tracing::error!(%error, "own order not shown"))
            .ok()
    };
    lines.iter().enumerate().filter_map(record).collect()
}

/// A line of the window's lists.
#[derive(Debug, Clone, PartialEq)]
pub struct WindowLine {
    /// Gold for one piece.
    pub price: i64,
    /// The item with the pieces that are left; its serial number is the order's.
    pub items: InventorySlotInfo,
}

/// The lines of `merchant` for everybody who looks at the window. Those of a merchant have no number: they
/// are bought where it stands.
pub fn window_lines(merchant: &Merchant, items: &ItemTable, zone: ServerZone) -> Vec<WindowLine> {
    let is_ordered = merchant.key.kind == MerchantKind::Orders;
    let record = |(index, line): (usize, &MerchantLine)| {
        let number = line.listing.filter(|_| is_ordered);
        let shown = shown_line(line, items)?;
        let entry = listed_info(index, &shown, number.unwrap_or(ListingId(0)), zone)
            .inspect_err(|error| tracing::error!(%error, "line of the marketplace not shown"))
            .ok()?;
        Some(WindowLine {
            price: line.price,
            items: entry.items,
        })
    };
    merchant
        .lines
        .iter()
        .enumerate()
        .filter_map(record)
        .collect()
}

/// `ClientReceiveAuctionMyOrders`: the open orders of `owner`, which take the place of the list its window
/// shows; without orders an empty one.
///
/// # Errors
/// [`PlayerError::OutOfRange`] when a value does not fit its field.
pub fn own_orders(
    owner: CharacterId,
    name: &str,
    own: &Shelf,
    items: &ItemTable,
    zone: ServerZone,
) -> Result<StallCall, PlayerError> {
    let has_sales = own.orders(ListingKind::Sale).next().is_some();
    let has_orders = own.orders(ListingKind::BuyOrder).next().is_some();
    let (kind, shown_as) = if has_orders && !has_sales {
        (ListingKind::BuyOrder, EPazarOpType::BuyPazar)
    } else {
        (ListingKind::Sale, EPazarOpType::SellPazar)
    };
    let (at, yaw) = own.place.as_ref().map_or(([0.0; 3], 0.0), |place| {
        let at = place.position.as_dvec3().to_array();
        (at, f64::from(place.yaw))
    });
    let since = own.orders(kind).map(|row| row.listed_at.as_second()).min();
    // The turn about Z; the wire carries X, Y and Z of the quaternion whose W is not negative, so a half
    // angle past a quarter turn is sent as its negation (the same rotation).
    let (sin, cos) = (yaw.to_radians() / 2.0).sin_cos();
    let turn = if cos < 0.0 { -sin } else { sin };
    let vector = |[x, y, z]: [f64; 3]| Vector { x, y, z };
    let orders = PazarAIinfo {
        pazar_itemler: entries(&own.order_lines(kind), items, zone),
        owner_player_id: i32::try_from(owner.0)
            .map_err(|_| PlayerError::OutOfRange("OwnerPlayerID"))?,
        spawn_location: Transform {
            rotation: Quat {
                x: 0.0,
                y: 0.0,
                z: turn,
            },
            translation: vector(at),
            scale3_d: vector([1.0; 3]),
        },
        f_player_name: FString::new(name),
        unix_time: i32::try_from(since.unwrap_or(0))
            .map_err(|_| PlayerError::OutOfRange("UnixTime"))?,
    };
    Ok(StallCall::Orders(Box::new(
        pawn::ClientReceiveAuctionMyOrdersParams {
            my_orders: Some(orders),
            auction_house_type: Some(shown_as),
        },
    )))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic, reason = "test code")]
mod tests {
    use super::*;
    use jiff::Timestamp;
    use ro_db::AccountPremium;
    use ro_util::ZoneId;

    const NOW: i64 = 1_000_000;

    fn premiums(kinds: &[u8], active: u8) -> Premiums {
        let rows: Vec<AccountPremium> = kinds
            .iter()
            .map(|kind| AccountPremium {
                premium_type: i16::from(*kind),
                active_server: 0,
                expires_at: Timestamp::from_second(NOW + 60).unwrap(),
                is_active: *kind == active,
            })
            .collect();
        Premiums::from_stored(&rows, NOW, crate::server_number::ServerNumber::DEVELOPMENT)
    }

    #[test]
    fn limit_by_premium_kind() {
        let limits = |premiums: &Premiums| {
            let of = |kind| MarketRules::default().order_terms(premiums, kind, NOW);
            let (sale, order) = (of(ListingKind::Sale), of(ListingKind::BuyOrder));
            assert_eq!(sale.lasts, order.lasts);
            (sale.open_limit, order.open_limit, sale.lasts.as_hours())
        };
        assert_eq!(limits(&Premiums::default()), (8, 0, 24));
        for (kind, expected) in [
            // Elite may make no buy order.
            (1, (8, 0, 24)),
            (2, (12, 12, 24)),
            (3, (16, 16, 24)),
            (4, (16, 16, 24)),
            (5, (16, 16, 24)),
            (6, (20, 16, 48)),
        ] {
            assert_eq!(limits(&premiums(&[kind], kind)), expected, "{kind}");
        }
        for active in [3, 4, 5] {
            assert_eq!(limits(&premiums(&[3, 4, 5], active)), (15, 15, 48));
        }
        // Craft beside it is still Craft.
        assert_eq!(limits(&premiums(&[3, 4, 5, 6], 6)), (20, 16, 48));
        // An ended one is none, also before the pass that takes it away.
        let ended =
            MarketRules::default().order_terms(&premiums(&[6], 6), ListingKind::Sale, NOW + 60);
        assert_eq!((ended.open_limit, ended.lasts.as_hours()), (8, 24));
    }

    #[test]
    fn the_marketplace_is_in_dorion_and_not_on_channel_10() {
        let rules = MarketRules::default();
        let dorion = ZoneId(7000);
        assert!(rules.trades_here(dorion, 1) && rules.trades_here(dorion, 9));
        assert!(rules.trades_here(dorion, 11));
        assert!(!rules.trades_here(dorion, 10));
        assert!(!rules.trades_here(ZoneId(2000), 1));
    }

    #[test]
    fn a_request_without_an_entry_names_nothing() {
        let deal = MarketDeal::read(false, None, None, None);
        assert_eq!((deal.listing, deal.count), (ListingId(0), 0));
        assert_eq!(deal.price, None);
    }

    #[test]
    fn no_orders_are_told_as_an_empty_list() {
        let own = Shelf::default();
        let call = own_orders(
            CharacterId(7),
            "Seller",
            &own,
            &ItemTable::default(),
            ServerZone::default(),
        )
        .unwrap();
        let StallCall::Orders(told) = call else {
            panic!("another call: {call:?}");
        };
        let orders = told.my_orders.unwrap();
        assert!(orders.pazar_itemler.is_empty());
        assert_eq!((orders.owner_player_id, orders.unix_time), (7, 0));
        assert_eq!(told.auction_house_type, Some(EPazarOpType::SellPazar));
    }
}

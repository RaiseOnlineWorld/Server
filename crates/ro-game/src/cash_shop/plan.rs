//! The plans of the web shop's instance side (Phase 4 Task 28): the delivery of a waiting order
//! ([`plan_delivery`]) and a purchase paid with the character's Action Points or gold
//! ([`plan_purchase`]). Both are read-only; the instance starts what they return.

use jiff::{SignedDuration, Timestamp};
use ro_content::{CashShopProductId, Content, ItemDef, MagicId};
use ro_protocol::enums::{CashShopCurrency, ItemFlag};
use ro_protocol::facts;
use ro_util::{Gold, ItemId, ItemSerial};

use super::delivery::premiums_after;
use super::{
    Buyer, OrderContents, PurchaseRefusal, REASON, SECONDS_PER_HOUR, ShopDelivery, ShopPurchase,
    ShopWrite, check_buyer, check_deliverable, check_sale,
};
use crate::animal::{AnimalEntry, AnimalKind, skill_taken, summon_of};
use crate::item::bound::delivered_flag;
use crate::item::{
    Counterpart, Exchange, ItemTxn, NewItem, Receive, TxnAction, TxnError, TxnId, TxnLimits,
    TxnRequest, plan,
};
use crate::player::Player;

/// Seconds a mount or pet item's `Duration` lasts (T13's rule, `udp.animal.seconds_per_duration`).
const SECONDS_PER_ANIMAL_DURATION: i64 = facts::UDP_ANIMAL_SECONDS_PER_DURATION;

/// A waiting order the player sends into the game (the fields of `ServerSendWebShop` once its
/// token was checked).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WaitingOrder {
    /// `cash_shop_order_id`.
    pub order: i64,
    /// The product it names.
    pub product: CashShopProductId,
    /// A free piece of the premium `product` (K256 (3)): its item; `None` for the product itself.
    pub reward: Option<ItemId>,
}

impl WaitingOrder {
    /// `HASH` of the send: the product number, for a free piece with its item behind a `/`.
    pub fn hash(&self) -> String {
        super::contents::plain_hash(self.product, self.reward)
    }

    /// The order `order` whose `HASH` is `hash`; `None` for a text [`Self::hash`] does not write.
    pub fn parse(order: i64, hash: &str) -> Option<Self> {
        let number = |text: &str| text.parse::<i32>().ok().filter(|n| *n > 0);
        let (product, reward) = match hash.split_once('/') {
            Some((product, item)) => (product, Some(ItemId(number(item)?))),
            None => (hash, None),
        };
        Some(Self {
            order,
            product: CashShopProductId(number(product)?),
            reward,
        })
    }
}

/// `hours` after `now`.
fn after_hours(now: Timestamp, hours: i64) -> Result<Timestamp, PurchaseRefusal> {
    now.checked_add(SignedDuration::from_secs(
        hours.saturating_mul(SECONDS_PER_HOUR),
    ))
    .map_err(|_| PurchaseRefusal::BadProduct)
}

/// The end of a binding of `hours` from `now` on as the wire carries it (Unix seconds, `i32`); `None` for 0
/// hours: not bound (K249).
fn bound_until(now: Timestamp, hours: u32) -> Result<Option<i32>, PurchaseRefusal> {
    if hours == 0 {
        return Ok(None);
    }
    i64::from(hours)
        .checked_mul(SECONDS_PER_HOUR)
        .and_then(|seconds| now.as_second().checked_add(seconds))
        .and_then(|end| i32::try_from(end).ok())
        .map(Some)
        .ok_or(PurchaseRefusal::BadProduct)
}

/// The new items one product row gives: `count` pieces as one stack, or `count` single items of an
/// item that does not stack; `use_count` as the uses, `duration_hours` as the end, `bound_hours` as the
/// flag `BOUND` with the end of the binding. A mount or pet goes into the P list, which nothing leaves, so
/// its row's `bound_hours` mean nothing.
fn given_items(
    def: &ItemDef,
    given: &ro_content::CashShopItem,
    now: Timestamp,
) -> Result<Vec<NewItem>, PurchaseRefusal> {
    let duration = given.use_count.unwrap_or(def.item.duration);
    let expires_at = given
        .duration_hours
        .map(|hours| after_hours(now, i64::from(hours)))
        .transpose()?;
    // A piece that is never sold has no time after which it could be (the table's check says the same).
    let hours = if given.is_sellable {
        given.bound_hours
    } else {
        0
    };
    let bound = bound_until(now, hours)?;
    let one = |amount: u32| NewItem {
        expires_at,
        flag: delivered_flag(given, bound.is_some()),
        remaining_rental_time: bound.unwrap_or(0),
        ..NewItem::plain(def.item.item_id, amount, duration)
    };
    Ok(if def.is_stack() {
        vec![one(given.count)]
    } else {
        (0..given.count).map(|_| one(1)).collect()
    })
}

/// The seconds a mount or pet row's entry lasts and the skill it summons with, if the P list can take
/// it (T13's registration rules): a summon skill of the item, a mount row for a mount, one piece, an
/// end (the row's hours, else the item's `Duration`).
///
/// # Errors
/// [`PurchaseRefusal::BadProduct`].
pub(super) fn animal_row(
    def: &ItemDef,
    given: &ro_content::CashShopItem,
    content: &Content,
) -> Result<(MagicId, i64), PurchaseRefusal> {
    let summon = summon_of(def, &content.magic).ok_or(PurchaseRefusal::BadProduct)?;
    if summon.kind == AnimalKind::Mount && content.mounts.speed(def.item.item_id).is_none() {
        return Err(PurchaseRefusal::BadProduct);
    }
    if given.count != 1 {
        return Err(PurchaseRefusal::BadProduct);
    }
    let seconds = match given.duration_hours {
        Some(hours) => i64::from(hours).saturating_mul(SECONDS_PER_HOUR),
        None => i64::from(def.item.duration).saturating_mul(SECONDS_PER_ANIMAL_DURATION),
    };
    if seconds <= 0 {
        return Err(PurchaseRefusal::BadProduct);
    }
    Ok((summon.skill, seconds))
}

/// The P list entry a mount or pet row of a product gives `player` (K204 (4)): [`animal_row`], and
/// not one the character has.
fn animal_of(
    player: &Player,
    def: &ItemDef,
    given: &ro_content::CashShopItem,
    content: &Content,
    now: Timestamp,
    serial: Option<ItemSerial>,
) -> Result<AnimalEntry, PurchaseRefusal> {
    let (skill, seconds) = animal_row(def, given, content)?;
    if skill_taken(player, content, skill, now.as_second()) {
        return Err(PurchaseRefusal::AnimalOwned);
    }
    let expires_at = now
        .checked_add(SignedDuration::from_secs(seconds))
        .map_err(|_| PurchaseRefusal::BadProduct)?;
    Ok(AnimalEntry {
        serial: serial.ok_or(PurchaseRefusal::NotCommitted)?,
        item: def.item.item_id,
        expires_at: Some(expires_at),
        flag: ItemFlag::ItemFlagNone,
    })
}

/// Plans the delivery of `order` to `player` at `now`: the checks of a delivery, then one Exchange
/// that gives the items, registers a mount or pet into the P list (its identity `animal_serial`, a
/// serial the instance drew), marks the order delivered and writes the premiums
/// ([`ShopDelivery`]). A premium or an animal is an Exchange without items. The order of a premium gives
/// the premium only, the order of a free piece that piece only (K256 (3)).
///
/// It gives what the product gives now: for an order without stored lines ([`plan_sold`] otherwise).
///
/// # Errors
/// [`PurchaseRefusal`].
pub fn plan_delivery(
    player: &Player,
    order: WaitingOrder,
    content: &Content,
    gold_carry_cap: Gold,
    now: Timestamp,
    animal_serial: Option<ItemSerial>,
) -> Result<ItemTxn, PurchaseRefusal> {
    let product = content
        .cash_shop
        .get(order.product)
        .ok_or(PurchaseRefusal::UnknownProduct)?;
    let sold = OrderContents::of_order(product, order.reward).ok_or(PurchaseRefusal::BadProduct)?;
    plan_sold(
        player,
        order,
        &sold,
        content,
        gold_carry_cap,
        now,
        animal_serial,
    )
}

/// [`plan_delivery`] of an order that keeps what was `sold` (G-P4-182): how many, the uses, the hours and how
/// a piece is bound and limited, as the order was sold (K374 (2)), whatever the product's row says now. Who
/// may use the product is judged by the product as it is now.
///
/// # Errors
/// [`PurchaseRefusal`].
pub fn plan_sold(
    player: &Player,
    order: WaitingOrder,
    sold: &OrderContents,
    content: &Content,
    gold_carry_cap: Gold,
    now: Timestamp,
    animal_serial: Option<ItemSerial>,
) -> Result<ItemTxn, PurchaseRefusal> {
    if player.is_dead() || player.is_busy() {
        return Err(PurchaseRefusal::Busy);
    }
    let product = content
        .cash_shop
        .get(order.product)
        .ok_or(PurchaseRefusal::UnknownProduct)?;
    check_deliverable(sold, content)?;
    check_buyer(&Buyer::of(player), product)?;
    let mut receive = Vec::new();
    let mut animal = None;
    for given in &sold.items {
        let def = content
            .items
            .get(given.item)
            .ok_or(PurchaseRefusal::Txn(TxnError::UnknownItem(given.item)))?;
        if summon_of(def, &content.magic).is_some() {
            animal = Some(animal_of(player, def, given, content, now, animal_serial)?);
        } else {
            receive.extend(given_items(def, given, now)?.into_iter().map(Receive::New));
        }
    }
    let premiums = premiums_after(player, &sold.premiums, content, now)?;
    let counterpart = Counterpart::CashShop(product.id);
    let txn = if receive.is_empty() {
        ItemTxn::without_items(player.character, 0, REASON, counterpart)
    } else {
        plan(
            &player.inventory,
            player.gold,
            &content.items,
            &TxnLimits::for_player(player, gold_carry_cap),
            TxnRequest {
                id: TxnId::DRAFT,
                character: player.character,
                action: TxnAction::Exchange(Exchange {
                    receive,
                    give: Vec::new(),
                    gold_delta: 0,
                    reason: REASON,
                    counterpart,
                }),
            },
        )
        .map_err(PurchaseRefusal::of_txn)?
    };
    let txn = match animal {
        Some(entry) => txn.with_animal(entry),
        None => txn,
    };
    Ok(txn.with_shop_order(ShopWrite::Deliver(ShopDelivery {
        account: player.account,
        order: order.order,
        product: product.id,
        reward: order.reward,
        premiums,
        given: sold.premiums.clone(),
    })))
}

/// Plans the purchase of `product` by `player` with its Action Points or gold (K203): the sale and
/// buyer checks, the price against memory (the gold that pending exchanges hold back is not
/// spendable; the database checks both again), then one Exchange without items that pays and writes
/// the order ([`ShopPurchase`]). The order waits in the orders box like every purchase.
///
/// # Errors
/// [`PurchaseRefusal`].
pub fn plan_purchase(
    player: &Player,
    product: CashShopProductId,
    content: &Content,
) -> Result<ItemTxn, PurchaseRefusal> {
    if player.is_dead() || player.is_busy() {
        return Err(PurchaseRefusal::Busy);
    }
    let product = content
        .cash_shop
        .get(product)
        .ok_or(PurchaseRefusal::UnknownProduct)?;
    check_sale(product, content)?;
    check_buyer(&Buyer::of(player), product)?;
    let price = product.price;
    let gold_delta = match product.currency {
        CashShopCurrency::RiseCash => return Err(PurchaseRefusal::WrongCurrency),
        CashShopCurrency::ActionPoint => {
            if i64::from(player.action_points) < price {
                return Err(PurchaseRefusal::ActionPoints);
            }
            0
        }
        CashShopCurrency::Coin => {
            let spendable = player
                .gold
                .0
                .saturating_sub(player.inventory.reserve().gold_out);
            if spendable < price {
                return Err(PurchaseRefusal::Gold);
            }
            price.checked_neg().ok_or(PurchaseRefusal::Gold)?
        }
    };
    let txn = ItemTxn::without_items(
        player.character,
        gold_delta,
        REASON,
        Counterpart::CashShop(product.id),
    );
    Ok(txn.with_shop_order(ShopWrite::Purchase(ShopPurchase {
        account: player.account,
        product: product.id,
        price,
        currency: product.currency,
        limited_stock: product.stock.is_some(),
        rewards: product.rewards().iter().map(|given| given.item).collect(),
    })))
}

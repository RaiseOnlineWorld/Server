//! What a delivery writes beside its items ([`ShopDelivery`]): it rides on the delivery's Exchange
//! to the database, where the order is marked delivered and the premiums are written in the same
//! transaction (K204 (4)).

use ro_content::{CashShopPremium, CashShopProductId, Content};
use ro_db::AccountPremiumSave;
use ro_protocol::enums::CashShopCurrency;
use ro_util::{AccountId, ItemId};

use super::{PurchaseRefusal, SECONDS_PER_HOUR};
use crate::item::ItemTxn;
use crate::player::Player;
use crate::premium::Premiums;

/// The order a delivery marks delivered, and the premiums it writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShopDelivery {
    /// The account the order must belong to (the receiver's).
    pub account: AccountId,
    /// `cash_shop_order_id`.
    pub order: i64,
    /// The product the order must name.
    pub product: CashShopProductId,
    /// The free piece of the premium `product` the order must name; `None` for the product itself.
    pub reward: Option<ItemId>,
    /// The account's premiums after the delivery, when the order gives premiums.
    pub premiums: Option<AccountPremiumSave>,
    /// The premiums the order gives: memory follows with them after the commit.
    pub given: Vec<CashShopPremium>,
}

/// An order bought in the character's instance with its Action Points or gold (K203): what the
/// transaction pays and writes beside its gold change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShopPurchase {
    /// The account the order is written for.
    pub account: AccountId,
    /// The product.
    pub product: CashShopProductId,
    /// The price, above 0.
    pub price: i64,
    /// Action Point or Coin.
    pub currency: CashShopCurrency,
    /// The product has a stock: the database lowers it and refuses the purchase at 0.
    pub limited_stock: bool,
    /// The free pieces of a premium: each gets an order of its own at price 0 (K256 (3)).
    pub rewards: Vec<ItemId>,
}

impl ShopPurchase {
    /// The change of the character's Action Points: the price, negative, for an Action Point
    /// purchase.
    pub fn action_point_delta(&self) -> Option<i64> {
        (self.currency == CashShopCurrency::ActionPoint).then(|| self.price.saturating_neg())
    }
}

/// What a transaction writes of a web shop order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShopWrite {
    /// A waiting order sent into the game.
    Deliver(ShopDelivery),
    /// An order bought with Action Points or gold.
    Purchase(ShopPurchase),
}

/// Whether `txn` writes the account's premiums: a delivery that gives some, or a premium coupon
/// (Phase 4 Task 34).
pub(crate) fn writes_premiums(txn: &ItemTxn) -> bool {
    matches!(
        txn.shop_order(),
        Some(ShopWrite::Deliver(delivery)) if delivery.premiums.is_some()
    ) || matches!(txn.service(), Some(ro_db::ServiceChange::Premium(_)))
}

/// Gives the premiums `given` to `premiums` at `now_s` (T14's give: a held premium ends that
/// much later).
///
/// # Errors
/// [`PurchaseRefusal::BadProduct`] for a kind the content does not have or an end out of range.
pub fn give_premiums(
    premiums: &mut Premiums,
    given: &[CashShopPremium],
    content: &Content,
    now_s: i64,
) -> Result<(), PurchaseRefusal> {
    for given in given {
        premiums
            .give(
                given.kind,
                i64::from(given.hours).saturating_mul(SECONDS_PER_HOUR),
                now_s,
                &content.premiums,
            )
            .map_err(|_| PurchaseRefusal::BadProduct)?;
    }
    Ok(())
}

/// The account's premiums as the delivery of `given` to `player` leaves them; `None` when there are
/// none.
///
/// # Errors
/// [`give_premiums`].
pub(super) fn premiums_after(
    player: &Player,
    given: &[CashShopPremium],
    content: &Content,
    now: jiff::Timestamp,
) -> Result<Option<AccountPremiumSave>, PurchaseRefusal> {
    if given.is_empty() {
        return Ok(None);
    }
    // As the mirror after the commit does (`instance::web_shop`): ended premiums leave first, so the
    // database and memory hold the same entries (review I-4).
    let mut after = player.premiums.clone();
    after.refresh(now.as_second());
    give_premiums(&mut after, given, content, now.as_second())?;
    Ok(after.save())
}

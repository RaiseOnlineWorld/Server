//! Our web shop (Phase 4 Task 28, K203, K204; `docs/phase-4/web-shop.md`): the checks of a purchase
//! and the delivery of an order into the game.
//!
//! **A purchase** lands in the site's orders box (K204 (4)). A Rise Cash product is paid on the
//! shop's HTTP side: [`check_sale`] and [`check_buyer`], then the payment and the
//! order in one database transaction (`ro_db::PgCashShop::buy_with_cash`: `cash >= price`, so two
//! purchases at once cannot both spend the last coin). An Action Point or gold product is paid in
//! the character's instance (K203: Action Points and gold are the character's memory values):
//! [`plan_purchase`] plans an Exchange without items that pays the price and writes the order, and
//! the HTTP side waits for its commit ([`ShopPurchaseOrder`]).
//!
//! **A delivery** is the player's send of a waiting order from the page: the client calls
//! `ServerSendWebShop(ID, HASH, SECRET)` (`re-premium.md` B9) with the order, its product and the
//! token the page got ([`token`]); the instance checks the token, plans the delivery
//! ([`plan_delivery`]) and starts it as one Exchange that also marks the order delivered (once: a
//! conditional update) and writes the premiums. No room in the bag: refused, the order waits.
//! Nothing is applied before the commit (D-1).
//!
//! **The checks, in order:** the product exists; it is on sale and not sold out (a purchase only);
//! it gives an item or a premium; the buyer's nation, class, gender and level (at the purchase and
//! again at the send); the price (a purchase only).
//!
//! **An order keeps what was sold** ([`OrderContents`], G-P4-182): the delivery gives the lines the
//! purchase stored, whatever the product gives by now.
//!
//! **What a delivery gives:** each `cash_shop_product_item` row as new items (an item that does not
//! stack comes as `count` single items), `use_count` as the item's uses (`duration`) and
//! `duration_hours` as its end; a mount or pet item goes into the P list instead (K204 (4), T13's
//! entry, one per character and skill); each `cash_shop_product_premium` row as hours of the
//! premium (K199 (1), T14's [`crate::premium::Premiums::give`]), so a product of premiums only
//! is delivered without an item.

use ro_content::{CashShopPremium, CashShopProduct, Content, Nation};
use ro_protocol::enums::{CashShopCurrency, ClassType, ECharacterGender};

use crate::combat::stats::ClassCategory;
use crate::item::{EconomyReason, TxnError};
use crate::player::Player;

mod contents;
mod delivery;
mod plan;
mod purchase;
mod send;
pub mod token;

pub use contents::{OrderContents, plain_hash};
pub(crate) use delivery::writes_premiums;
pub use delivery::{ShopDelivery, ShopPurchase, ShopWrite, give_premiums};
pub use plan::{WaitingOrder, plan_delivery, plan_purchase, plan_sold};
pub use purchase::{ShopPurchaseOrder, ShopPurchaseReply};
pub use send::{SendResult, ShopSend};

/// Seconds in an hour (the hours of a product's item end and of its premiums).
pub const SECONDS_PER_HOUR: i64 = 3600;

/// The economy reason of a delivery: its items are `EGiveItemType::ShopingMall`
/// ([`EconomyReason::CashShop`]); what a purchase pays is `ServerEconomyReason::CashShopPurchase`.
pub const REASON: EconomyReason = EconomyReason::CashShop;

/// Why a purchase was refused. Nothing was paid, given or written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PurchaseRefusal {
    /// No product has this number.
    #[error("no such product")]
    UnknownProduct,
    /// The shop does not offer it (K196 (2)).
    #[error("the product is not on sale")]
    NotOnSale,
    /// None is left.
    #[error("the product is sold out")]
    SoldOut,
    /// The character has this mount or pet in its P list already (T13's rule).
    #[error("the character has this mount or pet already")]
    AnimalOwned,
    /// A row of the product holds a value the delivery cannot carry (an end beyond the clock's
    /// range, a premium kind the content does not have).
    #[error("the product's rows cannot be delivered")]
    BadProduct,
    /// It gives neither an item nor a premium.
    #[error("the product gives nothing that can be delivered")]
    NothingToDeliver,
    /// Another nation's product.
    #[error("the product is for another nation")]
    Nation,
    /// Another class's product.
    #[error("the product is for another class")]
    Class,
    /// Another gender's product.
    #[error("the product is for another gender")]
    Gender,
    /// The buyer's level is below the product's.
    #[error("the character's level is too low")]
    Level,
    /// Not enough Action Points.
    #[error("not enough Action Points")]
    ActionPoints,
    /// Not enough gold.
    #[error("not enough gold")]
    Gold,
    /// Not enough Cash (Rise Cash).
    #[error("not enough Rise Cash")]
    Cash,
    /// The product cannot be given as a gift.
    #[error("the product cannot be given")]
    NotGiftable,
    /// A product of another currency than the check asked for.
    #[error("the product is paid in another currency")]
    WrongCurrency,
    /// The database did not commit the purchase; nothing was paid.
    #[error("the purchase was not written")]
    NotCommitted,
    /// The order is not a waiting order of the account, or its token does not fit.
    #[error("the order cannot be sent")]
    BadOrder,
    /// The buyer is dead or busy.
    #[error("the character cannot buy now")]
    Busy,
    /// The inventory has no room.
    #[error("the inventory has no room")]
    NoRoom,
    /// The weight would pass the maximum.
    #[error("the order is too heavy")]
    Overweight,
    /// The item core refused the delivery for another reason.
    #[error("the delivery was refused: {0}")]
    Txn(TxnError),
}

impl PurchaseRefusal {
    /// The refusal of the item core's planner: no room and the weight are the inventory's.
    pub fn of_txn(error: TxnError) -> Self {
        match error {
            TxnError::NoRoom => Self::NoRoom,
            TxnError::Overweight => Self::Overweight,
            TxnError::NotEnoughGold | TxnError::GoldCap => Self::Gold,
            other => Self::Txn(other),
        }
    }
}

/// The buyer as the checks see it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Buyer {
    /// The nation.
    pub nation: Nation,
    /// The class family; `None` for a class outside the four families.
    pub class: Option<ClassType>,
    /// The gender; `None` for a race of no known sex.
    pub gender: Option<ECharacterGender>,
    /// The level.
    pub level: i32,
}

impl Buyer {
    /// The buyer `player`.
    pub fn of(player: &Player) -> Self {
        Self::of_identity(player.nation, player.race, player.class, player.level)
    }

    /// The buyer of this nation, race, class and level (a stored character row).
    pub fn of_identity(
        nation: Nation,
        race: ro_content::Race,
        class: ro_content::PlayerClass,
        level: i32,
    ) -> Self {
        let class = ClassType::try_from(ClassCategory::of(u8::from(class)).number()).ok();
        let gender = crate::gm::character::is_female(race).map(|female| {
            if female {
                ECharacterGender::Female
            } else {
                ECharacterGender::Male
            }
        });
        Self {
            nation,
            class,
            gender,
            level,
        }
    }
}

/// The sale checks of a purchase: on sale, not sold out, something to deliver.
///
/// # Errors
/// [`PurchaseRefusal`].
pub fn check_sale(product: &CashShopProduct, content: &Content) -> Result<(), PurchaseRefusal> {
    if !product.is_on_sale {
        return Err(PurchaseRefusal::NotOnSale);
    }
    if product.stock == Some(0) {
        return Err(PurchaseRefusal::SoldOut);
    }
    check_deliverable(&OrderContents::of(product), content)
}

/// What a delivery can carry: items the content has, at most one mount or pet whose row fits the P
/// list (K204 (4), [`plan::animal_row`]), or premiums of kinds the content has (K199 (1)). Checked at
/// the sale too, so nothing is paid for a product the send must refuse (re-review R1-M-5).
fn check_deliverable(sold: &OrderContents, content: &Content) -> Result<(), PurchaseRefusal> {
    if sold.items.is_empty() && sold.premiums.is_empty() {
        return Err(PurchaseRefusal::NothingToDeliver);
    }
    let mut animals = 0_usize;
    for given in &sold.items {
        let def = content
            .items
            .get(given.item)
            .ok_or(PurchaseRefusal::BadProduct)?;
        if crate::animal::summon_of(def, &content.magic).is_some() {
            plan::animal_row(def, given, content)?;
            animals = animals.saturating_add(1);
        }
    }
    let known = |given: &CashShopPremium| content.premiums.row(given.kind).is_some();
    if animals > 1 || !sold.premiums.iter().all(known) {
        return Err(PurchaseRefusal::BadProduct);
    }
    Ok(())
}

/// The buyer's checks: nation, class, gender, level.
///
/// # Errors
/// [`PurchaseRefusal`].
pub fn check_buyer(buyer: &Buyer, product: &CashShopProduct) -> Result<(), PurchaseRefusal> {
    let limits = &product.limits;
    if limits.nation.is_some_and(|nation| nation != buyer.nation) {
        return Err(PurchaseRefusal::Nation);
    }
    if limits.class.is_some_and(|class| Some(class) != buyer.class) {
        return Err(PurchaseRefusal::Class);
    }
    if limits
        .gender
        .is_some_and(|gender| Some(gender) != buyer.gender)
    {
        return Err(PurchaseRefusal::Gender);
    }
    if limits
        .required_level
        .is_some_and(|level| buyer.level < level)
    {
        return Err(PurchaseRefusal::Level);
    }
    Ok(())
}

/// The check of a cart line and of a gift (K212): only a product sold for Rise Cash.
///
/// # Errors
/// [`PurchaseRefusal::WrongCurrency`].
pub fn check_cash_only(product: &CashShopProduct) -> Result<(), PurchaseRefusal> {
    match product.currency {
        CashShopCurrency::RiseCash => Ok(()),
        CashShopCurrency::ActionPoint | CashShopCurrency::Coin => {
            Err(PurchaseRefusal::WrongCurrency)
        }
    }
}

/// Whether `product` can be given as a gift (K212): sold for Rise Cash, and not marked otherwise.
///
/// # Errors
/// [`PurchaseRefusal::NotGiftable`].
pub fn check_giftable(product: &CashShopProduct) -> Result<(), PurchaseRefusal> {
    if !product.is_giftable || check_cash_only(product).is_err() {
        return Err(PurchaseRefusal::NotGiftable);
    }
    Ok(())
}

#[cfg(test)]
mod tests;

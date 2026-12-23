//! A purchase the shop's HTTP side hands to the buyer's instance (Action Points and gold, K203): the
//! order of [`crate::instance::InstanceInput::ShopPurchase`] and its answer, given once the
//! purchase's transaction committed or was refused.

use ro_content::CashShopProductId;
use ro_util::CharacterId;
use tokio::sync::oneshot;

use super::PurchaseRefusal;

/// A purchase for the character's instance.
#[derive(Debug)]
pub struct ShopPurchaseOrder {
    /// The buyer.
    pub character: CharacterId,
    /// The product.
    pub product: CashShopProductId,
    /// The answer; a dropped sender means the outcome is not known (the instance ended).
    pub reply: oneshot::Sender<ShopPurchaseReply>,
}

/// How a purchase ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShopPurchaseReply {
    /// Paid and written: the order waits in the orders box.
    Committed,
    /// Refused; nothing was paid or written.
    Refused(PurchaseRefusal),
    /// The database may hold the purchase or not: the orders box tells.
    Unknown,
    /// The character is not in this instance.
    NotHere,
}

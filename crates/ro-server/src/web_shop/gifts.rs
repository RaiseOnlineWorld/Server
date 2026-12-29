//! The gifts of the web shop (K212): a product bought for another account's character, and an order of
//! the own box given away while it waits (the official shop's way). Both check the same things of the
//! recipient and share the bound on the tries.

use std::sync::PoisonError;

use ro_content::{CashShopProduct, CashShopProductId};
use ro_db::CharacterRepo;
use ro_db::{GiftRecipient, OrderGiftError, OrderGiftRecord, valid_character_name};
use ro_game::cash_shop::{PurchaseRefusal, check_buyer, check_giftable, check_sale};
use ro_game::moderation::punishment::{Forbidden, Punishments};
use ro_login::webshop::cart::CartLine;
use ro_login::webshop::{ShopFailure, ShopSession};
use ro_protocol::enums::{CashShopCurrency, EconomyCounterpartKind, ServerEconomyReason};

use super::{
    NO_RECIPIENT, ShopBridge, ShopWorld, refused, stored_buyer, unavailable, without_product,
};
use crate::logging::subsystem;

const TOO_MANY_GIFTS: &str = "Too many gifts at once. Try again in a minute.";
const OWN_ACCOUNT: &str = "This is a character of your own account. Buy the product instead.";
/// The same for an order that is bought already: any character of the account may take it.
const OWN_ACCOUNT_ORDER: &str =
    "This is a character of your own account. It can take the order out of the orders box itself.";
/// The free pieces of a premium go with it (`guessed`).
const FREE_PIECE: &str = "A free piece of a premium cannot be given alone. Give the premium.";
const PARTLY_SENT: &str =
    "A piece of this premium was sent into the game already, so it cannot be given away.";
const NOT_WAITING: &str = "This order does not wait in your orders box any more.";
/// Phase 6 Task 19 (ours).
const PUNISHED: &str = "You may not trade while you are punished.";

/// The texts of this module (for the check of their translations).
#[cfg(test)]
pub(super) const TEXTS: [&str; 7] = [
    TOO_MANY_GIFTS,
    OWN_ACCOUNT,
    OWN_ACCOUNT_ORDER,
    FREE_PIECE,
    PARTLY_SENT,
    NOT_WAITING,
    PUNISHED,
];

impl<W: ShopWorld> ShopBridge<W> {
    /// A gift (K212): the product can be given and is on sale; the buyer has the price; the recipient
    /// is a living character of another account and can use it; then the buyer pays.
    pub(super) async fn give(
        &self,
        session: &ShopSession,
        product_id: CashShopProductId,
        name: &str,
        message: Option<&str>,
    ) -> Result<(), ShopFailure> {
        let content = self.content();
        let product = Self::product(&content, product_id)?;
        check_giftable(product)
            .and_then(|()| check_sale(product, &content))
            .map_err(refused)?;
        self.refuse_punished(session).await?;
        self.count_gift_try(session)?;
        // The Cash first (review M-1): an account that cannot pay learns nothing about the recipient,
        // not even whether it exists. The payment checks the balance again when it spends it.
        if self.balance_of(session).await? < product.price {
            return Err(refused(PurchaseRefusal::Cash));
        }
        let recipient = self
            .recipient(session, product, name, message, OWN_ACCOUNT)
            .await?;
        let one = CartLine {
            product: product.id,
            quantity: 1,
        };
        self.pay(session, &content, &[one], Some(recipient), None)
            .await
            .map_err(without_product)
    }

    /// Gives the order `order` of the session's own box away while it waits: only one the account
    /// bought for itself with Cash, of a product that can be given, to a character that could have
    /// got it as a gift. The product may have left the sale since: the order is paid.
    pub(super) async fn give_waiting(
        &self,
        session: &ShopSession,
        order: i64,
        name: &str,
        message: Option<&str>,
    ) -> Result<(), ShopFailure> {
        self.refuse_punished(session).await?;
        self.count_gift_try(session)?;
        // The order first, like the Cash above: without one nothing is told about a recipient.
        let waiting = self
            .shop
            .orders(session.account)
            .await
            .map_err(|error| unavailable(session.account, "the orders", &error))?
            .into_iter()
            .find(|row| row.order == order && row.gift.is_none() && row.delivered_at.is_none())
            .ok_or(ShopFailure::Refused(NOT_WAITING))?;
        if waiting.reward.is_some() {
            return Err(ShopFailure::Refused(FREE_PIECE));
        }
        let content = self.content();
        let product = Self::product(&content, CashShopProductId(waiting.product))?;
        check_giftable(product).map_err(refused)?;
        if waiting.currency != i16::from(u8::from(CashShopCurrency::RiseCash)) {
            return Err(refused(PurchaseRefusal::NotGiftable));
        }
        let recipient = self
            .recipient(session, product, name, message, OWN_ACCOUNT_ORDER)
            .await?;
        let record = OrderGiftRecord {
            account: session.account,
            character: session.character,
            order,
            recipient,
            reason: self.reason(session, ServerEconomyReason::CashShopGift)?,
            counterpart_kind: u8::from(EconomyCounterpartKind::CashShopOrder),
            at: self.now(session.account)?,
        };
        // The row may have been sent or given since it was read: the update checks it again.
        self.shop
            .give_waiting_order(&record)
            .await
            .map_err(|error| match error {
                OrderGiftError::NotWaiting => ShopFailure::Refused(NOT_WAITING),
                OrderGiftError::PartlySent => ShopFailure::Refused(PARTLY_SENT),
                OrderGiftError::RecipientGone => ShopFailure::Refused(NO_RECIPIENT),
                OrderGiftError::Db(error) => {
                    tracing::warn!(target: subsystem::LOGIN, account_id = session.account.0, order, %error, "web shop order gift not confirmed");
                    ShopFailure::OutcomeUnknown
                }
            })
    }

    /// A gift is a way to hand something over (Phase 6 Task 19): who may not trade gives nothing. The rows are
    /// read here because the giver may have left the game; a gift writes to the database anyway.
    async fn refuse_punished(&self, session: &ShopSession) -> Result<(), ShopFailure> {
        let rows = self
            .characters
            .punishments(session.account, Some(session.character))
            .await
            .map_err(|error| unavailable(session.account, "the punishments", &error))?;
        if Punishments::from_rows(&rows).forbids(Forbidden::Trade, self.now(session.account)?) {
            return Err(ShopFailure::Refused(PUNISHED));
        }
        Ok(())
    }

    fn count_gift_try(&self, session: &ShopSession) -> Result<(), ShopFailure> {
        let allowed = self
            .gift_tries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .allow(session.account, self.clock.unix_millis());
        if allowed {
            Ok(())
        } else {
            Err(ShopFailure::Refused(TOO_MANY_GIFTS))
        }
    }

    /// The character `name` as the recipient of `product`: a living one of another account that can use
    /// it; `own` is the text for one of the session's account.
    async fn recipient(
        &self,
        session: &ShopSession,
        product: &CashShopProduct,
        name: &str,
        message: Option<&str>,
        own: &'static str,
    ) -> Result<GiftRecipient, ShopFailure> {
        if !valid_character_name(name) {
            return Err(ShopFailure::Refused(NO_RECIPIENT));
        }
        let found = self
            .shop
            .gift_candidate(name)
            .await
            .map_err(|error| unavailable(session.account, "the recipient", &error))?
            .ok_or(ShopFailure::Refused(NO_RECIPIENT))?;
        if found.account == session.account {
            return Err(ShopFailure::Refused(own));
        }
        let buyer =
            stored_buyer(found.nation, found.race, found.class, found.level).ok_or_else(|| {
                let id = found.character.0;
                let what = format!("character {id} has a nation, race or class outside the enums");
                unavailable(session.account, "the recipient", &what)
            })?;
        // A character that cannot use the product gets the text of one that does not exist (P9-613): a
        // refusal costs nothing, so a text of its own would tell for free that the name exists and, by
        // products bound to a nation, class, gender or level, narrow it down. Now every answer that
        // tells something about the name is a paid gift. The official shop's own answers are not known
        // (its copies under `docs/research/shop` hold the gift window, not the server's texts).
        check_buyer(&buyer, product).map_err(|_| ShopFailure::Refused(NO_RECIPIENT))?;
        Ok(GiftRecipient {
            account: found.account,
            character: found.character,
            message: message.map(str::to_owned),
        })
    }
}

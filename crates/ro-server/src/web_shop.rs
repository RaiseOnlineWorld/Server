//! The web shop's world and database side (Phase 4 Task 28, K203, K204): [`ShopBridge`] implements
//! `ro_login::webshop::ShopGateway` over World, the stored characters and `ro_db::PgCashShop`, and
//! the admin command `cash_give <character> <amount>` gives or takes Cash.
//!
//! A purchase runs the checks of `ro_game::cash_shop` (sale, buyer, price) against the session's
//! character in the game, then writes the payment and the order in one transaction. The buyer's
//! nation, class, race and level come from its stored row: the level may lag memory by one save, so a
//! character that just reached a product's level is refused until its next save (the send of the
//! order checks memory again).

use std::net::IpAddr;
use std::num::{NonZeroI64, NonZeroU16};
use std::sync::{Arc, Mutex};

use ro_content::{CashShopProduct, CashShopProductId, Content, ContentHandle};
use ro_db::{
    AccountEventSource, CashLine, CashPurchase, CashShopError, CharacterRepo, DbError,
    GiftRecipient, PgCashShop, PgCharacterRepo, ReasonCode,
};
use ro_game::cash_shop::token::ShopKey;
use ro_game::cash_shop::{
    Buyer, OrderContents, PurchaseRefusal, ShopPurchaseOrder, ShopPurchaseReply, WaitingOrder,
    check_buyer, check_cash_only, check_sale,
};
use ro_game::instance::InstanceInput;
use ro_game::world::{SessionDoor, WorldError, WorldHandle};
use ro_login::webshop::cart::CartLine;
use ro_login::webshop::{
    OrderGift, ShopFailure, ShopFuture, ShopGateway, ShopOrder, ShopSession, ShopWallet,
    TOTAL_CHANGED_TEXT,
};
use ro_protocol::enums::{CashShopCurrency, EconomyCounterpartKind, ServerEconomyReason};
use ro_util::AccountId;
use ro_util::credential::SessionKey;
use ro_util::{CharacterId, Clock, ItemId};

use self::gift_tries::GiftTries;
use crate::logging::subsystem;

mod cash_give;
mod gift_tries;
mod gifts;

pub use cash_give::{cash_give_handler, parse_cash_give};

/// The page's text of a refused purchase (our own text, `guessed`).
pub fn refusal_text(refusal: PurchaseRefusal) -> &'static str {
    match refusal {
        PurchaseRefusal::UnknownProduct | PurchaseRefusal::NotOnSale => {
            "This product is not on sale."
        }
        PurchaseRefusal::SoldOut => "This product is sold out.",
        PurchaseRefusal::AnimalOwned => "This character has this mount or pet already.",
        PurchaseRefusal::NothingToDeliver | PurchaseRefusal::BadProduct => {
            "This product cannot be delivered yet."
        }
        PurchaseRefusal::Nation => "This product is for another nation.",
        PurchaseRefusal::Class => "This product is for another class.",
        PurchaseRefusal::Gender => "This product is for the other gender.",
        PurchaseRefusal::Level => "Your level is too low for this product.",
        PurchaseRefusal::Cash => "You do not have enough Rise Cash.",
        PurchaseRefusal::ActionPoints => "You do not have enough Action Points.",
        PurchaseRefusal::Gold => "You do not have enough gold.",
        PurchaseRefusal::NotGiftable => "This product cannot be given as a gift.",
        PurchaseRefusal::WrongCurrency => "Only products for Rise Cash can be bought together.",
        PurchaseRefusal::Busy => "Your character cannot buy now. Try again in a moment.",
        _ => "The purchase was refused.",
    }
}

/// The one text for a name no gift can go to: unknown, deleted, or of a closed account.
const NO_RECIPIENT: &str = "This character cannot receive a gift.";

/// The recipient has not taken or refused the gifts before (K223 (2): 20 may wait).
const GIFTS_WAIT: &str =
    "20 of your gifts wait for this account already. Try again when some are taken.";

/// The gift was taken or refused already, or is no gift of this account.
const NOT_WAITING: &str = "This gift does not wait any more.";

/// The shop's answer to an error that is no refusal: the player reads that the shop is unavailable, the
/// operator reads `error` and what was asked (area review M-2).
fn unavailable(
    account: AccountId,
    asked: &'static str,
    error: &dyn std::fmt::Display,
) -> ShopFailure {
    tracing::warn!(target: subsystem::LOGIN, account_id = account.0, asked, %error, "web shop request failed");
    ShopFailure::Unavailable
}

/// [`unavailable`] for a question to World about the character `character`.
fn no_answer(character: CharacterId, error: &dyn std::fmt::Display) -> ShopFailure {
    tracing::warn!(target: subsystem::LOGIN, character_id = character.0, %error, "world did not answer the web shop");
    ShopFailure::Unavailable
}

fn refused(refusal: PurchaseRefusal) -> ShopFailure {
    ShopFailure::Refused(refusal_text(refusal))
}

/// The failure of a purchase of one product: the page knows which one it asked for.
fn without_product(failure: ShopFailure) -> ShopFailure {
    match failure {
        ShopFailure::RefusedLine { text, .. } => ShopFailure::Refused(text),
        other => other,
    }
}

/// The stored identity of a character as the checks see it; `None` for a value outside the enums.
fn stored_buyer(nation: i32, race: i32, class: i32, level: i32) -> Option<Buyer> {
    let byte = |v: i32| u8::try_from(v).ok();
    Some(Buyer::of_identity(
        ro_content::Nation::try_from(byte(nation)?).ok()?,
        ro_content::Race::try_from(byte(race)?).ok()?,
        ro_content::PlayerClass::try_from(byte(class)?).ok()?,
        level,
    ))
}

/// Seconds of a day.
const DAY_SECONDS: u64 = 86_400;

/// The days from `now` to `ends`, a begun day as a whole one; 0 once it is past.
fn days_until(ends: jiff::Timestamp, now: jiff::Timestamp) -> u64 {
    let left = ends.as_second().saturating_sub(now.as_second());
    u64::try_from(left).map_or(0, |seconds| seconds.div_ceil(DAY_SECONDS))
}

/// What the bridge asks World (a trait, so the bridge is tested with a fake, review I-3).
pub trait ShopWorld: Send + Sync + 'static {
    /// The account and character of the live login session `key`; `None` for no live session. With the
    /// request's address `from`, the session of a GM answers only at the address of the GM's login, and a
    /// request from elsewhere ends it (K309 (6)).
    fn session_character<'a>(
        &'a self,
        key: &'a SessionKey,
        from: Option<IpAddr>,
    ) -> ShopFuture<'a, Result<Option<(AccountId, CharacterId)>, ShopFailure>>;

    /// The account of the live login session `key`, with a character or without; `None` for no live
    /// session. `from` as for [`Self::session_character`].
    fn session_account<'a>(
        &'a self,
        key: &'a SessionKey,
        from: Option<IpAddr>,
    ) -> ShopFuture<'a, Result<Option<AccountId>, ShopFailure>>;

    /// Whether `character` is in the game.
    fn in_game(&self, character: CharacterId) -> ShopFuture<'_, Result<bool, ShopFailure>>;

    /// A purchase paid with the Action Points or gold of `character` (K203), carried out by its
    /// instance; answered once its transaction committed or was refused.
    fn purchase(
        &self,
        character: CharacterId,
        product: CashShopProductId,
    ) -> ShopFuture<'_, Result<(), ShopFailure>>;
}

impl ShopWorld for WorldHandle {
    fn session_character<'a>(
        &'a self,
        key: &'a SessionKey,
        from: Option<IpAddr>,
    ) -> ShopFuture<'a, Result<Option<(AccountId, CharacterId)>, ShopFailure>> {
        Box::pin(async move {
            let found = match from {
                Some(from) => {
                    self.session_character_at(key, from, SessionDoor::WebShop)
                        .await
                }
                None => WorldHandle::session_character(self, key).await,
            };
            Ok(found
                .map_err(|error| {
                    // The key is a secret and the account not known yet.
                    tracing::warn!(target: subsystem::LOGIN, %error, "world did not answer the web shop");
                    ShopFailure::Unavailable
                })?
                .map(|found| (found.account, found.character)))
        })
    }

    fn session_account<'a>(
        &'a self,
        key: &'a SessionKey,
        from: Option<IpAddr>,
    ) -> ShopFuture<'a, Result<Option<AccountId>, ShopFailure>> {
        Box::pin(async move {
            let found = match from {
                Some(from) => {
                    self.session_account_at(key, from, SessionDoor::WebShop)
                        .await
                }
                None => WorldHandle::session_account(self, key).await,
            };
            match found {
                Ok(account) => Ok(Some(account.id)),
                Err(WorldError::CredentialRejected { .. }) => Ok(None),
                Err(error) => {
                    tracing::warn!(target: subsystem::LOGIN, %error, "world did not answer the web shop");
                    Err(ShopFailure::Unavailable)
                }
            }
        })
    }

    fn in_game(&self, character: CharacterId) -> ShopFuture<'_, Result<bool, ShopFailure>> {
        Box::pin(async move {
            Ok(self
                .playing_character(character)
                .await
                .map_err(|error| no_answer(character, &error))?
                .is_some())
        })
    }

    fn purchase(
        &self,
        character: CharacterId,
        product: CashShopProductId,
    ) -> ShopFuture<'_, Result<(), ShopFailure>> {
        Box::pin(async move {
            let handle = self
                .instance_of(character)
                .await
                .map_err(|error| no_answer(character, &error))?
                .ok_or(ShopFailure::SessionRejected)?;
            let (reply, answer) = tokio::sync::oneshot::channel();
            let order = ShopPurchaseOrder {
                character,
                product,
                reply,
            };
            handle
                .tx
                .send(InstanceInput::ShopPurchase(Box::new(order)))
                .await
                .map_err(|_| no_answer(character, &"the instance has ended"))?;
            // A dropped answer: the instance ended or the player left, the outcome is not known.
            shop_answer(answer.await.unwrap_or(ShopPurchaseReply::Unknown))
        })
    }
}

/// What the page is told of an instance's answer.
fn shop_answer(reply: ShopPurchaseReply) -> Result<(), ShopFailure> {
    match reply {
        ShopPurchaseReply::Committed => Ok(()),
        ShopPurchaseReply::Refused(refusal) => Err(ShopFailure::Refused(refusal_text(refusal))),
        ShopPurchaseReply::Unknown => Err(ShopFailure::OutcomeUnknown),
        ShopPurchaseReply::NotHere => Err(ShopFailure::SessionRejected),
    }
}

/// The shop's world and database side.
pub struct ShopBridge<W: ShopWorld> {
    world: Arc<W>,
    characters: Arc<PgCharacterRepo>,
    shop: Arc<PgCashShop>,
    /// The content of the start, or of the server once [`ShopBridge::following`] is set.
    content: Arc<Content>,
    /// The server's current content (P9-527): each call checks its products against it.
    current: Option<ContentHandle>,
    key: ShopKey,
    clock: Arc<dyn Clock>,
    gift_tries: Mutex<GiftTries>,
}

impl<W: ShopWorld> ShopBridge<W> {
    /// The bridge over `world`, the stored characters, the shop's repository and the content, with
    /// the order key `key` (shared with the instances) and the injected clock.
    pub fn new(
        world: Arc<W>,
        characters: Arc<PgCharacterRepo>,
        shop: Arc<PgCashShop>,
        content: Arc<Content>,
        key: ShopKey,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            world,
            characters,
            shop,
            content,
            current: None,
            key,
            clock,
            gift_tries: Mutex::new(GiftTries::default()),
        }
    }

    /// The bridge that checks the products of every call against the server's current content (P9-527), so
    /// a GM's edit of a product reaches the shop with the reload.
    #[must_use]
    pub fn following(mut self, current: ContentHandle) -> Self {
        self.current = Some(current);
        self
    }

    /// The content a call works with: one snapshot per call.
    fn content(&self) -> Arc<Content> {
        self.current
            .as_ref()
            .map_or_else(|| Arc::clone(&self.content), ContentHandle::snapshot)
    }

    fn now(&self, account: AccountId) -> Result<jiff::Timestamp, ShopFailure> {
        jiff::Timestamp::from_millisecond(self.clock.unix_millis())
            .map_err(|error| unavailable(account, "the time", &error))
    }

    async fn buyer(&self, session: &ShopSession) -> Result<Buyer, ShopFailure> {
        let rows = self
            .characters
            .list(session.account)
            .await
            .map_err(|error| unavailable(session.account, "the buyer", &error))?;
        let row = rows
            .iter()
            .find(|row| row.id == session.character)
            .ok_or(ShopFailure::SessionRejected)?;
        stored_buyer(row.nation, row.race, row.class, row.level).ok_or_else(|| {
            let what = format!(
                "character {} has a nation, race or class outside the enums",
                row.id.0
            );
            unavailable(session.account, "the buyer", &what)
        })
    }

    async fn buy_now(
        &self,
        session: &ShopSession,
        product_id: CashShopProductId,
    ) -> Result<(), ShopFailure> {
        let content = self.content();
        let product = Self::product(&content, product_id)?;
        check_sale(product, &content).map_err(refused)?;
        check_buyer(&self.buyer(session).await?, product).map_err(refused)?;
        if product.currency != CashShopCurrency::RiseCash {
            // Action Points and gold are the character's: its instance pays them (K203).
            return self.world.purchase(session.character, product.id).await;
        }
        let one = CartLine {
            product: product.id,
            quantity: 1,
        };
        self.pay(session, &content, &[one], None, None)
            .await
            .map_err(without_product)
    }

    /// The cart: every line is checked before anything is paid; a refused one is named. `confirmed` is
    /// the total the player saw and confirmed; the payment refuses when the prices it charges add up to
    /// another (P9-583: a GM's price edit between the page and the payment).
    async fn buy_lines(
        &self,
        session: &ShopSession,
        lines: &[CartLine],
        confirmed: i64,
    ) -> Result<(), ShopFailure> {
        let buyer = self.buyer(session).await?;
        let content = self.content();
        for line in lines {
            let product = Self::product(&content, line.product)?;
            check_cash_only(product)
                .and_then(|()| check_sale(product, &content))
                .and_then(|()| check_buyer(&buyer, product))
                .map_err(|refusal| ShopFailure::RefusedLine {
                    product: product.id,
                    text: refusal_text(refusal),
                })?;
        }
        self.pay(session, &content, lines, None, Some(confirmed))
            .await
    }

    fn product(content: &Content, id: CashShopProductId) -> Result<&CashShopProduct, ShopFailure> {
        content
            .cash_shop
            .get(id)
            .ok_or(refused(PurchaseRefusal::UnknownProduct))
    }

    /// Pays `lines` (checked on `content`, the same snapshot) with the account's Cash and writes their
    /// orders, all or nothing. With `confirmed`, the prices charged must add up to that total, or nothing
    /// is paid (P9-583).
    async fn pay(
        &self,
        session: &ShopSession,
        content: &Content,
        lines: &[CartLine],
        recipient: Option<GiftRecipient>,
        confirmed: Option<i64>,
    ) -> Result<(), ShopFailure> {
        let bad = || refused(PurchaseRefusal::BadProduct);
        let lines = lines
            .iter()
            .map(|line| {
                let product = Self::product(content, line.product)?;
                Ok(CashLine {
                    product: product.id.0,
                    price: NonZeroI64::new(product.price).ok_or_else(bad)?,
                    pieces: NonZeroU16::new(line.quantity).ok_or_else(bad)?,
                    limited_stock: product.stock.is_some(),
                    rewards: product.rewards().iter().map(|given| given.item.0).collect(),
                })
            })
            .collect::<Result<Vec<_>, ShopFailure>>()?;
        if let Some(confirmed) = confirmed {
            let charged = lines.iter().try_fold(0_i64, |sum, line| {
                sum.checked_add(line.price.get().checked_mul(i64::from(line.pieces.get()))?)
            });
            if charged != Some(confirmed) {
                return Err(ShopFailure::Refused(TOTAL_CHANGED_TEXT));
            }
        }
        let reason = if recipient.is_some() {
            ServerEconomyReason::CashShopGift
        } else {
            ServerEconomyReason::CashShopPurchase
        };
        let purchase = CashPurchase {
            account: session.account,
            character: session.character,
            lines,
            recipient,
            currency: i16::from(u8::from(CashShopCurrency::RiseCash)),
            reason: self.reason(session, reason)?,
            counterpart_kind: u8::from(EconomyCounterpartKind::CashShopOrder),
            at: self.now(session.account)?,
        };
        self.shop
            .buy_with_cash(&purchase)
            .await
            .map(|_| ())
            .map_err(|error| match error {
                CashShopError::NotEnoughCash => refused(PurchaseRefusal::Cash),
                CashShopError::SoldOut(product) => ShopFailure::RefusedLine {
                    product: CashShopProductId(product),
                    text: refusal_text(PurchaseRefusal::SoldOut),
                },
                CashShopError::RecipientGone => ShopFailure::Refused(NO_RECIPIENT),
                CashShopError::GiftLimit => ShopFailure::Refused(GIFTS_WAIT),
                CashShopError::NothingToBuy => bad(),
                // A refusal of a gift asks for these, never a purchase.
                CashShopError::NotWaiting => ShopFailure::Refused(NOT_WAITING),
                CashShopError::NoCharacter | CashShopError::AccountClosed => {
                    ShopFailure::SessionRejected
                }
                CashShopError::Db(error) => {
                    // The commit itself may have failed: the payment and the orders may stand.
                    tracing::warn!(target: subsystem::LOGIN, account_id = session.account.0, %error, "web shop purchase not confirmed");
                    ShopFailure::OutcomeUnknown
                }
            })
    }

    fn reason(
        &self,
        session: &ShopSession,
        reason: ServerEconomyReason,
    ) -> Result<ReasonCode, ShopFailure> {
        ReasonCode::new(u16::from(reason))
            .ok_or_else(|| unavailable(session.account, "the reason", &"no reason code"))
    }

    /// The shop session of `session` for `user_id`, asked with the request's address when there is one
    /// (K309 (6)): a GM's session from another address than its login's is refused and ends.
    async fn open_at(
        &self,
        session: &SessionKey,
        user_id: i64,
        from: Option<IpAddr>,
    ) -> Result<ShopSession, ShopFailure> {
        let Some((account, character)) = self.world.session_character(session, from).await? else {
            // Between two zones World knows no character of a live session (re-review N-1). A GM's session
            // that the first lookup ended is not live here any more.
            let account = self.world.session_account(session, from).await?;
            return Err(if account.is_some_and(|account| account.0 == user_id) {
                ShopFailure::NotInGame
            } else {
                ShopFailure::SessionRejected
            });
        };
        if account.0 != user_id {
            return Err(ShopFailure::SessionRejected);
        }
        if !self.world.in_game(character).await? {
            return Err(ShopFailure::NotInGame);
        }
        Ok(ShopSession {
            session: session.clone(),
            account,
            character,
        })
    }

    async fn balance_of(&self, session: &ShopSession) -> Result<i64, ShopFailure> {
        self.shop
            .cash(session.account)
            .await
            .map_err(|error| unavailable(session.account, "the balance", &error))?
            .ok_or(ShopFailure::SessionRejected)
    }
}

impl<W: ShopWorld> ShopGateway for ShopBridge<W> {
    fn open<'a>(
        &'a self,
        session: &'a SessionKey,
        user_id: i64,
    ) -> ShopFuture<'a, Result<ShopSession, ShopFailure>> {
        Box::pin(self.open_at(session, user_id, None))
    }

    fn open_from<'a>(
        &'a self,
        session: &'a SessionKey,
        user_id: i64,
        from: IpAddr,
    ) -> ShopFuture<'a, Result<ShopSession, ShopFailure>> {
        Box::pin(self.open_at(session, user_id, Some(from)))
    }

    fn balance<'a>(&'a self, session: &'a ShopSession) -> ShopFuture<'a, Result<i64, ShopFailure>> {
        Box::pin(self.balance_of(session))
    }

    fn wallet<'a>(
        &'a self,
        session: &'a ShopSession,
    ) -> ShopFuture<'a, Result<ShopWallet, ShopFailure>> {
        Box::pin(async move {
            let wallet = self
                .shop
                .wallet(session.account)
                .await
                .map_err(|error| unavailable(session.account, "the wallet", &error))?
                .ok_or(ShopFailure::SessionRejected)?;
            let now = self.now(session.account)?;
            Ok(ShopWallet {
                cash: wallet.cash,
                waiting: wallet.waiting,
                premium_days: wallet.premium_ends.map_or(0, |ends| days_until(ends, now)),
            })
        })
    }

    fn favourites<'a>(
        &'a self,
        session: &'a ShopSession,
    ) -> ShopFuture<'a, Result<Vec<CashShopProductId>, ShopFailure>> {
        Box::pin(async move {
            let marked = self.shop.favourites(session.account).await;
            let marked =
                marked.map_err(|error| unavailable(session.account, "the favourites", &error))?;
            Ok(marked.into_iter().map(CashShopProductId).collect())
        })
    }

    fn set_favourite<'a>(
        &'a self,
        session: &'a ShopSession,
        product: CashShopProductId,
        marked: bool,
    ) -> ShopFuture<'a, Result<(), ShopFailure>> {
        Box::pin(async move {
            let product = Self::product(&self.content(), product)?.id;
            let at = self.now(session.account)?;
            self.shop
                .set_favourite(session.account, product.0, marked, at)
                .await
                .map_err(|error| unavailable(session.account, "a favourite", &error))
        })
    }

    fn orders<'a>(
        &'a self,
        session: &'a ShopSession,
    ) -> ShopFuture<'a, Result<Vec<ShopOrder>, ShopFailure>> {
        Box::pin(async move {
            let rows = self
                .shop
                .orders(session.account)
                .await
                .map_err(|error| unavailable(session.account, "the orders", &error))?;
            Ok(rows
                .into_iter()
                .filter_map(|row| {
                    let currency = u8::try_from(row.currency)
                        .ok()
                        .and_then(|v| CashShopCurrency::try_from(v).ok());
                    let Some(currency) = currency else {
                        tracing::warn!(
                            target: subsystem::LOGIN,
                            account_id = session.account.0,
                            order = row.order,
                            currency = row.currency,
                            "web shop order with an unknown currency left out of the orders box"
                        );
                        return None;
                    };
                    let sent = row.gift.as_ref().is_some_and(|gift| gift.sent);
                    // A gift this account sent is the recipient's: no token, and not told whether it was
                    // taken.
                    let delivered_at = row.delivered_at.filter(|_| !sent);
                    let waiting = WaitingOrder {
                        order: row.order,
                        product: CashShopProductId(row.product),
                        reward: row.reward.map(ItemId),
                    };
                    // The order keeps what was sold (G-P4-182), each order its own part (a premium's
                    // order its premiums, a free piece its item); one without lines gives what its
                    // product gives now.
                    let hash = OrderContents::of_lines(&row.lines).map_or_else(
                        || waiting.hash(),
                        |sold| sold.hash(waiting.product, waiting.reward),
                    );
                    let secret = (delivered_at.is_none() && !sent && !row.is_refused)
                        .then(|| {
                            self.key.secret_of(
                                row.order,
                                &hash,
                                session.account,
                                session.session.as_str(),
                            )
                        })
                        .flatten();
                    Some(ShopOrder {
                        order: row.order,
                        product: waiting.product,
                        reward: waiting.reward,
                        premium: row.premium,
                        hash,
                        price: row.price,
                        currency,
                        ordered_at: row.ordered_at,
                        delivered_at,
                        refused: row.is_refused,
                        secret,
                        gift: row.gift.map(|gift| OrderGift {
                            sent: gift.sent,
                            character: gift.character,
                            message: gift.message,
                            given_at: gift.given_at,
                        }),
                    })
                })
                .collect())
        })
    }

    fn buy<'a>(
        &'a self,
        session: &'a ShopSession,
        product: CashShopProductId,
    ) -> ShopFuture<'a, Result<(), ShopFailure>> {
        Box::pin(self.buy_now(session, product))
    }

    fn buy_cart<'a>(
        &'a self,
        session: &'a ShopSession,
        lines: &'a [CartLine],
        confirmed: i64,
    ) -> ShopFuture<'a, Result<(), ShopFailure>> {
        Box::pin(self.buy_lines(session, lines, confirmed))
    }

    fn gift<'a>(
        &'a self,
        session: &'a ShopSession,
        product: CashShopProductId,
        recipient: &'a str,
        message: Option<&'a str>,
    ) -> ShopFuture<'a, Result<(), ShopFailure>> {
        Box::pin(self.give(session, product, recipient, message))
    }

    fn refuse_gift<'a>(
        &'a self,
        session: &'a ShopSession,
        order: i64,
    ) -> ShopFuture<'a, Result<(), ShopFailure>> {
        Box::pin(async move {
            let at = self.now(session.account)?;
            let refusal = crate::account_panel::gift_refusal(
                session.account,
                order,
                AccountEventSource::Game,
                at,
            )
            .ok_or_else(|| unavailable(session.account, "the reason", &"no reason code"))?;
            self.shop
                .refuse_gift(&refusal)
                .await
                .map_err(|error| match error {
                    CashShopError::NotWaiting => ShopFailure::Refused(NOT_WAITING),
                    CashShopError::AccountClosed => ShopFailure::SessionRejected,
                    CashShopError::Db(DbError::CommitUnknown(error)) => {
                        tracing::warn!(target: subsystem::LOGIN, account_id = session.account.0, order, %error, "refusal of a web shop gift not confirmed");
                        ShopFailure::Refused("The refusal was not confirmed. Look at your orders box again.")
                    }
                    error => unavailable(session.account, "the refusal", &error),
                })
        })
    }

    fn gift_order<'a>(
        &'a self,
        session: &'a ShopSession,
        order: i64,
        recipient: &'a str,
        message: Option<&'a str>,
    ) -> ShopFuture<'a, Result<(), ShopFailure>> {
        Box::pin(self.give_waiting(session, order, recipient, message))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_begun_day_of_a_premium_counts_as_a_whole_one() {
        let at = |second| jiff::Timestamp::from_second(second).unwrap();
        for (left, days) in [
            (-1, 0),
            (0, 0),
            (1, 1),
            (86_400, 1),
            (86_401, 2),
            (30 * 86_400, 30),
        ] {
            assert_eq!(
                days_until(at(1_000_000 + left), at(1_000_000)),
                days,
                "{left}"
            );
        }
    }

    /// Every text of this side that reaches the page has its Turkish form there.
    #[test]
    fn every_refusal_is_translated() {
        use ro_login::webshop::texts::Lang;
        let refusals = [
            PurchaseRefusal::NotOnSale,
            PurchaseRefusal::SoldOut,
            PurchaseRefusal::AnimalOwned,
            PurchaseRefusal::BadProduct,
            PurchaseRefusal::Nation,
            PurchaseRefusal::Class,
            PurchaseRefusal::Gender,
            PurchaseRefusal::Level,
            PurchaseRefusal::Cash,
            PurchaseRefusal::ActionPoints,
            PurchaseRefusal::Gold,
            PurchaseRefusal::NotGiftable,
            PurchaseRefusal::WrongCurrency,
            PurchaseRefusal::Busy,
            PurchaseRefusal::NotCommitted,
        ];
        for text in refusals
            .into_iter()
            .map(refusal_text)
            .chain([NO_RECIPIENT])
            .chain(gifts::TEXTS)
        {
            assert_ne!(Lang::Turkish.say(text), text);
            assert_eq!(Lang::English.say(text), text);
        }
    }

    #[test]
    fn only_a_refusal_is_told_as_one() {
        assert_eq!(shop_answer(ShopPurchaseReply::Committed), Ok(()));
        assert_eq!(
            shop_answer(ShopPurchaseReply::Refused(PurchaseRefusal::Gold)),
            Err(ShopFailure::Refused("You do not have enough gold."))
        );
        assert_eq!(
            shop_answer(ShopPurchaseReply::Unknown),
            Err(ShopFailure::OutcomeUnknown)
        );
        assert_eq!(
            shop_answer(ShopPurchaseReply::NotHere),
            Err(ShopFailure::SessionRejected)
        );
    }
}

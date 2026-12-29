//! What the shop needs from World and the database. `ro-login` does not import `ro-game` (R-ARCH-5):
//! the server wiring implements [`ShopGateway`] over World, the instances and `ro_db::PgCashShop`;
//! the tests use a fake.

use std::future::Future;
use std::net::IpAddr;
use std::pin::Pin;

use jiff::Timestamp;
use ro_content::CashShopProductId;
use ro_protocol::enums::CashShopCurrency;
use ro_util::credential::SessionKey;
use ro_util::{AccountId, CharacterId, ItemId};

use super::cart::CartLine;

/// The answer when the prices charged no longer add up to the total the player confirmed (P9-583).
pub const TOTAL_CHANGED_TEXT: &str = "The total changed. Look at your cart again.";

/// A boxed future of the gateway.
pub type ShopFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// A live shop session: the login session, its account and its character in the game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShopSession {
    /// The login session's key (never logged).
    pub session: SessionKey,
    /// The account.
    pub account: AccountId,
    /// The character in the game.
    pub character: CharacterId,
}

/// What makes an order a gift.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderGift {
    /// The account gave it; `false`: it received it.
    pub sent: bool,
    /// The other side's character.
    pub character: String,
    /// The buyer's message.
    pub message: Option<String>,
    /// When it was given away.
    pub given_at: Option<Timestamp>,
}

/// One order of the orders box.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShopOrder {
    /// `cash_shop_order_id`.
    pub order: i64,
    /// The product.
    pub product: CashShopProductId,
    /// A free piece of the premium `product`: its item.
    pub reward: Option<ItemId>,
    /// The order of the premium a free piece came with.
    pub premium: Option<i64>,
    /// What the page hands the game as `HASH`.
    pub hash: String,
    /// What was paid; 0 for a free piece.
    pub price: i64,
    /// In what.
    pub currency: CashShopCurrency,
    /// When it was bought.
    pub ordered_at: Timestamp,
    /// When it was sent into the game; `None` while it waits, and for a gift the account sent (it is not
    /// told whether the gift was taken).
    pub delivered_at: Option<Timestamp>,
    /// A gift its recipient refused: the buyer has the Cash again (K223 (2)).
    pub refused: bool,
    /// The order token the page hands the game (`SECRET`), for a waiting order of this session.
    pub secret: Option<String>,
    /// `None` for an order the account bought for itself.
    pub gift: Option<OrderGift>,
}

/// What the page's header shows of the account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ShopWallet {
    /// The Cash.
    pub cash: i64,
    /// The orders that wait in the orders box.
    pub waiting: i64,
    /// The days its active premium still runs, a begun day as a whole one; 0 without one.
    pub premium_days: u64,
}

/// Why the shop refused a request.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ShopFailure {
    /// The session is not live or is another account's.
    #[error("the session is not live")]
    SessionRejected,
    /// The session is live, but its character is not in the game now (a zone change, for example): the
    /// page stays good for when it is back.
    #[error("the character is not in the game")]
    NotInGame,
    /// The account made too many calls ([`super::calls`]).
    #[error("too many calls")]
    TooManyCalls,
    /// The purchase was refused; the text goes to the page.
    #[error("{0}")]
    Refused(&'static str),
    /// The purchase was refused for this product of the cart; nothing of the cart was bought.
    #[error("{text}")]
    RefusedLine {
        /// The product.
        product: CashShopProductId,
        /// The text for the page.
        text: &'static str,
    },
    /// The purchase may be paid and its order written, or not: the orders box tells.
    #[error("the outcome of the purchase is not known")]
    OutcomeUnknown,
    /// World or the database is unavailable.
    #[error("the shop is unavailable")]
    Unavailable,
}

/// The shop's world and database side.
pub trait ShopGateway: Send + Sync + 'static {
    /// The live session of `session` if its account is `user_id` and its character is in the game.
    fn open<'a>(
        &'a self,
        session: &'a SessionKey,
        user_id: i64,
    ) -> ShopFuture<'a, Result<ShopSession, ShopFailure>>;

    /// [`Self::open`] of a request from `from` (K309 (6)): World answers the session of a GM only at the
    /// address of the GM's login, and a request from elsewhere is refused (`SessionRejected`) and ends the
    /// GM's session. A gateway without the binding checks the session alone.
    fn open_from<'a>(
        &'a self,
        session: &'a SessionKey,
        user_id: i64,
        from: IpAddr,
    ) -> ShopFuture<'a, Result<ShopSession, ShopFailure>> {
        let _ = from;
        self.open(session, user_id)
    }

    /// The account's Cash.
    fn balance<'a>(&'a self, session: &'a ShopSession) -> ShopFuture<'a, Result<i64, ShopFailure>>;

    /// The account's Cash with its waiting orders and premium days.
    fn wallet<'a>(
        &'a self,
        session: &'a ShopSession,
    ) -> ShopFuture<'a, Result<ShopWallet, ShopFailure>>;

    /// The products the account marked with a heart.
    fn favourites<'a>(
        &'a self,
        session: &'a ShopSession,
    ) -> ShopFuture<'a, Result<Vec<CashShopProductId>, ShopFailure>>;

    /// Marks `product` with a heart, or takes the heart away; a second call changes nothing.
    fn set_favourite<'a>(
        &'a self,
        session: &'a ShopSession,
        product: CashShopProductId,
        marked: bool,
    ) -> ShopFuture<'a, Result<(), ShopFailure>>;

    /// The account's orders: the waiting ones first, then the others, newest first.
    fn orders<'a>(
        &'a self,
        session: &'a ShopSession,
    ) -> ShopFuture<'a, Result<Vec<ShopOrder>, ShopFailure>>;

    /// Buys `product` for the session: the checks, then the payment and the order, which waits in
    /// the orders box.
    fn buy<'a>(
        &'a self,
        session: &'a ShopSession,
        product: CashShopProductId,
    ) -> ShopFuture<'a, Result<(), ShopFailure>>;

    /// Buys `lines` of the cart with Rise Cash, all or nothing: one order per piece. `confirmed` is the
    /// total the player confirmed: when the prices charged add up to another (a GM's price edit in
    /// between), nothing is paid and the answer is [`TOTAL_CHANGED_TEXT`] (P9-583).
    fn buy_cart<'a>(
        &'a self,
        session: &'a ShopSession,
        lines: &'a [CartLine],
        confirmed: i64,
    ) -> ShopFuture<'a, Result<(), ShopFailure>>;

    /// Buys `product` with the session's Rise Cash as a gift for the character `recipient`: the
    /// order waits in the orders box of its account.
    fn gift<'a>(
        &'a self,
        session: &'a ShopSession,
        product: CashShopProductId,
        recipient: &'a str,
        message: Option<&'a str>,
    ) -> ShopFuture<'a, Result<(), ShopFailure>>;

    /// Refuses the gift `order` that waits in the session's orders box: its buyer gets the Cash back.
    fn refuse_gift<'a>(
        &'a self,
        session: &'a ShopSession,
        order: i64,
    ) -> ShopFuture<'a, Result<(), ShopFailure>>;

    /// Gives `order`, which waits in the session's own orders box, to the character `recipient`: the
    /// order moves to the box of its account, a premium with its free pieces; nothing more is paid.
    fn gift_order<'a>(
        &'a self,
        session: &'a ShopSession,
        order: i64,
        recipient: &'a str,
        message: Option<&'a str>,
    ) -> ShopFuture<'a, Result<(), ShopFailure>>;
}

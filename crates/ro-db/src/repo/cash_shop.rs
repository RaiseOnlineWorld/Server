//! The web shop's account side (Phase 4 Task 28, K203, K204): the Cash balance (`game.account.cash`),
//! the orders (`game.cash_shop_order`), a purchase paid with Cash, and the admin's give or take of
//! Cash. Each change writes its economy log row (kind 3) in the same database transaction.
//!
//! Cash is not kept in memory (`account.md` decision 8): a purchase spends it with
//! `cash = cash - price WHERE cash >= price`, so two purchases at once cannot both spend the last
//! coin; the stock is lowered the same way (`stock > 0`). The delivery of an order into the game is
//! an item transaction ([`super::item::ShopOrderDelivery`]).
//!
//! A purchase holds one or more lines (the cart, Phase 4 Task 36) and may be a **gift**: the buyer
//! pays, the orders wait in the box of the recipient's account. It is one database transaction, all or
//! nothing. Locks: the buyer's account, then the products by number, so two carts never deadlock.
//!
//! An order keeps what was sold (`game.cash_shop_order_item`, G-P4-182): its lines are copied from the
//! product inside the purchase, and a later change of the product does not reach it. The recipient of a
//! gift may refuse it while it waits ([`PgCashShop::refuse_gift`], K223 (2)).

use std::collections::HashMap;
use std::num::{NonZeroI64, NonZeroU16};

use jiff::Timestamp;
use ro_util::{AccountId, CharacterId};
use sqlx::PgPool;

use super::account_event::{self, AccountEventKind, AccountEventSource, NewAccountEvent};
use super::economy_log::{self, EconomyLogEntry, LogCounterpart, LoggedCurrency, ReasonCode};
use super::timestamp;
use crate::DbError;

/// The delivered orders the box shows at most; every waiting order is shown, so none is ever out of
/// reach.
pub const ORDER_PAGE_LIMIT: i64 = 100;

/// Gifts of one account that may wait for one other account (K223 (2)).
pub const WAITING_GIFTS_LIMIT: i64 = 20;

/// One line of what an order gives, as it was sold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShopOrderLine {
    /// Pieces of an item.
    Item {
        /// The item.
        item_id: i32,
        /// How many.
        count: i32,
        /// Uses each one holds; `None`: the item's own number.
        uses: Option<i32>,
        /// Hours it lasts; `None`: no limit.
        hours: Option<i32>,
        /// Hours the delivered piece stays bound, from the delivery on; 0: not bound (K249, K374 (2)).
        bound_hours: i32,
        /// It may be traded between players once it is not bound (K252).
        is_tradable: bool,
        /// It may ever be sold, by a stall or to an NPC (K255).
        is_sellable: bool,
        /// It may lie in the account's bank (K255).
        is_bankable: bool,
    },
    /// A premium.
    Premium {
        /// `EPremiumType`.
        kind: i16,
        /// How much longer it lasts, in hours.
        hours: i32,
    },
}

/// What makes an order a gift, from the side of the account that reads its box.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShopGift {
    /// The account gave it (`true`: it waits in another account's box) or received it (`false`).
    pub sent: bool,
    /// The other side's character: the named one of a sent gift, the buyer of a received one.
    pub character: String,
    /// The buyer's message.
    pub message: Option<String>,
    /// When it was given away.
    pub given_at: Option<Timestamp>,
}

/// One order an account sees: its own, a gift it received, or a gift it sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShopOrderRow {
    /// `cash_shop_order_id`.
    pub order: i64,
    /// The character that bought it.
    pub character: CharacterId,
    /// `cash_shop_product_id`.
    pub product: i32,
    /// What was paid.
    pub price: i64,
    /// `CashShopCurrency`.
    pub currency: i16,
    /// When it was bought.
    pub ordered_at: Timestamp,
    /// When it was sent into the game; `None` while it waits in the orders box.
    pub delivered_at: Option<Timestamp>,
    /// A gift its recipient refused: the buyer has the Cash again.
    pub is_refused: bool,
    /// What the order gives, as it was sold; only of an order that waits in this account's box.
    pub lines: Vec<ShopOrderLine>,
    /// A free piece of a premium: its item, one of the product's rows; `None` for a bought product.
    pub reward: Option<i32>,
    /// The order of the premium the free piece came with.
    pub premium: Option<i64>,
    /// `None` for an order the account bought for itself.
    pub gift: Option<ShopGift>,
}

/// One line of a purchase: pieces of one product.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CashLine {
    /// `cash_shop_product_id`.
    pub product: i32,
    /// The price of one piece, above 0.
    pub price: NonZeroI64,
    /// How many; each piece is an order of its own.
    pub pieces: NonZeroU16,
    /// The product has a stock.
    pub limited_stock: bool,
    /// The items of a premium's free pieces: each gets an order of its own at price 0, for every piece
    /// of the line (K256 (3)).
    pub rewards: Vec<i32>,
}

/// Who receives a gift.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GiftRecipient {
    /// The account whose orders box gets the orders; not the buyer's.
    pub account: AccountId,
    /// The character the buyer named.
    pub character: CharacterId,
    /// 1 to 200 characters.
    pub message: Option<String>,
}

/// A character a gift can go to, as stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GiftCandidate {
    /// Its account (not closed).
    pub account: AccountId,
    /// The character (not deleted).
    pub character: CharacterId,
    /// `Nation`.
    pub nation: i32,
    /// `Race`.
    pub race: i32,
    /// `PlayerClass`.
    pub class: i32,
    /// The stored level.
    pub level: i32,
}

/// A purchase paid with Cash: one or more lines, for the buyer's own box or as a gift.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CashPurchase {
    /// The paying account.
    pub account: AccountId,
    /// The buyer.
    pub character: CharacterId,
    /// What is bought; at least one line.
    pub lines: Vec<CashLine>,
    /// A gift: who receives it.
    pub recipient: Option<GiftRecipient>,
    /// `CashShopCurrency::Cash` as stored.
    pub currency: i16,
    /// The economy reason of the Cash rows (`ServerEconomyReason::CashShopPurchase`, or
    /// `CashShopGift` with a recipient).
    pub reason: ReasonCode,
    /// The counterpart kind of the Cash rows (`EconomyCounterpartKind::CashShopOrder`): each row names
    /// the order it paid.
    pub counterpart_kind: u8,
    /// Server time (injected clock).
    pub at: Timestamp,
}

/// The refusal of a waiting gift by its recipient (K223 (2)).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GiftRefusal {
    /// The recipient's account.
    pub account: AccountId,
    /// `cash_shop_order_id`.
    pub order: i64,
    /// `CashShopCurrency::RiseCash` as stored: the only currency a gift is paid in.
    pub currency: i16,
    /// The economy reason of the buyer's Cash row (`ServerEconomyReason::CashShopGift`; the change is
    /// a gain, the gift's own row a loss).
    pub reason: ReasonCode,
    /// `EconomyCounterpartKind::CashShopOrder`.
    pub counterpart_kind: u8,
    /// Where it was refused: the panel, or the shop's page in the game.
    pub source: AccountEventSource,
    /// Server time (injected clock).
    pub at: Timestamp,
}

/// Why a purchase was not written; nothing of it was.
#[derive(Debug, thiserror::Error)]
pub enum CashShopError {
    /// The account's Cash does not cover the price (or the take).
    #[error("not enough Cash")]
    NotEnoughCash,
    /// The product's stock does not cover the line.
    #[error("product {0} is sold out")]
    SoldOut(i32),
    /// The purchase has no line.
    #[error("nothing to buy")]
    NothingToBuy,
    /// The gift's recipient is deleted or its account closed.
    #[error("the recipient is gone")]
    RecipientGone,
    /// [`WAITING_GIFTS_LIMIT`] gifts of the buyer wait for the recipient already.
    #[error("too many gifts wait for the recipient")]
    GiftLimit,
    /// The order is no gift that waits for the account.
    #[error("the order is no waiting gift")]
    NotWaiting,
    /// No such character (or account) row.
    #[error("no such character")]
    NoCharacter,
    /// The account that acts is closed or banned (P9-586): a session it still holds changes nothing.
    #[error("the account is closed")]
    AccountClosed,
    /// The database failed.
    #[error(transparent)]
    Db(#[from] DbError),
}

impl From<sqlx::Error> for CashShopError {
    fn from(error: sqlx::Error) -> Self {
        Self::Db(DbError::from(error))
    }
}

/// The web shop's account side on Postgres.
#[derive(Debug, Clone)]
pub struct PgCashShop {
    pub(super) pool: PgPool,
}

impl PgCashShop {
    /// The repository on `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// The Cash of `account`; `None` for an unknown account.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn cash(&self, account: AccountId) -> Result<Option<i64>, DbError> {
        Ok(sqlx::query_scalar!(
            "SELECT cash FROM game.account WHERE account_id = $1",
            account.0
        )
        .fetch_optional(&self.pool)
        .await?)
    }

    /// The box of `account`: every order that waits in it (its own and the gifts it received) first,
    /// then its newest [`ORDER_PAGE_LIMIT`] others (delivered ones and the gifts it sent), each part
    /// newest first.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn orders(&self, account: AccountId) -> Result<Vec<ShopOrderRow>, DbError> {
        let rows = sqlx::query!(
            r#"WITH seen AS (
                   SELECT *, coalesce(recipient_account_id, account_id) = $1
                             AND delivered_at IS NULL AND refused_at IS NULL AS waits
                   FROM game.cash_shop_order
                   WHERE account_id = $1 OR recipient_account_id = $1),
               listed AS (
                   SELECT * FROM seen WHERE waits
                   UNION ALL
                   (SELECT * FROM seen WHERE NOT waits
                    ORDER BY ordered_at DESC, cash_shop_order_id DESC LIMIT $2))
               SELECT o.cash_shop_order_id AS "order!", o.character_id AS "character!",
                      o.cash_shop_product_id AS "product!", o.price AS "price!",
                      o.currency AS "currency!",
                      (extract(epoch FROM o.ordered_at) * 1000000)::bigint AS "ordered_micros!",
                      (extract(epoch FROM o.delivered_at) * 1000000)::bigint AS delivered_micros,
                      o.waits AS "waits!", o.refused_at IS NOT NULL AS "is_refused!",
                      (extract(epoch FROM o.gifted_at) * 1000000)::bigint AS gifted_micros,
                      o.reward_item_id, o.premium_order_id, o.recipient_account_id, o.gift_message,
                      buyer.name AS "buyer!", recipient.name AS "recipient?"
               FROM listed o
               JOIN game.character buyer ON buyer.character_id = o.character_id
               LEFT JOIN game.character recipient
                   ON recipient.character_id = o.recipient_character_id
               ORDER BY o.waits DESC, o.ordered_at DESC, o.cash_shop_order_id DESC"#,
            account.0,
            ORDER_PAGE_LIMIT,
        )
        .fetch_all(&self.pool)
        .await?;
        let waiting: Vec<i64> = rows.iter().filter(|r| r.waits).map(|r| r.order).collect();
        let mut lines = self.lines(&waiting).await?;
        rows.into_iter()
            .map(|r| {
                let given_at = r
                    .gifted_micros
                    .map(|m| timestamp("gifted_at", m))
                    .transpose()?;
                let gift = r.recipient_account_id.map(|recipient| {
                    let sent = recipient != account.0;
                    ShopGift {
                        sent,
                        character: if sent {
                            r.recipient.unwrap_or_default()
                        } else {
                            r.buyer
                        },
                        message: r.gift_message,
                        given_at,
                    }
                });
                Ok(ShopOrderRow {
                    is_refused: r.is_refused,
                    lines: lines.remove(&r.order).unwrap_or_default(),
                    order: r.order,
                    character: CharacterId(r.character),
                    product: r.product,
                    price: r.price,
                    currency: r.currency,
                    ordered_at: timestamp("ordered_at", r.ordered_micros)?,
                    delivered_at: r
                        .delivered_micros
                        .map(|m| timestamp("delivered_at", m))
                        .transpose()?,
                    reward: r.reward_item_id,
                    premium: r.premium_order_id,
                    gift,
                })
            })
            .collect()
    }

    /// The lines of `orders`, by order.
    async fn lines(&self, orders: &[i64]) -> Result<HashMap<i64, Vec<ShopOrderLine>>, DbError> {
        let mut lines: HashMap<i64, Vec<ShopOrderLine>> = HashMap::new();
        if orders.is_empty() {
            return Ok(lines);
        }
        let rows = sqlx::query!(
            "SELECT cash_shop_order_id, item_id, premium_type, item_count, use_count, duration_hours,
                    bound_hours, is_tradable, is_sellable, is_bankable
             FROM game.cash_shop_order_item WHERE cash_shop_order_id = ANY($1::int8[])
             ORDER BY cash_shop_order_id, line",
            orders
        )
        .fetch_all(&self.pool)
        .await?;
        for r in rows {
            let line = match (r.item_id, r.item_count, r.premium_type, r.duration_hours) {
                (Some(item_id), Some(count), None, hours) => ShopOrderLine::Item {
                    item_id,
                    count,
                    uses: r.use_count,
                    hours,
                    bound_hours: r.bound_hours,
                    is_tradable: r.is_tradable,
                    is_sellable: r.is_sellable,
                    is_bankable: r.is_bankable,
                },
                (None, None, Some(kind), Some(hours)) => ShopOrderLine::Premium { kind, hours },
                _ => return Err(DbError::StoredValue("cash_shop_order_item")),
            };
            lines.entry(r.cash_shop_order_id).or_default().push(line);
        }
        Ok(lines)
    }

    /// The recipient refuses a gift that waits in its box: the order is closed and the buyer gets what
    /// it paid back, with a Cash row (a gain; counterpart: the order), in one transaction. A refusal and a send of the same gift at
    /// once: the condition on the order's state lets one of them win.
    ///
    /// Both accounts are locked first, by number, then the order, so refusals, purchases and sends that
    /// cross each other wait instead of deadlocking. The locks let a foreign key pass (`NO KEY`): a
    /// purchase holds its buyer while its order names the recipient.
    ///
    /// # Errors
    /// [`CashShopError::NotWaiting`] for any other order; [`CashShopError::AccountClosed`] when the
    /// recipient's account is closed or banned; [`DbError::CommitUnknown`] when the refusal may stand
    /// although its commit was not confirmed.
    pub async fn refuse_gift(&self, refusal: &GiftRefusal) -> Result<(), CashShopError> {
        let GiftRefusal {
            account,
            order,
            currency,
            reason,
            counterpart_kind,
            source,
            at,
        } = *refusal;
        let mut tx = self.pool.begin().await?;
        // Who paid never changes, so it is read before the locks.
        let buyer = sqlx::query_scalar!(
            "SELECT account_id FROM game.cash_shop_order
             WHERE cash_shop_order_id = $1 AND recipient_account_id = $2",
            order,
            account.0,
        )
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(CashShopError::NotWaiting)?;
        let both = [buyer, account.0];
        sqlx::query_scalar!(
            "SELECT account_id FROM game.account WHERE account_id = ANY($1::int8[])
             ORDER BY account_id FOR NO KEY UPDATE",
            &both[..],
        )
        .fetch_all(&mut *tx)
        .await?;
        // A closed or banned recipient refuses nothing, though a panel session of it may live on (P9-586).
        sqlx::query_scalar!(
            "SELECT account_id FROM game.account WHERE account_id = $1 AND status = 'active'",
            account.0,
        )
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(CashShopError::AccountClosed)?;
        // A premium goes back with its free pieces (K256 (3)), and only while none of them was sent; a piece
        // alone is not refused, as it is not given away alone (`shop_box.rs`). The premium first, then its
        // pieces, the order of the gift away too.
        let group = sqlx::query!(
            r#"SELECT cash_shop_order_id, premium_order_id,
                      delivered_at IS NULL AND refused_at IS NULL AS "waits!"
               FROM game.cash_shop_order
               WHERE recipient_account_id = $2 AND (cash_shop_order_id = $1 OR premium_order_id = $1)
               ORDER BY cash_shop_order_id FOR UPDATE"#,
            order,
            account.0,
        )
        .fetch_all(&mut *tx)
        .await?;
        let is_bought = group
            .iter()
            .any(|r| r.cash_shop_order_id == order && r.premium_order_id.is_none());
        if !is_bought || !group.iter().all(|r| r.waits) {
            return Err(CashShopError::NotWaiting);
        }
        let paid = sqlx::query!(
            "UPDATE game.cash_shop_order
             SET refused_at = TIMESTAMPTZ 'epoch' + $4::bigint * INTERVAL '1 microsecond'
             WHERE cash_shop_order_id = $1 AND recipient_account_id = $2 AND currency = $3
               AND delivered_at IS NULL AND refused_at IS NULL
             RETURNING character_id, price",
            order,
            account.0,
            currency,
            at.as_microsecond(),
        )
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(CashShopError::NotWaiting)?;
        // Its pieces were paid with it: price 0, no Cash row of their own.
        let pieces = sqlx::query!(
            "UPDATE game.cash_shop_order
             SET refused_at = TIMESTAMPTZ 'epoch' + $3::bigint * INTERVAL '1 microsecond'
             WHERE premium_order_id = $1 AND recipient_account_id = $2
               AND delivered_at IS NULL AND refused_at IS NULL",
            order,
            account.0,
            at.as_microsecond(),
        )
        .execute(&mut *tx)
        .await?;
        if usize::try_from(pieces.rows_affected()).ok() != Some(group.len().saturating_sub(1)) {
            return Err(CashShopError::NotWaiting);
        }
        sqlx::query!(
            "UPDATE game.account SET cash = cash + $2 WHERE account_id = $1",
            buyer,
            paid.price,
        )
        .execute(&mut *tx)
        .await?;
        let delta = NonZeroI64::new(paid.price).ok_or(DbError::StoredValue("price"))?;
        economy_log::insert(
            &mut tx,
            CharacterId(paid.character_id),
            at,
            Some(LogCounterpart {
                kind: counterpart_kind,
                id: Some(order),
            }),
            &EconomyLogEntry::Currency {
                currency: LoggedCurrency::Cash,
                delta,
                reason,
            },
        )
        .await?;
        account_event::insert(
            &mut tx,
            &NewAccountEvent {
                account,
                kind: AccountEventKind::GiftRefused,
                source,
                at,
            },
        )
        .await?;
        tx.commit().await.map_err(DbError::commit)?;
        Ok(())
    }

    /// The living character `name` (letters in any case, like the name's unique index) of an account
    /// that is not closed; `None` for any other name.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn gift_candidate(&self, name: &str) -> Result<Option<GiftCandidate>, DbError> {
        Ok(sqlx::query!(
            r#"SELECT c.account_id, c.character_id, c.nation, c.race, c.class, c.level
               FROM game.character c JOIN game.account a ON a.account_id = c.account_id
               WHERE lower(c.name COLLATE "C") = lower($1::text COLLATE "C")
                 AND c.deleted_at IS NULL AND a.status = 'active'"#,
            name
        )
        .fetch_optional(&self.pool)
        .await?
        .map(|r| GiftCandidate {
            account: AccountId(r.account_id),
            character: CharacterId(r.character_id),
            nation: r.nation,
            race: r.race,
            class: r.class,
            level: r.level,
        }))
    }

    /// Writes `purchase` in one transaction, all or nothing: the Cash of every line, the stocks, and
    /// for each piece its order row and its Cash row; a premium's free pieces get their orders with it. The
    /// numbers of the bought orders, without the free pieces'.
    ///
    /// # Errors
    /// [`CashShopError`]; nothing was written, but for [`CashShopError::Db`], whose commit may stand.
    pub async fn buy_with_cash(&self, purchase: &CashPurchase) -> Result<Vec<i64>, CashShopError> {
        if purchase.lines.is_empty() {
            return Err(CashShopError::NothingToBuy);
        }
        let total = purchase
            .lines
            .iter()
            .try_fold(0_i64, |sum, line| {
                line.price
                    .get()
                    .checked_mul(i64::from(line.pieces.get()))
                    .and_then(|cost| sum.checked_add(cost))
            })
            .ok_or(CashShopError::NotEnoughCash)?;
        let mut lines: Vec<&CashLine> = purchase.lines.iter().collect();
        lines.sort_by_key(|line| line.product);
        let mut tx = self.pool.begin().await?;
        let paid = sqlx::query!(
            "UPDATE game.account SET cash = cash - $2 WHERE account_id = $1 AND cash >= $2",
            purchase.account.0,
            total,
        )
        .execute(&mut *tx)
        .await?;
        if paid.rows_affected() != 1 {
            return Err(CashShopError::NotEnoughCash);
        }
        if let Some(recipient) = &purchase.recipient {
            if !recipient_alive(&mut tx, recipient).await? {
                return Err(CashShopError::RecipientGone);
            }
            // The buyer's row is locked above, so its purchases count each other.
            let waiting = sqlx::query_scalar!(
                r#"SELECT count(*) AS "waiting!" FROM game.cash_shop_order
                   WHERE account_id = $1 AND recipient_account_id = $2
                     AND delivered_at IS NULL AND refused_at IS NULL
                     AND premium_order_id IS NULL"#,
                purchase.account.0,
                recipient.account.0,
            )
            .fetch_one(&mut *tx)
            .await?;
            let pieces: i64 = lines.iter().map(|line| i64::from(line.pieces.get())).sum();
            if waiting.saturating_add(pieces) > WAITING_GIFTS_LIMIT {
                return Err(CashShopError::GiftLimit);
            }
        }
        let mut orders = Vec::new();
        for line in lines {
            if line.limited_stock {
                let taken = sqlx::query!(
                    "UPDATE content.cash_shop_product SET stock = stock - $2
                     WHERE cash_shop_product_id = $1 AND stock >= $2",
                    line.product,
                    i32::from(line.pieces.get()),
                )
                .execute(&mut *tx)
                .await?;
                if taken.rows_affected() != 1 {
                    return Err(CashShopError::SoldOut(line.product));
                }
            }
            for _ in 0..line.pieces.get() {
                orders.push(insert_order(&mut tx, purchase, line).await?);
            }
        }
        tx.commit().await?;
        Ok(orders)
    }

    /// Gives (or, negative, takes) `delta` Cash to the account of `character` with its Cash row
    /// (`reason`, counterpart `counterpart`); never below 0. The account and its new balance.
    ///
    /// # Errors
    /// [`CashShopError::NotEnoughCash`] for a take beyond the balance,
    /// [`CashShopError::NoCharacter`] for an unknown or deleted character,
    /// [`DbError::CommitUnknown`] when the change may stand although its commit was not confirmed.
    pub async fn give_cash(
        &self,
        character: CharacterId,
        delta: NonZeroI64,
        reason: ReasonCode,
        counterpart: LogCounterpart,
        at: Timestamp,
    ) -> Result<(AccountId, i64), CashShopError> {
        let mut tx = self.pool.begin().await?;
        let account = sqlx::query_scalar!(
            "SELECT account_id FROM game.character WHERE character_id = $1 AND deleted_at IS NULL",
            character.0
        )
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(CashShopError::NoCharacter)?;
        let balance = sqlx::query_scalar!(
            "UPDATE game.account SET cash = cash + $2
             WHERE account_id = $1 AND cash + $2 >= 0 RETURNING cash",
            account,
            delta.get(),
        )
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(CashShopError::NotEnoughCash)?;
        economy_log::insert(
            &mut tx,
            character,
            at,
            Some(counterpart),
            &EconomyLogEntry::Currency {
                currency: LoggedCurrency::Cash,
                delta,
                reason,
            },
        )
        .await?;
        tx.commit().await.map_err(DbError::commit)?;
        Ok((AccountId(account), balance))
    }
}

/// Copies what each order of `order` gives, as its product gives it now, into its lines: the order itself
/// and the orders of its free pieces (K256 (3)). The order of a free piece gets its item alone, the order
/// of a premium its premiums alone (its items are its pieces), any other order every item of its product;
/// the items by number, then the premiums by kind. An item's line keeps the rules of the product's row
/// (`bound_hours` and the three limits, K374 (2)); a premium's line has the columns' defaults.
pub(super) async fn write_lines(
    tx: &mut sqlx::PgConnection,
    order: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO game.cash_shop_order_item
             (cash_shop_order_id, line, item_id, premium_type, item_count, use_count, duration_hours,
              bound_hours, is_tradable, is_sellable, is_bankable)
         SELECT g.cash_shop_order_id,
                row_number() OVER (PARTITION BY g.cash_shop_order_id
                                   ORDER BY g.premium_type NULLS FIRST, g.item_id),
                g.item_id, g.premium_type, g.item_count, g.use_count, g.duration_hours,
                g.bound_hours, g.is_tradable, g.is_sellable, g.is_bankable
         FROM (SELECT o.cash_shop_order_id, i.item_id, NULL::smallint AS premium_type, i.item_count,
                      i.use_count, i.duration_hours, i.bound_hours, i.is_tradable, i.is_sellable,
                      i.is_bankable
               FROM game.cash_shop_order o
               JOIN content.cash_shop_product_item i USING (cash_shop_product_id)
               WHERE (o.cash_shop_order_id = $1 OR o.premium_order_id = $1)
                 AND (i.item_id = o.reward_item_id
                      OR (o.reward_item_id IS NULL
                          AND NOT EXISTS (SELECT 1 FROM content.cash_shop_product_premium p
                                          WHERE p.cash_shop_product_id = o.cash_shop_product_id)))
               UNION ALL
               SELECT o.cash_shop_order_id, NULL, p.premium_type, NULL, NULL, p.duration_hours,
                      0, true, true, true
               FROM game.cash_shop_order o
               JOIN content.cash_shop_product_premium p USING (cash_shop_product_id)
               WHERE (o.cash_shop_order_id = $1 OR o.premium_order_id = $1)
                 AND o.reward_item_id IS NULL) g",
        order,
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// Whether `recipient` still is a living character of its account, which is not closed.
pub(super) async fn recipient_alive(
    tx: &mut sqlx::PgConnection,
    recipient: &GiftRecipient,
) -> Result<bool, sqlx::Error> {
    let alive = sqlx::query_scalar!(
        r#"SELECT count(*) AS "alive!"
                   FROM game.character c JOIN game.account a ON a.account_id = c.account_id
                   WHERE c.character_id = $1 AND c.account_id = $2 AND c.deleted_at IS NULL
                     AND a.status = 'active'"#,
        recipient.character.0,
        recipient.account.0,
    )
    .fetch_one(&mut *tx)
    .await?;
    Ok(alive == 1)
}

/// One piece of `line`: its order row, the orders of its free pieces, the lines of all of them and its
/// Cash row. The order's number.
async fn insert_order(
    tx: &mut sqlx::PgConnection,
    purchase: &CashPurchase,
    line: &CashLine,
) -> Result<i64, CashShopError> {
    let recipient = purchase.recipient.as_ref();
    let order = sqlx::query_scalar!(
        "INSERT INTO game.cash_shop_order
             (account_id, character_id, cash_shop_product_id, price, currency, ordered_at,
              recipient_account_id, recipient_character_id, gift_message, gifted_at)
         VALUES ($1, $2, $3, $4, $5, TIMESTAMPTZ 'epoch' + $6::bigint * INTERVAL '1 microsecond',
                 $7, $8, $9,
                 CASE WHEN $7::bigint IS NOT NULL
                      THEN TIMESTAMPTZ 'epoch' + $6::bigint * INTERVAL '1 microsecond' END)
         RETURNING cash_shop_order_id",
        purchase.account.0,
        purchase.character.0,
        line.product,
        line.price.get(),
        purchase.currency,
        purchase.at.as_microsecond(),
        recipient.map(|r| r.account.0),
        recipient.map(|r| r.character.0),
        recipient.and_then(|r| r.message.as_deref()),
    )
    .fetch_one(&mut *tx)
    .await?;
    super::shop_box::insert_rewards(tx, order, &line.rewards).await?;
    write_lines(&mut *tx, order).await?;
    let spent = line
        .price
        .get()
        .checked_neg()
        .and_then(NonZeroI64::new)
        .ok_or(CashShopError::NotEnoughCash)?;
    economy_log::insert(
        &mut *tx,
        purchase.character,
        purchase.at,
        Some(LogCounterpart {
            kind: purchase.counterpart_kind,
            id: Some(order),
        }),
        &EconomyLogEntry::Currency {
            currency: LoggedCurrency::Cash,
            delta: spent,
            reason: purchase.reason,
        },
    )
    .await?;
    Ok(order)
}

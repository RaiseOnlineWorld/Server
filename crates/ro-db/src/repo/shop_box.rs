//! The orders box side of the web shop (Phase 4 Task 28, the official shop's "my purchases" window):
//! what the header shows of an account ([`PgCashShop::wallet`]) and giving a waiting order away
//! ([`PgCashShop::give_waiting_order`]).
//!
//! An order that waits can be sent into the game ([`super::item::ShopOrderDelivery`]) and given away at
//! the same moment. Both are one conditional update of the same row (`delivered_at IS NULL`, and the
//! box's account), so exactly one of them happens: the second finds the row changed and is refused.
//!
//! **A premium and its free pieces** (K256 (3)) are orders of their own: each is sent into the game alone.
//! They are given away together and only while none of them was sent; a free piece alone is not given.
//!
//! The account's favourites ([`PgCashShop::favourites`]) are kept here too (K256 (4)).

use jiff::Timestamp;
use ro_util::{AccountId, CharacterId};

use super::cash_shop::{GiftRecipient, PgCashShop, recipient_alive};
use super::economy_log::{self, ReasonCode};
use super::timestamp;
use crate::DbError;

/// What the shop's header shows of an account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShopWallet {
    /// The Cash.
    pub cash: i64,
    /// The orders that wait in its box: its own and the gifts it received.
    pub waiting: i64,
    /// The end of its active premium, which may be past; `None` without an active one.
    pub premium_ends: Option<Timestamp>,
}

/// A waiting order given away.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderGiftRecord {
    /// The account whose box it waits in; it bought the order for itself.
    pub account: AccountId,
    /// The character that gives it (the log row's).
    pub character: CharacterId,
    /// `cash_shop_order_id`; a premium's own order stands for its free pieces too.
    pub order: i64,
    /// Who receives it.
    pub recipient: GiftRecipient,
    /// The economy reason (`ServerEconomyReason::CashShopGift`).
    pub reason: ReasonCode,
    /// The counterpart kind of the log rows (`EconomyCounterpartKind::CashShopOrder`).
    pub counterpart_kind: u8,
    /// Server time (injected clock).
    pub at: Timestamp,
}

/// Why a waiting order was not given away; nothing changed, but for [`OrderGiftError::Db`], whose
/// commit may stand.
#[derive(Debug, thiserror::Error)]
pub enum OrderGiftError {
    /// The account has no such order waiting: sent into the game, given away already, a gift it
    /// received, another account's, or none at all.
    #[error("the order does not wait in the account's own box")]
    NotWaiting,
    /// A free piece of the premium was sent into the game, so the premium stays (`guessed`).
    #[error("a piece of the premium was sent already")]
    PartlySent,
    /// The recipient is deleted or its account closed.
    #[error("the recipient is gone")]
    RecipientGone,
    /// The database failed.
    #[error(transparent)]
    Db(#[from] DbError),
}

impl From<sqlx::Error> for OrderGiftError {
    fn from(error: sqlx::Error) -> Self {
        Self::Db(DbError::from(error))
    }
}

impl PgCashShop {
    /// The wallet of `account`; `None` for an unknown account.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn wallet(&self, account: AccountId) -> Result<Option<ShopWallet>, DbError> {
        let row = sqlx::query!(
            r#"SELECT a.cash,
                      (SELECT count(*) FROM game.cash_shop_order o
                       WHERE (o.account_id = $1 OR o.recipient_account_id = $1)
                         AND coalesce(o.recipient_account_id, o.account_id) = $1
                         AND o.delivered_at IS NULL AND o.refused_at IS NULL) AS "waiting!",
                      (SELECT (extract(epoch FROM p.expires_at) * 1000000)::bigint
                       FROM game.account_premium p
                       WHERE p.account_id = $1 AND p.is_active) AS premium_micros
               FROM game.account a WHERE a.account_id = $1"#,
            account.0
        )
        .fetch_optional(&self.pool)
        .await?;
        row.map(|r| {
            Ok(ShopWallet {
                cash: r.cash,
                waiting: r.waiting,
                premium_ends: r
                    .premium_micros
                    .map(|m| timestamp("expires_at", m))
                    .transpose()?,
            })
        })
        .transpose()
    }

    /// Gives the waiting order of `gift`, which its account bought for itself, to the recipient: from
    /// then on it waits in the box of the recipient's account only. A premium takes its free pieces
    /// along. The payment stays as it is; each order that moved gets a row in the economy log.
    ///
    /// # Errors
    /// [`OrderGiftError`].
    pub async fn give_waiting_order(&self, gift: &OrderGiftRecord) -> Result<(), OrderGiftError> {
        let recipient = &gift.recipient;
        if recipient.account == gift.account {
            return Err(OrderGiftError::NotWaiting);
        }
        let mut tx = self.pool.begin().await?;
        if !recipient_alive(&mut tx, recipient).await? {
            return Err(OrderGiftError::RecipientGone);
        }
        // The premium before its pieces, always in this order, so two gifts at once do not wait for
        // each other in a circle. The locked rows are read as they are after the wait.
        let rows = sqlx::query!(
            r#"SELECT cash_shop_order_id, premium_order_id,
                      delivered_at IS NULL AND recipient_account_id IS NULL AS "waits!"
               FROM game.cash_shop_order
               WHERE account_id = $2 AND (cash_shop_order_id = $1 OR premium_order_id = $1)
               ORDER BY cash_shop_order_id FOR UPDATE"#,
            gift.order,
            gift.account.0,
        )
        .fetch_all(&mut *tx)
        .await?;
        let bought = rows
            .iter()
            .any(|r| r.cash_shop_order_id == gift.order && r.premium_order_id.is_none() && r.waits);
        if !bought {
            return Err(OrderGiftError::NotWaiting);
        }
        if !rows.iter().all(|r| r.waits) {
            return Err(OrderGiftError::PartlySent);
        }
        for row in &rows {
            let message = recipient
                .message
                .as_deref()
                .filter(|_| row.cash_shop_order_id == gift.order);
            let given = sqlx::query!(
                "UPDATE game.cash_shop_order
                 SET recipient_account_id = $2, recipient_character_id = $3, gift_message = $4,
                     gifted_at = TIMESTAMPTZ 'epoch' + $5::bigint * INTERVAL '1 microsecond'
                 WHERE cash_shop_order_id = $1
                   AND recipient_account_id IS NULL AND delivered_at IS NULL",
                row.cash_shop_order_id,
                recipient.account.0,
                recipient.character.0,
                message,
                gift.at.as_microsecond(),
            )
            .execute(&mut *tx)
            .await?;
            if given.rows_affected() != 1 {
                return Err(OrderGiftError::NotWaiting);
            }
            economy_log::insert_order_given(
                &mut tx,
                gift.character,
                gift.at,
                gift.reason,
                gift.counterpart_kind,
                row.cash_shop_order_id,
            )
            .await?;
        }
        tx.commit().await.map_err(DbError::commit)?;
        Ok(())
    }

    /// The products `account` marked with a heart, by number.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn favourites(&self, account: AccountId) -> Result<Vec<i32>, DbError> {
        Ok(sqlx::query_scalar!(
            "SELECT cash_shop_product_id FROM game.account_cash_shop_favourite
             WHERE account_id = $1 ORDER BY cash_shop_product_id",
            account.0
        )
        .fetch_all(&self.pool)
        .await?)
    }

    /// Marks `product` as a favourite of `account`, or takes the mark away. A second call changes
    /// nothing.
    ///
    /// # Errors
    /// [`DbError`], also for an unknown product.
    pub async fn set_favourite(
        &self,
        account: AccountId,
        product: i32,
        marked: bool,
        at: Timestamp,
    ) -> Result<(), DbError> {
        if marked {
            sqlx::query!(
                "INSERT INTO game.account_cash_shop_favourite
                     (account_id, cash_shop_product_id, added_at)
                 VALUES ($1, $2, TIMESTAMPTZ 'epoch' + $3::bigint * INTERVAL '1 microsecond')
                 ON CONFLICT (account_id, cash_shop_product_id) DO NOTHING",
                account.0,
                product,
                at.as_microsecond(),
            )
            .execute(&self.pool)
            .await?;
        } else {
            sqlx::query!(
                "DELETE FROM game.account_cash_shop_favourite
                 WHERE account_id = $1 AND cash_shop_product_id = $2",
                account.0,
                product,
            )
            .execute(&self.pool)
            .await?;
        }
        Ok(())
    }
}

/// Writes the orders of the free pieces `rewards` (their items) of the premium order `order`, in its
/// transaction: price 0, the same box, buyer and time.
pub(super) async fn insert_rewards(
    tx: &mut sqlx::PgConnection,
    order: i64,
    rewards: &[i32],
) -> Result<(), sqlx::Error> {
    if rewards.is_empty() {
        return Ok(());
    }
    let written = sqlx::query!(
        "INSERT INTO game.cash_shop_order
             (account_id, character_id, cash_shop_product_id, price, currency, ordered_at,
              recipient_account_id, recipient_character_id, gifted_at, premium_order_id,
              reward_item_id)
         SELECT o.account_id, o.character_id, o.cash_shop_product_id, 0, o.currency, o.ordered_at,
                o.recipient_account_id, o.recipient_character_id, o.gifted_at,
                o.cash_shop_order_id, piece.item_id
         FROM game.cash_shop_order o, unnest($2::integer[]) AS piece(item_id)
         WHERE o.cash_shop_order_id = $1",
        order,
        rewards,
    )
    .execute(&mut *tx)
    .await?;
    if usize::try_from(written.rows_affected()).ok() == Some(rewards.len()) {
        Ok(())
    } else {
        Err(sqlx::Error::RowNotFound)
    }
}

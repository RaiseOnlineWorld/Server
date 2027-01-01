//! The account web panel's database side (Phase 8 Task 12; K193 (2), K203, K223 (2), K233 (3)): what the
//! owner of an account reads, and the changes of its two passwords and of its two-factor authentication
//! ([`two_factor`], K412 (2)).
//!
//! Every change locks the account's row first, is conditional on what the caller judged (the hash it
//! verified, the state of the reset) and writes its event ([`super::account_event`]) in the same
//! transaction. A commit whose answer is lost is [`DbError::CommitUnknown`]: the change may stand.

mod two_factor;

use jiff::Timestamp;
use ro_util::{AccountId, CharacterId};
use sqlx::PgPool;

use super::account_email::{EMAIL_KEY, RegisterError};
use super::account_event::{self, AccountEventKind, AccountEventSource, NewAccountEvent};
use super::premium::{self, AccountPremium};
use super::seal_reset::{DECIDING, SealReset};
use super::{timestamp, violated_constraint};
use crate::DbError;
use crate::password::PasswordHash;

pub use two_factor::{GmTwoFactorError, GmTwoFactorOff, TwoFactor};

/// Orders on one page of the panel.
pub const PANEL_ORDERS_PER_PAGE: i64 = 50;

/// An account as the panel shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanelAccount {
    /// It may log in (`status`).
    pub is_active: bool,
    /// Its Rise Cash.
    pub cash: i64,
    /// It has an item protection password.
    pub has_seal_password: bool,
    /// It has an e-mail address (K309 (4)). Only whether: the address is personal data.
    pub has_email: bool,
    /// Its living characters, in slot order, as last saved.
    pub characters: Vec<PanelCharacter>,
    /// Its premiums, ended ones included.
    pub premiums: Vec<AccountPremium>,
}

/// A character as the panel shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanelCharacter {
    /// The name.
    pub name: String,
    /// The level.
    pub level: i32,
    /// The carried gold.
    pub gold: i64,
    /// The Action Points.
    pub action_points: i32,
}

/// Where an order stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderState {
    /// It waits in the orders box.
    Waiting,
    /// It was sent into the game.
    Delivered,
    /// A gift its recipient refused: the buyer has the Cash again.
    Refused,
}

/// The other side of a gift.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanelGift {
    /// The account gave it; `false`: it received it.
    pub sent: bool,
    /// The other side's character.
    pub character: String,
    /// The buyer's message.
    pub message: Option<String>,
}

/// An order of the account: its own, a gift it gave or one it received.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanelOrder {
    /// `cash_shop_order_id`.
    pub order: i64,
    /// The product's name.
    pub product: String,
    /// What was paid.
    pub price: i64,
    /// `CashShopCurrency`.
    pub currency: i16,
    /// When it was bought.
    pub ordered_at: Timestamp,
    /// Where it stands.
    pub state: OrderState,
    /// `None` for an order the account bought for itself.
    pub gift: Option<PanelGift>,
}

/// Why a change of a password or of a reset was not written. Nothing of it was, but after
/// [`DbError::CommitUnknown`].
#[derive(Debug, thiserror::Error)]
pub enum PanelError {
    /// The account is gone or closed, or its password is not the judged one any more.
    #[error("the account is not what it was")]
    Stale,
    /// The protection password is not the judged one any more: another change was written first. The
    /// account stays as it is (K374 (3)).
    #[error("the protection password changed meanwhile")]
    SealChangedMeanwhile,
    /// The account has no item protection password.
    #[error("the account has no protection password")]
    NoSealPassword,
    /// The two-factor authentication is not in the state the change needs (K412 (2)): on for a setup or
    /// an enable, off for switching off, or another pending secret than the verified one.
    #[error("the two-factor authentication is in another state")]
    TwoFactorChanged,
    /// The reset does not stand where the change needs it.
    #[error("the reset of the protection password is in another state")]
    Reset(SealReset),
    /// The database failed.
    #[error(transparent)]
    Db(#[from] DbError),
}

impl From<sqlx::Error> for PanelError {
    fn from(error: sqlx::Error) -> Self {
        Self::Db(DbError::from(error))
    }
}

/// The account web panel on Postgres.
#[derive(Debug, Clone)]
pub struct PgAccountPanel {
    pool: PgPool,
}

/// The hash of the protection password of `account`, whose row stays locked until the transaction ends.
async fn lock_active(
    tx: &mut sqlx::PgConnection,
    account: AccountId,
) -> Result<Option<String>, PanelError> {
    sqlx::query_scalar!(
        "SELECT seal_password_hash FROM game.account
         WHERE account_id = $1 AND status = 'active' FOR NO KEY UPDATE",
        account.0
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(PanelError::Stale)
}

async fn reset_state(
    conn: &mut sqlx::PgConnection,
    account: AccountId,
    now: Timestamp,
) -> Result<SealReset, DbError> {
    let kinds = DECIDING.map(AccountEventKind::code);
    // By number, not by time: the rows are written under the account's lock, so the newest number is
    // the newest event, whatever the clock did.
    let newest = sqlx::query!(
        r#"SELECT kind, (extract(epoch FROM occurred_at) * 1000000)::bigint AS "at_micros!"
           FROM game.account_event WHERE account_id = $1 AND kind = ANY($2::int2[])
           ORDER BY account_event_id DESC LIMIT 1"#,
        account.0,
        &kinds[..],
    )
    .fetch_optional(&mut *conn)
    .await?;
    let newest = newest
        .map(|row| {
            let kind = AccountEventKind::from_code(row.kind)
                .ok_or(DbError::StoredValue("account_event.kind"))?;
            Ok::<_, DbError>((kind, timestamp("occurred_at", row.at_micros)?))
        })
        .transpose()?;
    Ok(SealReset::of(newest, now))
}

/// Writes the panel's event `kind`.
async fn note(
    tx: &mut sqlx::PgConnection,
    account: AccountId,
    kind: AccountEventKind,
    at: Timestamp,
) -> Result<(), DbError> {
    let event = NewAccountEvent {
        account,
        kind,
        source: AccountEventSource::Panel,
        at,
    };
    account_event::insert(tx, &event).await
}

async fn commit(tx: sqlx::Transaction<'_, sqlx::Postgres>) -> Result<(), PanelError> {
    Ok(tx.commit().await.map_err(DbError::commit)?)
}

/// Stores `new` as the protection password with the event `kind`, and commits.
async fn store_seal(
    mut tx: sqlx::Transaction<'_, sqlx::Postgres>,
    account: AccountId,
    new: &PasswordHash,
    kind: AccountEventKind,
    at: Timestamp,
) -> Result<(), PanelError> {
    sqlx::query!(
        "UPDATE game.account SET seal_password_hash = $2 WHERE account_id = $1",
        account.0,
        new.as_str(),
    )
    .execute(&mut *tx)
    .await?;
    note(&mut tx, account, kind, at).await?;
    commit(tx).await
}

impl PgAccountPanel {
    /// The panel on `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// The pool, for the address's queries ([`super::account_email`]).
    pub(super) fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// What the panel shows of `account`; `None` for an unknown one.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn account(&self, account: AccountId) -> Result<Option<PanelAccount>, DbError> {
        let mut conn = self.pool.acquire().await?;
        let Some(row) = sqlx::query!(
            r#"SELECT status, cash, seal_password_hash IS NOT NULL AS "has_seal_password!"
               FROM game.account WHERE account_id = $1"#,
            account.0
        )
        .fetch_optional(&mut *conn)
        .await?
        else {
            return Ok(None);
        };
        let characters = sqlx::query_as!(
            PanelCharacter,
            "SELECT name, level, gold, action_points FROM game.character
             WHERE account_id = $1 AND deleted_at IS NULL ORDER BY slot",
            account.0
        )
        .fetch_all(&mut *conn)
        .await?;
        let premiums = premium::fetch(&mut conn, account.0).await?;
        // A runtime query of its own (K309 (4)), so the checked one above keeps its offline data.
        let has_email = sqlx::query_scalar::<_, bool>(
            "SELECT email IS NOT NULL FROM game.account WHERE account_id = $1",
        )
        .bind(account.0)
        .fetch_one(&mut *conn)
        .await?;
        Ok(Some(PanelAccount {
            is_active: row.status == "active",
            cash: row.cash,
            has_seal_password: row.has_seal_password,
            has_email,
            characters,
            premiums,
        }))
    }

    /// Page `page` (from 0) of the orders of `account`, newest first, and whether another one follows.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn orders(
        &self,
        account: AccountId,
        page: u16,
    ) -> Result<(Vec<PanelOrder>, bool), DbError> {
        let skipped = i64::from(page).saturating_mul(PANEL_ORDERS_PER_PAGE);
        self.listed(account, false, PANEL_ORDERS_PER_PAGE, skipped)
            .await
    }

    /// The gifts that wait for `account`, newest first, and whether there are more.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn waiting_gifts(
        &self,
        account: AccountId,
    ) -> Result<(Vec<PanelOrder>, bool), DbError> {
        self.listed(account, true, PANEL_ORDERS_PER_PAGE, 0).await
    }

    async fn listed(
        &self,
        account: AccountId,
        only_waiting_gifts: bool,
        limit: i64,
        skipped: i64,
    ) -> Result<(Vec<PanelOrder>, bool), DbError> {
        let rows = sqlx::query!(
            r#"SELECT o.cash_shop_order_id, p.name AS product, o.price, o.currency,
                      (extract(epoch FROM o.ordered_at) * 1000000)::bigint AS "ordered_micros!",
                      o.delivered_at IS NOT NULL AS "is_delivered!",
                      o.refused_at IS NOT NULL AS "is_refused!",
                      o.recipient_account_id, o.gift_message,
                      buyer.name AS buyer, recipient.name AS "recipient?"
               FROM game.cash_shop_order o
               JOIN content.cash_shop_product p USING (cash_shop_product_id)
               JOIN game.character buyer ON buyer.character_id = o.character_id
               LEFT JOIN game.character recipient
                   ON recipient.character_id = o.recipient_character_id
               WHERE (o.recipient_account_id = $1
                      OR (o.account_id = $1 AND NOT $2::boolean))
                 AND (NOT $2::boolean OR (o.delivered_at IS NULL AND o.refused_at IS NULL))
               ORDER BY o.ordered_at DESC, o.cash_shop_order_id DESC LIMIT $3 OFFSET $4"#,
            account.0,
            only_waiting_gifts,
            limit.saturating_add(1),
            skipped,
        )
        .fetch_all(&self.pool)
        .await?;
        let wanted = usize::try_from(limit).unwrap_or(usize::MAX);
        let is_more = rows.len() > wanted;
        let orders = rows
            .into_iter()
            .take(wanted)
            .map(|r| {
                let gift = r.recipient_account_id.map(|recipient| {
                    let sent = recipient != account.0;
                    PanelGift {
                        sent,
                        character: if sent {
                            r.recipient.unwrap_or_default()
                        } else {
                            r.buyer
                        },
                        message: r.gift_message,
                    }
                });
                Ok(PanelOrder {
                    order: r.cash_shop_order_id,
                    product: r.product,
                    price: r.price,
                    currency: r.currency,
                    ordered_at: timestamp("ordered_at", r.ordered_micros)?,
                    state: match (r.is_delivered, r.is_refused) {
                        (true, _) => OrderState::Delivered,
                        (false, true) => OrderState::Refused,
                        (false, false) => OrderState::Waiting,
                    },
                    gift,
                })
            })
            .collect::<Result<Vec<_>, DbError>>()?;
        Ok((orders, is_more))
    }

    /// The stored hash of the protection password of `account`; `None` without one.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn seal_password(&self, account: AccountId) -> Result<Option<PasswordHash>, DbError> {
        sqlx::query_scalar!(
            "SELECT seal_password_hash FROM game.account WHERE account_id = $1",
            account.0
        )
        .fetch_optional(&self.pool)
        .await?
        .flatten()
        .map(PasswordHash::new)
        .transpose()
        .map_err(|_| DbError::StoredValue("seal_password_hash"))
    }

    /// Where the reset of the protection password of `account` stands at `now`.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn seal_reset(
        &self,
        account: AccountId,
        now: Timestamp,
    ) -> Result<SealReset, DbError> {
        let mut conn = self.pool.acquire().await?;
        reset_state(&mut conn, account, now).await
    }

    /// The reset of the account `character` belongs to.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn seal_reset_of_character(
        &self,
        character: CharacterId,
        now: Timestamp,
    ) -> Result<SealReset, DbError> {
        let mut conn = self.pool.acquire().await?;
        let account = sqlx::query_scalar!(
            "SELECT account_id FROM game.character WHERE character_id = $1",
            character.0
        )
        .fetch_optional(&mut *conn)
        .await?;
        match account {
            Some(account) => reset_state(&mut conn, AccountId(account), now).await,
            None => Ok(SealReset::None),
        }
    }

    /// Replaces the protection password whose hash is `old` (judged by the caller) by `new`. A reset
    /// that runs ends.
    ///
    /// # Errors
    /// [`PanelError::SealChangedMeanwhile`] when another hash was written since `old` was read (K374
    /// (3)); [`PanelError::Stale`] when the account is gone or closed or has no protection password;
    /// [`PanelError::Db`].
    pub async fn change_seal_password(
        &self,
        account: AccountId,
        old: &PasswordHash,
        new: &PasswordHash,
        at: Timestamp,
    ) -> Result<(), PanelError> {
        let mut tx = self.pool.begin().await?;
        match lock_active(&mut tx, account).await? {
            Some(stored) if stored == old.as_str() => {}
            Some(_) => return Err(PanelError::SealChangedMeanwhile),
            None => return Err(PanelError::Stale),
        }
        store_seal(tx, account, new, AccountEventKind::SealPasswordChanged, at).await
    }

    /// Asks for the reset of the protection password ([`super::seal_reset`]).
    ///
    /// # Errors
    /// [`PanelError::NoSealPassword`], [`PanelError::Reset`] while one runs or is barred, and the
    /// others.
    pub async fn request_seal_reset(
        &self,
        account: AccountId,
        at: Timestamp,
    ) -> Result<(), PanelError> {
        let mut tx = self.pool.begin().await?;
        if lock_active(&mut tx, account).await?.is_none() {
            return Err(PanelError::NoSealPassword);
        }
        match reset_state(&mut tx, account, at).await? {
            SealReset::None => {}
            other => return Err(PanelError::Reset(other)),
        }
        note(&mut tx, account, AccountEventKind::SealResetRequested, at).await?;
        commit(tx).await
    }

    /// Stops the reset that runs.
    ///
    /// # Errors
    /// [`PanelError::Reset`] when none runs, and the others.
    pub async fn stop_seal_reset(
        &self,
        account: AccountId,
        at: Timestamp,
    ) -> Result<(), PanelError> {
        let mut tx = self.pool.begin().await?;
        lock_active(&mut tx, account).await?;
        let state = reset_state(&mut tx, account, at).await?;
        if !state.is_running() {
            return Err(PanelError::Reset(state));
        }
        note(&mut tx, account, AccountEventKind::SealResetStopped, at).await?;
        commit(tx).await
    }

    /// Ends an open reset with the new protection password.
    ///
    /// # Errors
    /// [`PanelError::Reset`] unless it is [`SealReset::Open`], and the others.
    pub async fn finish_seal_reset(
        &self,
        account: AccountId,
        new: &PasswordHash,
        at: Timestamp,
    ) -> Result<(), PanelError> {
        let mut tx = self.pool.begin().await?;
        lock_active(&mut tx, account).await?;
        let state = reset_state(&mut tx, account, at).await?;
        if !matches!(state, SealReset::Open(_)) {
            return Err(PanelError::Reset(state));
        }
        store_seal(tx, account, new, AccountEventKind::SealResetDone, at).await
    }

    /// Replaces the account password whose hash is `old` (judged by the caller) by `new`. A reset of
    /// the protection password that runs ends. A pending 2FA secret (set, no enable time) is deleted in the
    /// same statement (K423 (2)): a setup started with the old password is never finished; a secret that is
    /// on stays.
    ///
    /// # Errors
    /// [`PanelError`].
    pub async fn change_password(
        &self,
        account: AccountId,
        old: &PasswordHash,
        new: &PasswordHash,
        at: Timestamp,
    ) -> Result<(), PanelError> {
        let mut tx = self.pool.begin().await?;
        lock_active(&mut tx, account).await?;
        let done = sqlx::query!(
            "UPDATE game.account SET password_hash = $3,
                 totp_secret_encrypted = CASE WHEN totp_enabled_at IS NULL THEN NULL
                                              ELSE totp_secret_encrypted END
             WHERE account_id = $1 AND password_hash = $2",
            account.0,
            old.as_str(),
            new.as_str(),
        )
        .execute(&mut *tx)
        .await?;
        if done.rows_affected() != 1 {
            return Err(PanelError::Stale);
        }
        note(&mut tx, account, AccountEventKind::PasswordChanged, at).await?;
        commit(tx).await
    }

    /// Makes the account `login` of the registration page (K308 (8)) with its password and e-mail address,
    /// checked by the caller; the table's checks hold them too. A runtime query, as the other write of
    /// `email` ([`PgAccountPanel::add_email`]).
    ///
    /// # Errors
    /// [`RegisterError::NameTaken`] when another account has the name, ignoring case;
    /// [`RegisterError::EmailTaken`] when another account has the address, ignoring case (K309 (2));
    /// [`RegisterError::InvalidLogin`] for a name the table refuses; else the database's error.
    pub async fn register(
        &self,
        login: &str,
        password: &PasswordHash,
        email: &str,
    ) -> Result<AccountId, RegisterError> {
        let made = sqlx::query_scalar::<_, i64>(
            "INSERT INTO game.account (login_name, password_hash, email) VALUES ($1, $2, $3)
             RETURNING account_id",
        )
        .bind(login)
        .bind(password.as_str())
        .bind(email)
        .fetch_one(&self.pool)
        .await;
        match made {
            Ok(id) => Ok(AccountId(id)),
            Err(error) => Err(match violated_constraint(&error) {
                Some("account_login_name_key") => RegisterError::NameTaken,
                Some(EMAIL_KEY) => RegisterError::EmailTaken,
                Some("account_login_name_check") => RegisterError::InvalidLogin,
                _ => RegisterError::Db(error.into()),
            }),
        }
    }
}

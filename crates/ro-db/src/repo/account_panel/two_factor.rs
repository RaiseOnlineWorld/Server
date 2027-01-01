//! The two-factor authentication of the item lock in the database (K412 (2); `game.account`
//! `totp_secret_encrypted`, `totp_enabled_at`, game 1003). The columns hold the secret sealed by
//! [`crate::totp::seal`]: this module stores and returns the blob and never sees the readable secret.
//!
//! A setup stores a new secret as pending (no enable time); the panel shows it once and enables it when a
//! code of it is typed back. Every change locks the account's row, is conditional on the state the caller
//! judged, and writes its event in the same transaction; a lost commit is [`DbError::CommitUnknown`].

use jiff::Timestamp;
use ro_util::AccountId;

use super::{PanelError, PgAccountPanel, commit, note};
use crate::DbError;
use crate::repo::account_event::{AccountEventKind, AccountEventSource};
use crate::repo::content_edit;

/// A full GM switches a player's 2FA off, for example after a lost phone (K414 (3)).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GmTwoFactorOff {
    /// The player's account name, compared without case as at the login.
    pub login_name: String,
    /// The GM's account.
    pub gm: AccountId,
    /// Why, 1 to 200 characters (`account_event.detail`); no secret.
    pub reason: String,
    /// Server time (injected clock).
    pub at: Timestamp,
}

/// Why a GM's switch-off was not written. Nothing of it was, but after [`DbError::CommitUnknown`].
#[derive(Debug, thiserror::Error)]
pub enum GmTwoFactorError {
    /// The acting account is no active full GM (authority 0) at this moment.
    #[error("the acting account is no full GM")]
    NotFullGm,
    /// No account has the name.
    #[error("no such account")]
    NoSuchAccount,
    /// The account has no 2FA on.
    #[error("the account has no 2fa on")]
    NotEnabled,
    /// The database failed.
    #[error(transparent)]
    Db(#[from] DbError),
}

impl From<sqlx::Error> for GmTwoFactorError {
    fn from(error: sqlx::Error) -> Self {
        Self::Db(DbError::from(error))
    }
}

/// Where the two-factor authentication of an account stands. The blobs are sealed secrets; `Debug` shows
/// none of their bytes.
#[derive(Clone, PartialEq, Eq)]
pub enum TwoFactor {
    /// None: the item lock asks the seal password.
    Off,
    /// A setup waits for its first code; the item lock still asks the seal password.
    Pending(Vec<u8>),
    /// On: the item lock asks the code of this secret.
    Enabled(Vec<u8>),
}

impl TwoFactor {
    fn of(sealed: Option<Vec<u8>>, is_enabled: bool) -> Self {
        match (sealed, is_enabled) {
            (Some(sealed), true) => Self::Enabled(sealed),
            (Some(sealed), false) => Self::Pending(sealed),
            // `account_totp_check` keeps an enable time from standing alone.
            (None, _) => Self::Off,
        }
    }

    /// The sealed secret while it is on.
    pub fn enabled(self) -> Option<Vec<u8>> {
        match self {
            Self::Enabled(sealed) => Some(sealed),
            Self::Off | Self::Pending(_) => None,
        }
    }

    /// Whether it is on.
    pub fn is_enabled(&self) -> bool {
        matches!(self, Self::Enabled(_))
    }
}

impl std::fmt::Debug for TwoFactor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Off => "TwoFactor::Off",
            Self::Pending(_) => "TwoFactor::Pending(<sealed>)",
            Self::Enabled(_) => "TwoFactor::Enabled(<sealed>)",
        })
    }
}

/// The two-factor state of an active `account`, whose row stays locked until the transaction ends.
async fn lock_two_factor(
    tx: &mut sqlx::PgConnection,
    account: AccountId,
) -> Result<TwoFactor, PanelError> {
    let row = sqlx::query!(
        r#"SELECT totp_secret_encrypted, totp_enabled_at IS NOT NULL AS "is_enabled!"
           FROM game.account WHERE account_id = $1 AND status = 'active' FOR NO KEY UPDATE"#,
        account.0
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(PanelError::Stale)?;
    Ok(TwoFactor::of(row.totp_secret_encrypted, row.is_enabled))
}

/// Clears both 2FA columns of `account`, whose row the caller locked.
async fn clear(tx: &mut sqlx::PgConnection, account: AccountId) -> Result<(), DbError> {
    sqlx::query!(
        "UPDATE game.account SET totp_secret_encrypted = NULL, totp_enabled_at = NULL
         WHERE account_id = $1",
        account.0,
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

impl PgAccountPanel {
    /// Where the two-factor authentication of `account` stands; [`TwoFactor::Off`] for an unknown account.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn two_factor(&self, account: AccountId) -> Result<TwoFactor, DbError> {
        let row = sqlx::query!(
            r#"SELECT totp_secret_encrypted, totp_enabled_at IS NOT NULL AS "is_enabled!"
               FROM game.account WHERE account_id = $1"#,
            account.0
        )
        .fetch_optional(self.pool())
        .await?;
        Ok(row.map_or(TwoFactor::Off, |row| {
            TwoFactor::of(row.totp_secret_encrypted, row.is_enabled)
        }))
    }

    /// Stores `sealed` as the pending secret of a new setup, in place of any pending one.
    ///
    /// # Errors
    /// [`PanelError::TwoFactorChanged`] while it is on; [`PanelError::Stale`] for a gone or closed account;
    /// [`PanelError::Db`].
    pub async fn start_two_factor(
        &self,
        account: AccountId,
        sealed: &[u8],
        at: Timestamp,
    ) -> Result<(), PanelError> {
        let mut tx = self.pool().begin().await?;
        if lock_two_factor(&mut tx, account).await?.is_enabled() {
            return Err(PanelError::TwoFactorChanged);
        }
        sqlx::query!(
            "UPDATE game.account SET totp_secret_encrypted = $2, totp_enabled_at = NULL
             WHERE account_id = $1",
            account.0,
            sealed,
        )
        .execute(&mut *tx)
        .await?;
        note(
            &mut tx,
            account,
            AccountEventKind::TwoFactorSetupStarted,
            at,
        )
        .await?;
        commit(tx).await
    }

    /// Switches the two-factor authentication on with the pending secret `verified`, the one a code was
    /// checked against.
    ///
    /// # Errors
    /// [`PanelError::TwoFactorChanged`] unless `verified` is still the pending secret; the others as
    /// [`PgAccountPanel::start_two_factor`].
    pub async fn enable_two_factor(
        &self,
        account: AccountId,
        verified: &[u8],
        at: Timestamp,
    ) -> Result<(), PanelError> {
        let mut tx = self.pool().begin().await?;
        match lock_two_factor(&mut tx, account).await? {
            TwoFactor::Pending(pending) if pending == verified => {}
            TwoFactor::Off | TwoFactor::Pending(_) | TwoFactor::Enabled(_) => {
                return Err(PanelError::TwoFactorChanged);
            }
        }
        sqlx::query!(
            "UPDATE game.account
             SET totp_enabled_at = TIMESTAMPTZ 'epoch' + $2::bigint * INTERVAL '1 microsecond'
             WHERE account_id = $1",
            account.0,
            at.as_microsecond(),
        )
        .execute(&mut *tx)
        .await?;
        note(&mut tx, account, AccountEventKind::TwoFactorEnabled, at).await?;
        commit(tx).await
    }

    /// A full GM switches the 2FA of the account named `off.login_name` off (K414 (3)): the GM's rank is read
    /// and held (`FOR SHARE`) in the same transaction, the player's row is locked, both columns are cleared, and
    /// the player's history gets [`AccountEventKind::TwoFactorDisabled`] with source [`AccountEventSource::Gm`],
    /// the GM as the actor and the reason as the detail. The player's account, whose sessions the caller ends.
    ///
    /// # Errors
    /// [`GmTwoFactorError::NotFullGm`], [`GmTwoFactorError::NoSuchAccount`], [`GmTwoFactorError::NotEnabled`];
    /// [`GmTwoFactorError::Db`], a lost commit as [`DbError::CommitUnknown`]; a reason outside 1 to 200
    /// characters is refused by the table.
    pub async fn gm_disable_two_factor(
        &self,
        off: &GmTwoFactorOff,
    ) -> Result<AccountId, GmTwoFactorError> {
        let mut tx = self.pool().begin().await?;
        if content_edit::gm_password(&mut tx, off.gm, true)
            .await?
            .is_none()
        {
            return Err(GmTwoFactorError::NotFullGm);
        }
        let row = sqlx::query!(
            r#"SELECT account_id, totp_enabled_at IS NOT NULL AS "is_enabled!"
               FROM game.account
               WHERE lower(login_name COLLATE "C") = lower($1::text COLLATE "C")
               FOR NO KEY UPDATE"#,
            off.login_name,
        )
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(GmTwoFactorError::NoSuchAccount)?;
        if !row.is_enabled {
            return Err(GmTwoFactorError::NotEnabled);
        }
        let account = AccountId(row.account_id);
        clear(&mut tx, account).await?;
        sqlx::query!(
            "INSERT INTO game.account_event
                 (occurred_at, account_id, kind, source, actor_account_id, detail)
             VALUES (TIMESTAMPTZ 'epoch' + $1::bigint * INTERVAL '1 microsecond', $2, $3, $4, $5, $6)",
            off.at.as_microsecond(),
            account.0,
            AccountEventKind::TwoFactorDisabled.code(),
            AccountEventSource::Gm.code(),
            off.gm.0,
            off.reason,
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await.map_err(DbError::commit)?;
        Ok(account)
    }

    /// Switches the two-factor authentication off: nothing of the secret is kept.
    ///
    /// # Errors
    /// [`PanelError::TwoFactorChanged`] unless it is on; the others as
    /// [`PgAccountPanel::start_two_factor`].
    pub async fn disable_two_factor(
        &self,
        account: AccountId,
        at: Timestamp,
    ) -> Result<(), PanelError> {
        let mut tx = self.pool().begin().await?;
        if !lock_two_factor(&mut tx, account).await?.is_enabled() {
            return Err(PanelError::TwoFactorChanged);
        }
        clear(&mut tx, account).await?;
        note(&mut tx, account, AccountEventKind::TwoFactorDisabled, at).await?;
        commit(tx).await
    }
}

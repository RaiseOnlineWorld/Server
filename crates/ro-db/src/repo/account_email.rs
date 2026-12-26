//! The e-mail address of an account (K309 (2) (4)). An address belongs to one account only, compared without
//! case: the unique index [`EMAIL_KEY`] of game 0459 holds it for every writer, and the panel's two writers
//! (its registration and its "add e-mail" form) learn of a taken address from it, never by a look first that
//! another write could overtake.
//!
//! The address is personal data: no error and no log line here carries it (R-SEC-1).

use ro_util::AccountId;

use super::account_panel::{PanelError, PgAccountPanel};
use super::violated_constraint;
use crate::DbError;

/// The unique index of `game.account` on `lower(email COLLATE "C")` (game 0459).
pub const EMAIL_KEY: &str = "account_email_key";

/// Why the panel's registration made no account (K308 (8), K309 (2)).
#[derive(Debug, thiserror::Error)]
pub enum RegisterError {
    /// Another account has the name, ignoring case.
    #[error("login name is taken")]
    NameTaken,
    /// Another account has the e-mail address, ignoring case.
    #[error("e-mail address is taken")]
    EmailTaken,
    /// Not 3 to 32 characters of `A-Z a-z 0-9 _ . -`.
    #[error("login name is not valid")]
    InvalidLogin,
    /// The database failed.
    #[error(transparent)]
    Db(#[from] DbError),
}

/// What came of adding an address to an account (K309 (4)).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmailAdding {
    /// The account has the address now.
    Added,
    /// Another account has it, ignoring case (K309 (2)).
    Taken,
    /// The account has an address already; it was not replaced.
    HasOne,
}

impl PgAccountPanel {
    /// Whether any account has `email`, ignoring case.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn email_in_use(&self, email: &str) -> Result<bool, DbError> {
        // The expression of the index, so the index answers.
        Ok(sqlx::query_scalar::<_, bool>(
            r#"SELECT EXISTS (SELECT 1 FROM game.account
               WHERE lower(email COLLATE "C") = lower($1 COLLATE "C"))"#,
        )
        .bind(email)
        .fetch_one(self.pool())
        .await?)
    }

    /// Stores `email`, checked by the caller, as the address of the active `account`, which has none yet.
    /// A runtime query, as [`PgAccountPanel::register`].
    ///
    /// # Errors
    /// [`PanelError::Stale`] when the account is gone or closed; [`PanelError::Db`].
    pub async fn add_email(
        &self,
        account: AccountId,
        email: &str,
    ) -> Result<EmailAdding, PanelError> {
        let written = sqlx::query(
            "UPDATE game.account SET email = $2
             WHERE account_id = $1 AND status = 'active' AND email IS NULL",
        )
        .bind(account.0)
        .bind(email)
        .execute(self.pool())
        .await;
        match written {
            Ok(done) if done.rows_affected() == 1 => Ok(EmailAdding::Added),
            Ok(_) => {
                // Nothing written: closed, gone, or an address already.
                let has_one = sqlx::query_scalar::<_, bool>(
                    "SELECT email IS NOT NULL FROM game.account
                     WHERE account_id = $1 AND status = 'active'",
                )
                .bind(account.0)
                .fetch_optional(self.pool())
                .await?;
                match has_one {
                    Some(true) => Ok(EmailAdding::HasOne),
                    // `Some(false)`: the row changed between the two statements; the caller asks again.
                    Some(false) | None => Err(PanelError::Stale),
                }
            }
            Err(error) if violated_constraint(&error) == Some(EMAIL_KEY) => Ok(EmailAdding::Taken),
            Err(error) => Err(PanelError::Db(error.into())),
        }
    }
}

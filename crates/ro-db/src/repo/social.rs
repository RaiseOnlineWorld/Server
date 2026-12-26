//! What the repositories of clans, friends and the market share (Phase 6 Task 3): the answer of a
//! refused record.

use super::item::ItemRepoError;
use crate::DbError;

/// Why a record of a clan, a friendship or the market was not written: nothing of it was, except after
/// [`SocialRepoError::OutcomeUnknown`].
#[derive(Debug, thiserror::Error)]
pub enum SocialRepoError {
    /// The database does not hold what the record expects (a stale or repeated record, too little
    /// gold, a full clan); names the check that failed.
    #[error("social record conflict: {0}")]
    Conflict(&'static str),
    /// A living clan has the name, letters in any case.
    #[error("the clan name is taken")]
    NameTaken,
    /// The serial of a new item exists already: the caller draws another one (K58).
    #[error("item serial {0} is taken")]
    SerialTaken(i64),
    /// The commit failed: the database may hold the whole record or none of it. Never tried again: the
    /// clan, the listing or the friendship is read again first (K145).
    #[error("social record commit failed, its outcome is unknown: {0}")]
    OutcomeUnknown(DbError),
    /// The database failed before the commit; nothing of the record was written.
    #[error(transparent)]
    Db(#[from] DbError),
}

impl From<sqlx::Error> for SocialRepoError {
    fn from(error: sqlx::Error) -> Self {
        Self::Db(DbError::from(error))
    }
}

impl From<ItemRepoError> for SocialRepoError {
    fn from(error: ItemRepoError) -> Self {
        match error {
            ItemRepoError::Conflict(what) => Self::Conflict(what),
            ItemRepoError::SerialTaken(serial) => Self::SerialTaken(serial),
            // Only a character's rename gives it, which no social record carries.
            ItemRepoError::NameTaken => Self::Conflict("the character name is taken"),
            // Only a nation change gives it, which no social record carries either.
            ItemRepoError::AccountQuests => {
                Self::Conflict("another character of the account has an unfinished quest")
            }
            // Only a web shop purchase gives it, which no social record carries either.
            ItemRepoError::SoldOut => Self::Conflict("the product is sold out"),
            ItemRepoError::OutcomeUnknown(error) => Self::OutcomeUnknown(error),
            ItemRepoError::Db(error) => Self::Db(error),
        }
    }
}

/// `Ok` when a statement changed exactly one row, the conflict `what` otherwise.
pub(super) fn one_row(
    done: &sqlx::postgres::PgQueryResult,
    what: &'static str,
) -> Result<(), SocialRepoError> {
    if done.rows_affected() == 1 {
        Ok(())
    } else {
        Err(SocialRepoError::Conflict(what))
    }
}

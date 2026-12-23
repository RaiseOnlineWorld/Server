//! Whose the slots of an item transaction are: the character's, and in the bank its account's, whose
//! row is locked first (Phase 4 Task 8).

use super::character::BANK_CONTAINER;
use super::item::{ItemOpRecord, ItemRepoError, ItemTxnRecord, NO_CHARACTER, Place};

/// Who the slots of a transaction belong to: the bank's ([`BANK_CONTAINER`]) to the account, every
/// other one to the character (`inventory_slot_owner_check`).
#[derive(Debug, Clone, Copy)]
pub(super) struct Owners {
    character: i64,
    /// The character's account, its row locked by [`lock_account`]; `None` while the transaction
    /// touches no bank slot: such a slot then belongs to nobody and no statement finds it.
    account: Option<i64>,
}

impl Owners {
    /// The character alone, without its account's bank.
    pub(super) fn of_character(character: i64) -> Self {
        Self {
            character,
            account: None,
        }
    }

    /// The owners of `txn`'s slots: its character, and its account when it reaches the bank, whose row
    /// is then locked ([`lock_account`]).
    ///
    /// # Errors
    /// [`ItemRepoError::Conflict`] when the bank of a character that is not there is asked for.
    pub(super) async fn of_txn(
        tx: &mut sqlx::PgConnection,
        txn: &ItemTxnRecord,
    ) -> Result<Self, ItemRepoError> {
        let mut owners = Self::of_character(txn.character.0);
        if touches_the_account(txn) {
            let account = lock_account(tx, txn.character.0).await?;
            owners.account = Some(account.ok_or(ItemRepoError::Conflict(NO_CHARACTER))?);
        }
        Ok(owners)
    }

    /// The account whose bank the transaction reaches.
    pub(super) fn account(self) -> Option<i64> {
        self.account
    }

    /// The two owner columns (`character_id`, `account_id`) of the slot `at`.
    pub(super) fn of(self, at: Place) -> (Option<i64>, Option<i64>) {
        if at.container == BANK_CONTAINER.0 {
            (None, self.account)
        } else {
            (Some(self.character), None)
        }
    }
}

/// Whether the transaction reaches the account: a slot of the bank, its gold, or the protection
/// password.
fn touches_the_account(txn: &ItemTxnRecord) -> bool {
    let in_bank = |at: &Place| at.container == BANK_CONTAINER.0;
    txn.bank_gold.is_some()
        || txn.seal_password.is_some()
        || txn.carried.iter().any(|carried| in_bank(&carried.at))
        || txn.ops.iter().any(|op| match op {
            ItemOpRecord::Create { at, .. }
            | ItemOpRecord::Delete { at, .. }
            | ItemOpRecord::SetAmount { at, .. }
            | ItemOpRecord::Decrement { at, .. }
            | ItemOpRecord::SetDuration { at, .. }
            | ItemOpRecord::SetExpiry { at, .. }
            | ItemOpRecord::SetFlag { at, .. }
            | ItemOpRecord::Become { at, .. } => in_bank(at),
            ItemOpRecord::Move { from, to, .. } => in_bank(from) || in_bank(to),
            ItemOpRecord::Swap { a, b } => in_bank(&a.0) || in_bank(&b.0),
        })
}

/// The account of `character`, its row locked until the transaction ends: two transactions that reach
/// one bank run one after the other, whichever characters of the account they come from (Phase 4
/// Task 8). Taken before every other row of the transaction.
async fn lock_account(
    tx: &mut sqlx::PgConnection,
    character: i64,
) -> Result<Option<i64>, ItemRepoError> {
    Ok(sqlx::query_scalar!(
        "SELECT a.account_id FROM game.account a
         JOIN game.character c ON c.account_id = a.account_id
         WHERE c.character_id = $1 AND c.deleted_at IS NULL
         FOR UPDATE OF a",
        character
    )
    .fetch_optional(&mut *tx)
    .await?)
}

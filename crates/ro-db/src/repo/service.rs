//! The changes of a character service or of a premium coupon that an item transaction carries
//! (Phase 4 Task 34, K206 (3)): the item that pays leaves and the character changes in one database
//! transaction, or neither happens. A job change is free and carries no item.

use super::AccountPremiumSave;
use super::identity::{self, IdentityChange, IdentityError};
use super::item::ItemRepoError;
use super::violated_constraint;
use jiff::Timestamp;
use ro_util::CharacterId;

/// The identity the server read before it planned a change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredIdentity {
    /// The nation (catalog enum `Nation`).
    pub nation: i32,
    /// The race (catalog enum `ClassRace`).
    pub race: i32,
    /// The class (catalog enum `EPlayerClass`).
    pub class: i32,
}

/// What a character service changes besides the items.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServiceChange {
    /// The owner's name. [`ItemRepoError::NameTaken`] when another living character has the new one.
    Name {
        /// The name the server read; another stored name is a conflict.
        from: String,
        /// The new name.
        to: String,
    },
    /// The owner's race and class, or its account's nation with every character of the account
    /// (K163).
    Identity {
        /// The owner's identity as the server read it; another stored one is a conflict.
        from: StoredIdentity,
        /// The change.
        change: IdentityChange,
    },
    /// The premiums of the owner's account, as a save writes them.
    Premium(AccountPremiumSave),
    /// That many battle points (`loyalty`) for an owner that has none (K220 (1)); another stored number
    /// is a conflict.
    BattlePoints(i64),
}

/// The conflict of a service whose character is another by now.
pub(crate) const SERVICE_STALE: &str = "the character's name or identity is another by now";
/// The conflict of a nation change while a character of the account is in a clan.
pub(crate) const IN_A_CLAN: &str = "a character of the account is in a clan";
/// The conflict of an identity `content.class_start` does not allow.
pub(crate) const IDENTITY_REFUSED: &str =
    "the race, nation and class do not form a creatable combination";

/// The conflict of a purchase of battle points by a character that has some.
pub(crate) const BATTLE_POINTS_HELD: &str = "the character still has battle points";

/// The unique index of the living characters' names.
const NAME_KEY: &str = "character_name_key";

impl From<IdentityError> for ItemRepoError {
    fn from(error: IdentityError) -> Self {
        match error {
            IdentityError::NoCounterpart(_) | IdentityError::NotCreatable => {
                Self::Conflict(IDENTITY_REFUSED)
            }
            IdentityError::LeadsAClan(_) => Self::Conflict(IN_A_CLAN),
            IdentityError::Db(error) => Self::Db(error),
        }
    }
}

/// Carries out `change` for `character` in the caller's transaction. Runs before the transaction's
/// other statements: a nation change locks the account and then its characters, the order of creation.
/// `at` is the time of the transaction.
pub(super) async fn apply(
    tx: &mut sqlx::PgConnection,
    character: CharacterId,
    change: &ServiceChange,
    at: Timestamp,
) -> Result<(), ItemRepoError> {
    match change {
        ServiceChange::Name { from, to } => {
            let done = sqlx::query!(
                "UPDATE game.character SET name = $3
                 WHERE character_id = $1 AND deleted_at IS NULL AND name = $2",
                character.0,
                from,
                to,
            )
            .execute(&mut *tx)
            .await
            .map_err(|error| match violated_constraint(&error) {
                Some(NAME_KEY) => ItemRepoError::NameTaken,
                _ => ItemRepoError::from(error),
            })?;
            if done.rows_affected() == 1 {
                Ok(())
            } else {
                Err(ItemRepoError::Conflict(SERVICE_STALE))
            }
        }
        ServiceChange::Identity { from, change } => {
            if let IdentityChange::Nation { account, .. } = change {
                identity::lock_account(tx, *account).await?;
                // A clan holds one nation (Phase 6 Task 10).
                if identity::lock_out_of_clans(tx, *account).await?.is_some() {
                    return Err(ItemRepoError::Conflict(IN_A_CLAN));
                }
            }
            let stored = sqlx::query!(
                "SELECT nation, race, class FROM game.character
                 WHERE character_id = $1 AND deleted_at IS NULL FOR UPDATE",
                character.0,
            )
            .fetch_optional(&mut *tx)
            .await?;
            let same = stored.is_some_and(|row| {
                *from
                    == StoredIdentity {
                        nation: row.nation,
                        race: row.race,
                        class: row.class,
                    }
            });
            if !same {
                return Err(ItemRepoError::Conflict(SERVICE_STALE));
            }
            // A quest belongs to one nation (K252 (2)). The player's own quests were judged in memory.
            if let IdentityChange::Nation { account, .. } = change
                && super::quest::others_have_open(tx, *account, character, at).await?
            {
                return Err(ItemRepoError::AccountQuests);
            }
            identity::change_in(tx, change).await?;
            Ok(())
        }
        ServiceChange::Premium(save) => {
            super::premium::store(tx, character.0, save).await?;
            Ok(())
        }
        ServiceChange::BattlePoints(points) => {
            let done = sqlx::query!(
                "UPDATE game.character SET loyalty = $2
                 WHERE character_id = $1 AND deleted_at IS NULL AND loyalty = 0",
                character.0,
                points,
            )
            .execute(&mut *tx)
            .await?;
            if done.rows_affected() == 1 {
                Ok(())
            } else {
                Err(ItemRepoError::Conflict(BATTLE_POINTS_HELD))
            }
        }
    }
}

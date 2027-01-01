//! The changes of a character service or of a premium coupon that an item transaction carries
//! (Phase 4 Task 34, K206 (3)): the item that pays leaves and the character changes in one database
//! transaction, or neither happens. A job change is free and carries no item.

use super::AccountPremiumSave;
use super::identity::{self, IdentityChange, IdentityError};
use super::item::ItemRepoError;
use super::violated_constraint;
use jiff::Timestamp;
use ro_util::{AccountId, CharacterId};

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
    /// A paid nation change of the owner's account (K163): [`Self::Identity`] with an
    /// [`IdentityChange::Nation`], after which every living character of the account that stands on a map of the
    /// nation it left is put at `exit` (K411 (12), F 31136). Any other change is refused as a conflict.
    Nation {
        /// The owner's identity as the server read it; another stored one is a conflict.
        from: StoredIdentity,
        /// The change.
        change: IdentityChange,
        /// Where the characters on the old nation's maps go.
        exit: NationMapExit,
    },
    /// The premiums of the owner's account, as a save writes them.
    Premium(AccountPremiumSave),
    /// That many battle points (`loyalty`) for an owner that has none (K220 (1)); another stored number
    /// is a conflict.
    BattlePoints(i64),
}

/// Where a paid nation change puts the characters of the account that stand on a map of the nation they leave
/// (K411 (12)): the user's choice over the official refusal of F 31136 ("move them to Dorion first").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NationMapExit {
    /// The maps of the nation left (`content.zone_definition`): its kingdom and its castle.
    pub zones: Vec<i32>,
    /// The zone they go to.
    pub zone: i32,
    /// The point there, whole centimetres.
    pub position: [i32; 3],
}

/// The conflict of a nation change carrying another change than the account's nation.
pub(crate) const NOT_A_NATION_CHANGE: &str = "a nation change carries another identity change";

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
            change_identity(tx, character, from, change, at).await
        }
        ServiceChange::Nation { from, change, exit } => {
            let IdentityChange::Nation { account, .. } = change else {
                return Err(ItemRepoError::Conflict(NOT_A_NATION_CHANGE));
            };
            change_identity(tx, character, from, change, at).await?;
            leave_nation_maps(tx, *account, exit).await?;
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

/// [`ServiceChange::Identity`]: the stored identity is the one the server read, a nation change locks the account and
/// finds no character of it in a clan nor another one's open quest, then `change` is written.
async fn change_identity(
    tx: &mut sqlx::PgConnection,
    character: CharacterId,
    from: &StoredIdentity,
    change: &IdentityChange,
    at: Timestamp,
) -> Result<(), ItemRepoError> {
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
    identity::change_in(tx, change, at).await?;
    Ok(())
}

/// Puts every living character of `account` that stands on one of `exit.zones` at `exit` (K411 (12)); its channel is
/// forgotten, so its next login takes one (as the jail stores a character). Runs after the nation change, in its
/// transaction, which holds the account and its characters: a paid change of one account, or every member account of
/// a whole clan's change (K423 (6), `clan::nation`).
pub(crate) async fn leave_nation_maps(
    tx: &mut sqlx::PgConnection,
    account: AccountId,
    exit: &NationMapExit,
) -> Result<(), sqlx::Error> {
    let [x, y, z] = exit.position;
    sqlx::query!(
        "UPDATE game.character
         SET zone_id = $2, channel = NULL, position_x = $3, position_y = $4, position_z = $5
         WHERE account_id = $1 AND deleted_at IS NULL AND zone_id = ANY($6)",
        account.0,
        exit.zone,
        x,
        y,
        z,
        &exit.zones[..],
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

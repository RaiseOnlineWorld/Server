//! The whole clan moves to the other nation (K391 (2), the official forum guide) in Postgres: every account of its
//! members, offline members included, goes through the character nation change ([`identity::change_in`]) in the
//! record's one transaction, or nothing changes. Their characters that stand on a map of the nation left go to the
//! record's exit in Dorion, as a paid change of one account puts them there (K423 (6), K411 (12)).
//!
//! **Lock order** (the module's: the account, the character, then the clan): the member accounts by number, their
//! living characters by number, then the clan. The members are read before the locks and once more after the
//! clan's: a join, a leave or a kick that committed meanwhile makes the record stale.
//!
//! **The free change** of a running Clan Premium (PN 17.0.0, observed): the record says so, costs nothing, and marks
//! `is_premium_nation_change_used`; it is stale when that change was used meanwhile or the premium ended.
//!
//! **Refusals**, each named ([`super::refusal`]): a living character of a member account wears an item (every slot
//! of the equipment container, cosmetics and gathering tools included; official), is in another clan (official),
//! or has an unfinished quest (guessed, as the character's own nation change); a race without a counterpart.

use jiff::Timestamp;
use ro_util::AccountId;

use super::codes::ClanLogEvent;
use super::commit::lock_clan;
use super::record::ClanNation;
use super::{ClanError, bank, refusal};
use crate::repo::character::EQUIPMENT_CONTAINER;
use crate::repo::identity::{self, IdentityChange, IdentityError};
use crate::repo::service;

/// Applies `change` in the caller's transaction.
pub(super) async fn change(
    tx: &mut sqlx::PgConnection,
    change: &ClanNation,
    at: Timestamp,
) -> Result<(), ClanError> {
    let clan = change.clan;
    let members = members(tx, change).await?;
    let accounts: Vec<i64> = sqlx::query_scalar!(
        r#"SELECT DISTINCT account_id AS "account_id!" FROM game.character
         WHERE character_id = ANY($1::int8[]) ORDER BY account_id"#,
        &members[..],
    )
    .fetch_all(&mut *tx)
    .await?;
    for account in &accounts {
        identity::lock_account(tx, AccountId(*account))
            .await
            .map_err(identity_refused)?;
    }
    sqlx::query_scalar!(
        "SELECT character_id FROM game.character
         WHERE account_id = ANY($1::int8[]) AND deleted_at IS NULL
         ORDER BY character_id FOR UPDATE",
        &accounts[..],
    )
    .fetch_all(&mut *tx)
    .await?;
    lock_clan(tx, clan).await?;
    let row = sqlx::query!(
        r#"SELECT nation,
                  alliance_parent_clan_id IS NOT NULL
                      OR EXISTS (SELECT 1 FROM game.clan c WHERE c.alliance_parent_clan_id = $1)
                      AS "allied!",
                  COALESCE(premium_ends_at > TIMESTAMPTZ 'epoch' + $2::int8 * INTERVAL '1 microsecond', false)
                      AND NOT is_premium_nation_change_used AS "free!"
           FROM game.clan WHERE clan_id = $1"#,
        clan.0,
        at.as_microsecond(),
    )
    .fetch_one(&mut *tx)
    .await?;
    // A free change needs the premium's free change still unused (PN 17.0.0); a paid one is not judged on it.
    let is_stale = row.nation != change.from || (change.free && !row.free);
    if is_stale || members != self::members(tx, change).await? {
        return Err(ClanError::Conflict(refusal::STALE));
    }
    if row.allied {
        return Err(ClanError::Conflict(refusal::ALLIANCE));
    }
    refuse(tx, change, &accounts, at).await?;
    bank::pay(
        tx,
        clan,
        change.by,
        ClanLogEvent::NationChanged,
        change.price,
        at,
    )
    .await?;
    sqlx::query!(
        "UPDATE game.clan
         SET nation = $2, is_premium_nation_change_used = is_premium_nation_change_used OR $3
         WHERE clan_id = $1",
        clan.0,
        change.to,
        change.free,
    )
    .execute(&mut *tx)
    .await?;
    // A clan that moved names no candidate for 72 hours (K412 (5)).
    crate::repo::kingdom::clan_nation_changed(&mut *tx, clan.0, at).await?;
    for account in &accounts {
        let moved = IdentityChange::Nation {
            account: AccountId(*account),
            nation: change.to,
            races: change.races.clone(),
            trees: change.trees.clone(),
        };
        identity::change_in(tx, &moved, at)
            .await
            .map_err(identity_refused)?;
        service::leave_nation_maps(tx, AccountId(*account), &change.exit).await?;
    }
    sqlx::query!(
        "UPDATE game.account
         SET login_paused_until = TIMESTAMPTZ 'epoch' + $2::int8 * INTERVAL '1 microsecond'
         WHERE account_id = ANY($1::int8[])",
        &accounts[..],
        change.logins_paused_until.as_microsecond(),
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// The members of the clan, by character.
async fn members(tx: &mut sqlx::PgConnection, change: &ClanNation) -> Result<Vec<i64>, ClanError> {
    Ok(sqlx::query_scalar!(
        "SELECT character_id FROM game.clan_member WHERE clan_id = $1 ORDER BY character_id",
        change.clan.0,
    )
    .fetch_all(&mut *tx)
    .await?)
}

/// The first requirement of the official forum guide a living character of `accounts` fails, then ours.
async fn refuse(
    tx: &mut sqlx::PgConnection,
    change: &ClanNation,
    accounts: &[i64],
    at: Timestamp,
) -> Result<(), ClanError> {
    let found = sqlx::query!(
        r#"SELECT
               EXISTS (SELECT 1 FROM game.inventory_slot AS s
                       JOIN game.character AS c ON c.character_id = s.character_id
                       WHERE c.account_id = ANY($1::int8[]) AND c.deleted_at IS NULL
                         AND s.container = $3) AS "worn!",
               EXISTS (SELECT 1 FROM game.clan_member AS m
                       JOIN game.character AS c ON c.character_id = m.character_id
                       WHERE c.account_id = ANY($1::int8[]) AND c.deleted_at IS NULL
                         AND m.clan_id <> $2) AS "other_clan!",
               EXISTS (SELECT 1 FROM game.quest_progress AS q
                       JOIN game.character AS c ON c.character_id = q.character_id
                       WHERE c.account_id = ANY($1::int8[]) AND c.deleted_at IS NULL
                         AND q.completed = 0
                         AND (q.expires_at IS NULL
                              OR q.expires_at > TIMESTAMPTZ 'epoch' + $4::int8 * INTERVAL '1 microsecond'))
                   AS "quests!""#,
        accounts,
        change.clan.0,
        EQUIPMENT_CONTAINER,
        at.as_microsecond(),
    )
    .fetch_one(&mut *tx)
    .await?;
    let reason = if found.worn {
        Some(refusal::NATION_WORN)
    } else if found.other_clan {
        Some(refusal::NATION_OTHER_CLAN)
    } else if found.quests {
        Some(refusal::NATION_QUESTS)
    } else {
        None
    };
    reason.map_or(Ok(()), |what| Err(ClanError::Conflict(what)))
}

/// A refusal of the character nation change inside the clan's record.
fn identity_refused(error: IdentityError) -> ClanError {
    match error {
        IdentityError::NoCounterpart(_) | IdentityError::NotCreatable => {
            ClanError::Conflict(refusal::NATION_NO_COUNTERPART)
        }
        // A clan path never leaves a clan, so no leader is in the way.
        IdentityError::LeadsAClan(_) => ClanError::Conflict(refusal::STALE),
        IdentityError::Db(error) => ClanError::Db(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DbError;
    use ro_util::CharacterId;

    #[test]
    fn a_missing_counterpart_names_its_reason() {
        let refused = identity_refused(IdentityError::NoCounterpart(CharacterId(7)));
        assert!(matches!(
            refused,
            ClanError::Conflict(what) if what == refusal::NATION_NO_COUNTERPART
        ));
        let failed = identity_refused(IdentityError::Db(DbError::NoSuchRow("account")));
        assert!(matches!(
            failed,
            ClanError::Db(DbError::NoSuchRow("account"))
        ));
    }
}

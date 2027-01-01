//! How a membership ends by a kick, with its refund, and how a clan ends, in Postgres ([`super`] has the
//! rules).

use jiff::Timestamp;
use ro_util::{CharacterId, ClanId};

use super::bank::move_balances;
use super::codes::{Balances, ClanAuthority, ClanLogEvent};
use super::commit::{lock_clan, note};
use super::record::RefundRule;
use super::{ClanError, Refund, refusal};
use crate::repo::economy_log::{self, EconomyLogEntry, LoggedCurrency};
use crate::repo::market::{ClaimReason, insert_claim};
use crate::repo::points::{self, PointDelta};
use crate::repo::social::one_row;
use crate::repo::trade;

/// Removes `member` and pays its refund (K227 (1)), refused while the clan holds less than the member donated (K411
/// (9), [`RefundRule::covers`]): the gold into its My Orders box, the points onto its
/// row, the Rise Cash onto its account. All of it is relative, so it is right for a member that plays, is
/// away or is between two instances.
pub(super) async fn kick(
    tx: &mut sqlx::PgConnection,
    clan: ClanId,
    member: CharacterId,
    rule: &RefundRule,
    at: Timestamp,
) -> Result<Refund, ClanError> {
    // The account, the character, the clan (the lock order).
    let account = sqlx::query_scalar!(
        "SELECT a.account_id FROM game.account a
         JOIN game.character c ON c.account_id = a.account_id
         WHERE c.character_id = $1 AND c.deleted_at IS NULL
         FOR NO KEY UPDATE OF a",
        member.0
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(ClanError::Conflict(refusal::NO_MEMBER))?;
    trade::lock_characters(tx, &[member]).await?;
    let held = lock_clan(tx, clan).await?;
    let row = sqlx::query!(
        "DELETE FROM game.clan_member
         WHERE character_id = $1 AND clan_id = $2 AND authority <> $3
         RETURNING donated_gold, donated_battle_points, donated_cash, donated_action_points",
        member.0,
        clan.0,
        ClanAuthority::Leader.code(),
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(ClanError::Conflict(refusal::NO_MEMBER))?;
    let donated = Balances {
        gold: row.donated_gold,
        battle_points: row.donated_battle_points,
        cash: row.donated_cash,
        action_points: row.donated_action_points,
        // Nobody donates them.
        bank_gold: 0,
    };
    if !RefundRule::covers(donated, held) {
        return Err(ClanError::Conflict(refusal::KICK_UNCOVERED));
    }
    note(tx, clan, Some(member), ClanLogEvent::Kicked, at).await?;
    let paid = rule
        .refund(donated, held)
        .ok_or(ClanError::Conflict(refusal::NO_CHANGE))?;
    if paid != Balances::default() {
        let taken = paid
            .map(|_, amount| amount.checked_neg())
            .ok_or(ClanError::Conflict(refusal::NO_CHANGE))?;
        move_balances(tx, clan, Some(member), ClanLogEvent::Refunded, taken, at).await?;
    }
    if paid.gold > 0 {
        let reason = ClaimReason::ClanRefund;
        insert_claim(tx, member, reason, paid.gold, 0, None, at).await?;
    }
    if paid.cash > 0 {
        sqlx::query!(
            "UPDATE game.account SET cash = cash + $2 WHERE account_id = $1",
            account,
            paid.cash,
        )
        .execute(&mut *tx)
        .await?;
    }
    // The season's points (loyalty_monthly) are never raised by a refund.
    let delta = PointDelta {
        battle_points: paid.battle_points,
        action_points: i32::try_from(paid.action_points).unwrap_or(i32::MAX),
        ..PointDelta::none(rule.period)
    };
    points::add(tx, member, &delta).await?;
    for (currency, amount) in [
        (LoggedCurrency::Cash, paid.cash),
        (LoggedCurrency::ActionPoints, paid.action_points),
    ] {
        if let Some(delta) = std::num::NonZeroI64::new(amount) {
            let entry = EconomyLogEntry::Currency {
                currency,
                delta,
                reason: rule.reason,
            };
            economy_log::insert(tx, member, at, Some(rule.counterpart), &entry).await?;
        }
    }
    let stored = sqlx::query!(
        "SELECT loyalty, action_points FROM game.character WHERE character_id = $1",
        member.0
    )
    .fetch_one(tx)
    .await?;
    Ok(Refund {
        paid,
        battle_points: stored.loyalty,
        action_points: stored.action_points,
    })
}

/// Ends the clan: its balances are lost with a diary row each, its materials and buildings go, its members
/// and applicants are free.
pub(super) async fn disband(
    tx: &mut sqlx::PgConnection,
    clan: ClanId,
    leader: CharacterId,
    at: Timestamp,
) -> Result<(), ClanError> {
    let held = lock_clan(tx, clan).await?;
    let allies = sqlx::query_scalar!(
        r#"SELECT count(*) AS "allies!" FROM game.clan
           WHERE alliance_parent_clan_id = $1
              OR (clan_id = $1 AND alliance_parent_clan_id IS NOT NULL)"#,
        clan.0
    )
    .fetch_one(&mut *tx)
    .await?;
    if allies > 0 {
        return Err(ClanError::Conflict(refusal::ALLIANCE));
    }
    // An item is nobody's to lose: the bank is emptied first.
    if !super::item_bank::is_empty(tx, clan).await? {
        return Err(ClanError::Conflict(refusal::BANK));
    }
    if held.bank_gold != 0 {
        return Err(ClanError::Conflict(refusal::BANK));
    }
    // K273 (4): no gold is lost with a clan; it is spent first (P9-418, as memory's TreasuryNotEmpty).
    if held.gold != 0 {
        return Err(ClanError::Conflict(refusal::TREASURY));
    }
    let lost = held
        .map(|_, amount| amount.checked_neg())
        .ok_or(ClanError::Conflict(refusal::NO_CHANGE))?;
    move_balances(tx, clan, Some(leader), ClanLogEvent::Disbanded, lost, at).await?;
    note(tx, clan, Some(leader), ClanLogEvent::Disbanded, at).await?;
    let done = sqlx::query!(
        "UPDATE game.clan
         SET disbanded_at = TIMESTAMPTZ 'epoch' + $3::int8 * INTERVAL '1 microsecond'
         WHERE clan_id = $1 AND leader_character_id = $2 AND disbanded_at IS NULL",
        clan.0,
        leader.0,
        at.as_microsecond(),
    )
    .execute(&mut *tx)
    .await?;
    one_row(&done, refusal::NO_MEMBER)?;
    sqlx::query!("DELETE FROM game.clan_member WHERE clan_id = $1", clan.0)
        .execute(&mut *tx)
        .await?;
    sqlx::query!(
        "DELETE FROM game.clan_application WHERE clan_id = $1",
        clan.0
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!("DELETE FROM game.clan_building WHERE clan_id = $1", clan.0)
        .execute(&mut *tx)
        .await?;
    sqlx::query!("DELETE FROM game.clan_material WHERE clan_id = $1", clan.0)
        .execute(&mut *tx)
        .await?;
    Ok(())
}

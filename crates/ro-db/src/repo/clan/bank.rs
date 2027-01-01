//! The clan's money and materials in Postgres: donations and purchases. Every balance changes by a difference, never below 0, with its diary row in the
//! same transaction.

use jiff::Timestamp;
use ro_util::{CharacterId, ClanId};

use super::codes::{Balances, ClanCurrency, ClanLogEvent};
use super::commit::{lock_clan, note};
use super::record::ClanChange;
use super::{ClanError, refusal};
use crate::repo::item::{ItemOpRecord, ItemTxnRecord};
use crate::repo::pieces;
use crate::repo::social::one_row;

/// Changes the balances of the living clan `clan` by `delta`, with a diary row for each currency that
/// changed. Refused when one would fall below 0.
pub(super) async fn move_balances(
    tx: &mut sqlx::PgConnection,
    clan: ClanId,
    who: Option<CharacterId>,
    event: ClanLogEvent,
    delta: Balances,
    at: Timestamp,
) -> Result<(), ClanError> {
    let row = sqlx::query!(
        "UPDATE game.clan
         SET gold = gold + $2, battle_points = battle_points + $3, cash = cash + $4,
             action_points = action_points + $5, bank_gold = bank_gold + $6
         WHERE clan_id = $1 AND disbanded_at IS NULL
           AND gold + $2 >= 0 AND battle_points + $3 >= 0 AND cash + $4 >= 0
           AND action_points + $5 >= 0 AND bank_gold + $6 >= 0
         RETURNING gold, battle_points, cash, action_points, bank_gold",
        clan.0,
        delta.gold,
        delta.battle_points,
        delta.cash,
        delta.action_points,
        delta.bank_gold,
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(ClanError::Conflict(refusal::BALANCE_REFUSED))?;
    let after = Balances {
        gold: row.gold,
        battle_points: row.battle_points,
        cash: row.cash,
        action_points: row.action_points,
        bank_gold: row.bank_gold,
    };
    for currency in ClanCurrency::ALL {
        let changed = delta.get(currency);
        if changed == 0 {
            continue;
        }
        sqlx::query!(
            "INSERT INTO game.clan_log
                 (clan_id, character_id, event_kind, currency_kind, delta, balance_after, happened_at)
             VALUES ($1, $2, $3, $4, $5, $6,
                     TIMESTAMPTZ 'epoch' + $7::int8 * INTERVAL '1 microsecond')",
            clan.0,
            who.map(|who| who.0),
            event.code(),
            currency.code(),
            changed,
            after.get(currency),
            at.as_microsecond(),
        )
        .execute(&mut *tx)
        .await?;
    }
    Ok(())
}

/// The clan pays `price`; a purchase that costs nothing still has its diary row.
pub(super) async fn pay(
    tx: &mut sqlx::PgConnection,
    clan: ClanId,
    by: CharacterId,
    event: ClanLogEvent,
    price: Balances,
    at: Timestamp,
) -> Result<(), ClanError> {
    if price == Balances::default() {
        return note(tx, clan, Some(by), event, at).await;
    }
    let delta = price
        .map(|_, amount| amount.checked_neg())
        .ok_or(ClanError::Conflict(refusal::NO_CHANGE))?;
    move_balances(tx, clan, Some(by), event, delta, at).await
}

/// A diary row of the Warehouse.
pub(super) async fn note_material(
    tx: &mut sqlx::PgConnection,
    clan: ClanId,
    who: CharacterId,
    event: ClanLogEvent,
    (item_id, delta, after): (i32, i64, i64),
    at: Timestamp,
) -> Result<(), ClanError> {
    sqlx::query!(
        "INSERT INTO game.clan_log
             (clan_id, character_id, event_kind, item_id, delta, balance_after, happened_at)
         VALUES ($1, $2, $3, $4, $5, $6, TIMESTAMPTZ 'epoch' + $7::int8 * INTERVAL '1 microsecond')",
        clan.0,
        who.0,
        event.code(),
        item_id,
        delta,
        after,
        at.as_microsecond(),
    )
    .execute(tx)
    .await?;
    Ok(())
}

/// Refuses a donation of material whose ops name an item that is not `item_id` as stored.
pub(super) async fn check_items(
    tx: &mut sqlx::PgConnection,
    side: &ItemTxnRecord,
    item_id: i32,
) -> Result<(), ClanError> {
    let mut serials: Vec<i64> = side
        .ops
        .iter()
        .filter_map(|op| match op {
            ItemOpRecord::Delete { serial, .. } | ItemOpRecord::SetAmount { serial, .. } => {
                Some(*serial)
            }
            _ => None,
        })
        .collect();
    serials.sort_unstable();
    serials.dedup();
    let known = sqlx::query_scalar!(
        r#"SELECT count(*) AS "known!" FROM game.item_instance
           WHERE item_serial = ANY($1) AND item_id = $2"#,
        &serials[..],
        item_id,
    )
    .fetch_one(tx)
    .await?;
    if usize::try_from(known).is_ok_and(|known| known == serials.len()) {
        Ok(())
    } else {
        Err(ClanError::Conflict(pieces::OTHER_ITEM))
    }
}

/// The changes that pay or give.
pub(super) async fn change(
    tx: &mut sqlx::PgConnection,
    change: &ClanChange,
    at: Timestamp,
) -> Result<(), ClanError> {
    match change {
        &ClanChange::Donate {
            clan,
            member,
            currency,
            amount,
            donated_before,
        } => {
            lock_clan(tx, clan).await?;
            count_donation(tx, clan, member, currency, amount, donated_before).await?;
            let delta = Balances::of(currency, amount);
            move_balances(tx, clan, Some(member), ClanLogEvent::Donated, delta, at).await
        }
        &ClanChange::SpeedUp {
            clan,
            by,
            building_id,
            item_id,
            from,
            to,
            seconds,
        } => {
            lock_clan(tx, clan).await?;
            use_material(tx, clan, by, ClanLogEvent::SpedUp, (item_id, 1), at).await?;
            let done = sqlx::query!(
                "UPDATE game.clan_building
                 SET upgrade_ends_at = TIMESTAMPTZ 'epoch' + $4::int8 * INTERVAL '1 microsecond',
                     sped_up_seconds = sped_up_seconds + $5
                 WHERE clan_id = $1 AND building_id = $2
                   AND upgrade_ends_at = TIMESTAMPTZ 'epoch' + $3::int8 * INTERVAL '1 microsecond'",
                clan.0,
                building_id,
                from.as_microsecond(),
                to.as_microsecond(),
                seconds,
            )
            .execute(tx)
            .await?;
            one_row(&done, refusal::STALE)
        }
        &ClanChange::BankCoins {
            clan,
            by,
            delta,
            held_before,
            minimum_grade,
        } => super::item_bank::coins(tx, (clan, by), delta, held_before, minimum_grade, at).await,
        &ClanChange::BankMove {
            clan,
            by,
            item,
            to,
            other,
        } => super::item_bank::rearrange(tx, (clan, by), item, to, other).await,
        &ClanChange::DonateMaterial {
            clan,
            member,
            item_id,
            amount,
            kind_limit,
        } => {
            lock_clan(tx, clan).await?;
            is_member(tx, clan, member).await?;
            let after = store_material(tx, clan, (item_id, amount), kind_limit).await?;
            let row = (item_id, i64::from(amount), after);
            note_material(tx, clan, member, ClanLogEvent::MaterialDonated, row, at).await
        }
        &ClanChange::BuyMaterial {
            clan,
            by,
            item_id,
            amount,
            held_before,
            price,
            kind_limit,
        } => {
            lock_clan(tx, clan).await?;
            let event = ClanLogEvent::MaterialBought;
            pay(tx, clan, by, event, price, at).await?;
            let after = store_material(tx, clan, (item_id, amount), kind_limit).await?;
            if after.checked_sub(i64::from(amount)) != Some(held_before) {
                return Err(ClanError::Conflict(refusal::STALE));
            }
            let row = (item_id, i64::from(amount), after);
            note_material(tx, clan, by, event, row, at).await
        }
        &ClanChange::DestroyMaterial {
            clan,
            by,
            item_id,
            held,
        } => {
            lock_clan(tx, clan).await?;
            let lying = sqlx::query_scalar!(
                "SELECT amount FROM game.clan_material WHERE clan_id = $1 AND item_id = $2 FOR UPDATE",
                clan.0,
                item_id,
            )
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(ClanError::Conflict(refusal::MATERIALS))?;
            let all = i32::try_from(held)
                .ok()
                .filter(|_| lying == held)
                .ok_or(ClanError::Conflict(refusal::STALE))?;
            let event = ClanLogEvent::MaterialDestroyed;
            use_material(tx, clan, by, event, (item_id, all), at).await
        }
        ClanChange::Cape {
            clan,
            by,
            from,
            to,
            price,
        } => {
            pay(tx, *clan, *by, ClanLogEvent::CapeBought, *price, at).await?;
            let done = sqlx::query!(
                "UPDATE game.clan SET cape_id = $3
                 WHERE clan_id = $1 AND cape_id IS NOT DISTINCT FROM $2::int2
                   AND $3::int2 IS DISTINCT FROM $2::int2 AND disbanded_at IS NULL",
                clan.0,
                *from,
                *to,
            )
            .execute(tx)
            .await?;
            one_row(&done, refusal::STALE)
        }
        ClanChange::StartUpgrade {
            clan,
            by,
            building_id,
            from_level,
            price,
            materials,
            ends_at,
            total_seconds,
        } => {
            lock_clan(tx, *clan).await?;
            pay(tx, *clan, *by, ClanLogEvent::UpgradeStarted, *price, at).await?;
            let event = ClanLogEvent::UpgradeStarted;
            for material in materials {
                use_material(tx, *clan, *by, event, *material, at).await?;
            }
            let from = (*from_level, *total_seconds);
            start_upgrade(tx, *clan, *building_id, from, *ends_at).await
        }
        ClanChange::FinishUpgrade {
            clan,
            building_id,
            from_level,
            grade,
        } => finish_upgrade(tx, *clan, *building_id, *from_level, *grade, at).await,
        ClanChange::ActivateBonus { .. } | ClanChange::Repair { .. } => {
            building_bonus(tx, change, at).await
        }
        ClanChange::Premium {
            clan,
            by,
            from,
            until,
            price,
        } => {
            pay(tx, *clan, *by, ClanLogEvent::PremiumBought, *price, at).await?;
            // A purchase after the last premium ended gives the free faction change again.
            let done = sqlx::query!(
                "UPDATE game.clan
                 SET premium_ends_at = TIMESTAMPTZ 'epoch' + $3::int8 * INTERVAL '1 microsecond',
                     is_premium_nation_change_used = is_premium_nation_change_used
                         AND premium_ends_at > TIMESTAMPTZ 'epoch' + $4::int8 * INTERVAL '1 microsecond'
                 WHERE clan_id = $1 AND disbanded_at IS NULL
                   AND premium_ends_at IS NOT DISTINCT FROM
                       TIMESTAMPTZ 'epoch' + $2::int8 * INTERVAL '1 microsecond'",
                clan.0,
                from.map(|end| end.as_microsecond()),
                until.as_microsecond(),
                at.as_microsecond(),
            )
            .execute(tx)
            .await?;
            one_row(&done, refusal::STALE)
        }
        _ => Err(ClanError::Conflict(refusal::NO_CHANGE)),
    }
}

/// The bonus of a building: activated, or its uses given back by a repair.
async fn building_bonus(
    tx: &mut sqlx::PgConnection,
    change: &ClanChange,
    at: Timestamp,
) -> Result<(), ClanError> {
    match change {
        &ClanChange::ActivateBonus {
            clan,
            by,
            building_id,
            uses_before,
            maximum_uses,
            ends_at,
            available_at,
        } => {
            lock_clan(tx, clan).await?;
            let done = sqlx::query!(
                "UPDATE game.clan_building
                 SET bonus_uses = bonus_uses + 1,
                     bonus_ends_at = TIMESTAMPTZ 'epoch' + $5::int8 * INTERVAL '1 microsecond',
                     bonus_available_at = TIMESTAMPTZ 'epoch' + $6::int8 * INTERVAL '1 microsecond'
                 WHERE clan_id = $1 AND building_id = $2 AND level > 0
                   AND bonus_uses = $3 AND bonus_uses < $4
                   AND COALESCE(bonus_available_at, '-infinity')
                       <= TIMESTAMPTZ 'epoch' + $7::int8 * INTERVAL '1 microsecond'",
                clan.0,
                building_id,
                uses_before,
                maximum_uses,
                ends_at.as_microsecond(),
                available_at.as_microsecond(),
                at.as_microsecond(),
            )
            .execute(&mut *tx)
            .await?;
            one_row(&done, refusal::STALE)?;
            note(tx, clan, Some(by), ClanLogEvent::BonusActivated, at).await
        }
        ClanChange::Repair {
            clan,
            by,
            building_id,
            uses_before,
            materials,
        } => {
            lock_clan(tx, *clan).await?;
            let event = ClanLogEvent::Repaired;
            note(tx, *clan, Some(*by), event, at).await?;
            for material in materials {
                use_material(tx, *clan, *by, event, *material, at).await?;
            }
            let done = sqlx::query!(
                "UPDATE game.clan_building SET bonus_uses = 0
                 WHERE clan_id = $1 AND building_id = $2 AND bonus_uses = $3 AND bonus_uses > 0",
                clan.0,
                *building_id,
                *uses_before,
            )
            .execute(tx)
            .await?;
            one_row(&done, refusal::STALE)
        }
        _ => Err(ClanError::Conflict(refusal::NO_CHANGE)),
    }
}

/// Adds `amount` to what `member` donated of `currency`, where it was `before`: a donation applied twice
/// finds another total.
async fn count_donation(
    tx: &mut sqlx::PgConnection,
    clan: ClanId,
    member: CharacterId,
    currency: ClanCurrency,
    amount: i64,
    before: i64,
) -> Result<(), ClanError> {
    let add = Balances::of(currency, amount);
    let done = sqlx::query!(
        "UPDATE game.clan_member
         SET donated_gold = donated_gold + $3, donated_battle_points = donated_battle_points + $4,
             donated_cash = donated_cash + $5, donated_action_points = donated_action_points + $6
         WHERE character_id = $1 AND clan_id = $2
           AND CASE $7::int2 WHEN 1 THEN donated_gold WHEN 2 THEN donated_battle_points
                             WHEN 3 THEN donated_cash WHEN 4 THEN donated_action_points END = $8",
        member.0,
        clan.0,
        add.gold,
        add.battle_points,
        add.cash,
        add.action_points,
        currency.code(),
        before,
    )
    .execute(tx)
    .await?;
    one_row(&done, refusal::NO_MEMBER)
}

/// Puts `amount` pieces of a material into the Warehouse; a new kind needs a place.
async fn store_material(
    tx: &mut sqlx::PgConnection,
    clan: ClanId,
    (item_id, amount): (i32, i32),
    kind_limit: i64,
) -> Result<i64, ClanError> {
    sqlx::query_scalar!(
        "INSERT INTO game.clan_material AS m (clan_id, item_id, amount)
         SELECT $1::int4, $2::int4, $3::int8
         WHERE EXISTS (SELECT 1 FROM game.clan_material WHERE clan_id = $1 AND item_id = $2)
            OR (SELECT count(*) FROM game.clan_material WHERE clan_id = $1) < $4
         ON CONFLICT (clan_id, item_id) DO UPDATE SET amount = m.amount + excluded.amount
         RETURNING amount",
        clan.0,
        item_id,
        i64::from(amount),
        kind_limit,
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(ClanError::Conflict(refusal::MATERIALS))
}

/// Refuses who is no member of `clan`.
async fn is_member(
    tx: &mut sqlx::PgConnection,
    clan: ClanId,
    member: CharacterId,
) -> Result<(), ClanError> {
    let is_member = sqlx::query_scalar!(
        r#"SELECT count(*) AS "is_member!" FROM game.clan_member
           WHERE character_id = $1 AND clan_id = $2"#,
        member.0,
        clan.0,
    )
    .fetch_one(&mut *tx)
    .await?;
    if is_member != 1 {
        return Err(ClanError::Conflict(refusal::NO_MEMBER));
    }
    Ok(())
}

/// Takes `amount` pieces of a material out of the Warehouse; the row goes with the last piece. The clan's
/// row is locked.
async fn use_material(
    tx: &mut sqlx::PgConnection,
    clan: ClanId,
    by: CharacterId,
    event: ClanLogEvent,
    (item_id, amount): (i32, i32),
    at: Timestamp,
) -> Result<(), ClanError> {
    let amount = i64::from(amount);
    let left = sqlx::query_scalar!(
        "SELECT amount FROM game.clan_material WHERE clan_id = $1 AND item_id = $2 FOR UPDATE",
        clan.0,
        item_id,
    )
    .fetch_optional(&mut *tx)
    .await?
    .and_then(|held| held.checked_sub(amount))
    .filter(|left| *left >= 0)
    .ok_or(ClanError::Conflict(refusal::MATERIALS))?;
    if left == 0 {
        sqlx::query!(
            "DELETE FROM game.clan_material WHERE clan_id = $1 AND item_id = $2",
            clan.0,
            item_id,
        )
        .execute(&mut *tx)
        .await?;
    } else {
        sqlx::query!(
            "UPDATE game.clan_material SET amount = amount - $3 WHERE clan_id = $1 AND item_id = $2",
            clan.0,
            item_id,
            amount,
        )
        .execute(&mut *tx)
        .await?;
    }
    let taken = amount.saturating_neg();
    note_material(tx, clan, by, event, (item_id, taken, left), at).await
}

async fn start_upgrade(
    tx: &mut sqlx::PgConnection,
    clan: ClanId,
    building_id: i32,
    (from_level, total_seconds): (i32, i32),
    ends_at: Timestamp,
) -> Result<(), ClanError> {
    let ends = ends_at.as_microsecond();
    let done = if from_level == 0 {
        // No row is level 0; one that exists is being built already.
        sqlx::query!(
            "INSERT INTO game.clan_building
                 (clan_id, building_id, level, upgrade_ends_at, upgrade_total_seconds)
             VALUES ($1, $2, 0, TIMESTAMPTZ 'epoch' + $3::int8 * INTERVAL '1 microsecond', $4)
             ON CONFLICT (clan_id, building_id) DO NOTHING",
            clan.0,
            building_id,
            ends,
            total_seconds,
        )
        .execute(tx)
        .await?
    } else {
        sqlx::query!(
            "UPDATE game.clan_building
             SET upgrade_ends_at = TIMESTAMPTZ 'epoch' + $4::int8 * INTERVAL '1 microsecond',
                 upgrade_total_seconds = $5
             WHERE clan_id = $1 AND building_id = $2 AND level = $3 AND upgrade_ends_at IS NULL",
            clan.0,
            building_id,
            from_level,
            ends,
            total_seconds,
        )
        .execute(tx)
        .await?
    };
    one_row(&done, refusal::STALE)
}

async fn finish_upgrade(
    tx: &mut sqlx::PgConnection,
    clan: ClanId,
    building_id: i32,
    from_level: i32,
    grade: Option<i16>,
    at: Timestamp,
) -> Result<(), ClanError> {
    lock_clan(tx, clan).await?;
    let done = sqlx::query!(
        "UPDATE game.clan_building SET level = level + 1, upgrade_ends_at = NULL, sped_up_seconds = 0,
                upgrade_total_seconds = NULL
         WHERE clan_id = $1 AND building_id = $2 AND level = $3
           AND upgrade_ends_at <= TIMESTAMPTZ 'epoch' + $4::int8 * INTERVAL '1 microsecond'",
        clan.0,
        building_id,
        from_level,
        at.as_microsecond(),
    )
    .execute(&mut *tx)
    .await?;
    one_row(&done, refusal::STALE)?;
    if let Some(grade) = grade {
        sqlx::query!(
            "UPDATE game.clan SET grade = $2 WHERE clan_id = $1",
            clan.0,
            grade
        )
        .execute(&mut *tx)
        .await?;
    }
    note(tx, clan, None, ClanLogEvent::UpgradeFinished, at).await
}

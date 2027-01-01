//! Applies a clan record in Postgres ([`super`] has the rules): membership here, money in [`super::bank`], the ends in
//! [`super::ending`].

use jiff::Timestamp;
use ro_util::{CharacterId, ClanId};
use sqlx::PgPool;

use super::codes::{Balances, ClanAuthority, ClanLogEvent};
use super::record::{ClanChange, ClanRecord, Founding, Recruitment};
use super::{ClanCommitted, ClanError, bank, ending, item_bank, nation, refusal};
use crate::repo::economy_log;
use crate::repo::item_owner::Owners;
use crate::repo::social::one_row;
use crate::repo::{item_pg, points, trade, violated_constraint};

/// The unique index of the living clans' names.
const NAME_KEY: &str = "clan_name_key";
/// The unique index of the living clans' waiting names (K392).
const PENDING_NAME_KEY: &str = "clan_pending_name_key";
/// The key "one clan per character".
const MEMBER_KEY: &str = "clan_member_pkey";
/// The key "a character leads one living clan".
const LEADER_KEY: &str = "clan_leader_character_id_key";
/// The key "a character asks a clan once".
const APPLICATION_KEY: &str = "clan_application_clan_id_character_id_key";

/// What a failed statement means for the record.
fn refused(error: sqlx::Error) -> ClanError {
    match violated_constraint(&error) {
        Some(NAME_KEY | PENDING_NAME_KEY) => ClanError::NameTaken,
        Some(MEMBER_KEY | LEADER_KEY) => ClanError::Conflict(refusal::HAS_CLAN),
        Some(APPLICATION_KEY) => ClanError::Conflict(refusal::NO_APPLICATION),
        _ => ClanError::from(error),
    }
}

/// Applies `record` in one database transaction.
pub(super) async fn apply(pool: PgPool, record: ClanRecord) -> Result<ClanCommitted, ClanError> {
    if !record.is_valid() {
        return Err(ClanError::Conflict(refusal::NO_CHANGE));
    }
    let mut tx = pool.begin().await?;
    item_pg::defer_slot_keys(&mut tx).await?;
    // The account, the character and its items before the clan (the lock order).
    if let Some(side) = &record.points {
        points::take(&mut tx, side.character, &side.carried, &side.change).await?;
        for entry in &side.log {
            let other = side.counterpart;
            economy_log::insert(&mut tx, side.character, record.at, other, entry).await?;
        }
    }
    if let Some(side) = &record.character_side {
        trade::lock_characters(&mut tx, &[side.character]).await?;
        if let ClanChange::DonateMaterial { item_id, .. } = &record.change {
            bank::check_items(&mut tx, side, *item_id).await?;
        }
        if is_bank_move(&record.change) {
            // The item's own row travels: only what was used before goes first ([`item_bank`]).
            let owners = Owners::of_character(side.character.0);
            for carried in &side.carried {
                item_pg::apply_op(&mut tx, owners, &carried.op()).await?;
            }
        } else {
            item_pg::apply_in(&mut tx, side).await?;
        }
        item_pg::write_log(&mut tx, side).await?;
    }
    let committed = match (&record.change, &record.character_side) {
        (
            ClanChange::BankDeposit {
                clan,
                item,
                held,
                gate,
                ..
            },
            Some(side),
        ) => {
            item_bank::deposit(&mut tx, *clan, side, (*item, *held), *gate, record.at).await?;
            ClanCommitted::default()
        }
        (
            ClanChange::BankWithdraw {
                clan, item, held, ..
            },
            Some(side),
        ) => {
            item_bank::withdraw(&mut tx, *clan, side, (*item, *held), record.at).await?;
            ClanCommitted::default()
        }
        (other, _) => change(&mut tx, other, record.at).await?,
    };
    item_pg::check_deferred_keys(&mut tx).await?;
    item_pg::commit(tx).await?;
    Ok(committed)
}

const fn is_bank_move(change: &ClanChange) -> bool {
    matches!(
        change,
        ClanChange::BankDeposit { .. } | ClanChange::BankWithdraw { .. }
    )
}

/// Locks the living clan `clan` until the transaction ends; its balances.
pub(super) async fn lock_clan(
    tx: &mut sqlx::PgConnection,
    clan: ClanId,
) -> Result<Balances, ClanError> {
    let row = sqlx::query!(
        "SELECT gold, battle_points, cash, action_points, bank_gold FROM game.clan
         WHERE clan_id = $1 AND disbanded_at IS NULL
         FOR NO KEY UPDATE",
        clan.0
    )
    .fetch_optional(tx)
    .await?
    .ok_or(ClanError::Conflict(refusal::NO_CLAN))?;
    Ok(Balances {
        gold: row.gold,
        battle_points: row.battle_points,
        cash: row.cash,
        action_points: row.action_points,
        bank_gold: row.bank_gold,
    })
}

/// A diary entry without an amount.
pub(super) async fn note(
    tx: &mut sqlx::PgConnection,
    clan: ClanId,
    who: Option<CharacterId>,
    event: ClanLogEvent,
    at: Timestamp,
) -> Result<(), ClanError> {
    sqlx::query!(
        "INSERT INTO game.clan_log (clan_id, character_id, event_kind, happened_at)
         VALUES ($1, $2, $3, TIMESTAMPTZ 'epoch' + $4::int8 * INTERVAL '1 microsecond')",
        clan.0,
        who.map(|who| who.0),
        event.code(),
        at.as_microsecond(),
    )
    .execute(tx)
    .await?;
    Ok(())
}

async fn change(
    tx: &mut sqlx::PgConnection,
    change: &ClanChange,
    at: Timestamp,
) -> Result<ClanCommitted, ClanError> {
    match change {
        ClanChange::Found(founding) => {
            let clan = found(tx, founding, at).await?;
            return Ok(ClanCommitted {
                founded: Some(clan),
                ..ClanCommitted::default()
            });
        }
        ClanChange::Kick {
            clan,
            member,
            refund,
        } => {
            let refund = ending::kick(tx, *clan, *member, refund, at).await?;
            return Ok(ClanCommitted {
                refund: Some(refund),
                ..ClanCommitted::default()
            });
        }
        ClanChange::Rename {
            clan,
            from,
            to,
            by,
            price,
            shows_at,
        } => {
            lock_clan(tx, *clan).await?;
            hold_name(tx, to, Some(*clan)).await?;
            // K392: the name waits; a clan waits for one name at a time.
            let done = sqlx::query!(
                "UPDATE game.clan
                 SET pending_name = $3,
                     pending_name_at = TIMESTAMPTZ 'epoch' + $4::int8 * INTERVAL '1 microsecond'
                 WHERE clan_id = $1 AND name = $2 AND disbanded_at IS NULL AND pending_name IS NULL",
                clan.0,
                from,
                to,
                shows_at.as_microsecond(),
            )
            .execute(&mut *tx)
            .await
            .map_err(refused)?;
            one_row(&done, refusal::STALE)?;
            bank::pay(tx, *clan, *by, ClanLogEvent::Renamed, *price, at).await?;
        }
        ClanChange::ShowName { clan, from, to } => {
            let done = sqlx::query!(
                "UPDATE game.clan
                 SET name = pending_name, pending_name = NULL, pending_name_at = NULL,
                     name_changed_at = TIMESTAMPTZ 'epoch' + $4::int8 * INTERVAL '1 microsecond'
                 WHERE clan_id = $1 AND name = $2 AND pending_name = $3 AND disbanded_at IS NULL
                   AND pending_name_at <= TIMESTAMPTZ 'epoch' + $4::int8 * INTERVAL '1 microsecond'",
                clan.0,
                from,
                to,
                at.as_microsecond(),
            )
            .execute(&mut *tx)
            .await
            .map_err(refused)?;
            one_row(&done, refusal::STALE)?;
            note(tx, *clan, None, ClanLogEvent::NameShown, at).await?;
        }
        ClanChange::Nation(change) => nation::change(tx, change, at).await?,
        ClanChange::Notice { clan, notice } => {
            let done = sqlx::query!(
                "UPDATE game.clan SET notice = $2 WHERE clan_id = $1 AND disbanded_at IS NULL",
                clan.0,
                notice,
            )
            .execute(tx)
            .await?;
            one_row(&done, refusal::NO_CLAN)?;
        }
        ClanChange::Recruit { clan, recruitment } => recruit(tx, *clan, recruitment).await?,
        ClanChange::Apply {
            clan,
            character,
            replaces,
        } => {
            trade::lock_characters(tx, &[*character]).await?;
            lock_clan(tx, *clan).await?;
            // K357 (7), P9-426: the oldest goes to make room; gone meanwhile, the list is another by now.
            if let Some(oldest) = replaces {
                let done = sqlx::query!(
                    "DELETE FROM game.clan_application WHERE clan_id = $1 AND character_id = $2",
                    clan.0,
                    oldest.0,
                )
                .execute(&mut *tx)
                .await?;
                one_row(&done, refusal::NO_APPLICATION)?;
            }
            let id = sqlx::query_scalar!(
                "INSERT INTO game.clan_application (clan_id, character_id, created_at)
                 SELECT $1::int4, $2::int8, TIMESTAMPTZ 'epoch' + $3::int8 * INTERVAL '1 microsecond'
                 WHERE NOT EXISTS (SELECT 1 FROM game.clan_member WHERE character_id = $2)
                 RETURNING clan_application_id",
                clan.0,
                character.0,
                at.as_microsecond(),
            )
            .fetch_optional(tx)
            .await
            .map_err(refused)?
            .ok_or(ClanError::Conflict(refusal::HAS_CLAN))?;
            return Ok(ClanCommitted {
                application: Some(id),
                ..ClanCommitted::default()
            });
        }
        ClanChange::DropApplication { clan, character } => {
            let done = sqlx::query!(
                "DELETE FROM game.clan_application WHERE clan_id = $1 AND character_id = $2",
                clan.0,
                character.0,
            )
            .execute(tx)
            .await?;
            one_row(&done, refusal::NO_APPLICATION)?;
        }
        ClanChange::Join {
            clan,
            character,
            member_limit,
        } => join(tx, *clan, *character, *member_limit, at).await?,
        ClanChange::Leave { clan, member } => leave(tx, *clan, *member, at).await?,
        ClanChange::Assistant {
            clan,
            member,
            appoint,
            limit,
        } => assistant(tx, *clan, *member, *appoint, *limit, at).await?,
        ClanChange::Leader { clan, from, to } => leader(tx, *clan, *from, *to, at).await?,
        ClanChange::Disband { clan, leader } => ending::disband(tx, *clan, *leader, at).await?,
        ClanChange::FormAlliance {
            parent,
            child,
            left_before,
        } => form_alliance(tx, *parent, *child, *left_before, at).await?,
        ClanChange::EndAlliance { parent, child } => {
            end_alliance(tx, *parent, *child, at).await?;
        }
        ClanChange::Donate { .. }
        | ClanChange::DonateMaterial { .. }
        | ClanChange::BuyMaterial { .. }
        | ClanChange::DestroyMaterial { .. }
        | ClanChange::BankCoins { .. }
        | ClanChange::SpeedUp { .. }
        | ClanChange::BankMove { .. }
        | ClanChange::Cape { .. }
        | ClanChange::StartUpgrade { .. }
        | ClanChange::FinishUpgrade { .. }
        | ClanChange::ActivateBonus { .. }
        | ClanChange::Repair { .. }
        | ClanChange::Premium { .. } => bank::change(tx, change, at).await?,
        // Never without the member's side ([`ClanRecord::is_valid`]).
        ClanChange::BankDeposit { .. } | ClanChange::BankWithdraw { .. } => {
            return Err(ClanError::Conflict(refusal::NO_CHANGE));
        }
    }
    Ok(ClanCommitted::default())
}

/// Holds the folded `name` until the transaction ends and checks that no living clan but `but` shows it or waits
/// for it (K392): a founding and a bought name of the same letters wait for each other here, so the two unique
/// indexes, each of one column, are enough.
async fn hold_name(
    tx: &mut sqlx::PgConnection,
    name: &str,
    but: Option<ClanId>,
) -> Result<(), ClanError> {
    // A key of its own, apart from the character names' (`repo::character`).
    sqlx::query!(
        r#"SELECT pg_advisory_xact_lock(hashtextextended('clan:' || lower($1::text COLLATE "C"), 0))"#,
        name,
    )
    .execute(&mut *tx)
    .await?;
    let taken = sqlx::query_scalar!(
        r#"SELECT EXISTS (
               SELECT 1 FROM game.clan
               WHERE disbanded_at IS NULL AND ($2::int4 IS NULL OR clan_id <> $2)
                 AND (lower(name COLLATE "C") = lower($1::text COLLATE "C")
                      OR lower(pending_name COLLATE "C") = lower($1::text COLLATE "C"))
           ) AS "taken!""#,
        name,
        but.map(|clan| clan.0),
    )
    .fetch_one(&mut *tx)
    .await?;
    if taken {
        return Err(ClanError::NameTaken);
    }
    Ok(())
}

async fn found(
    tx: &mut sqlx::PgConnection,
    founding: &Founding,
    at: Timestamp,
) -> Result<ClanId, ClanError> {
    hold_name(tx, &founding.name, None).await?;
    let recruitment = &founding.recruitment;
    let clan = sqlx::query_scalar!(
        "INSERT INTO game.clan
             (name, nation, type_flag, grade, notice, description, symbol, application_type,
              minimum_level, minimum_points, leader_character_id, created_at)
         SELECT $1::text, c.nation, $3::int2, $4::int2, '', $5::text, $6::int4, $7::int2, $8::int4,
                $9::int8, c.character_id,
                TIMESTAMPTZ 'epoch' + $10::int8 * INTERVAL '1 microsecond'
         FROM game.character c WHERE c.character_id = $2 AND c.deleted_at IS NULL
         RETURNING clan_id",
        founding.name,
        founding.leader.0,
        founding.type_flag,
        founding.grade,
        recruitment.description,
        founding.symbol,
        recruitment.application_type,
        recruitment.minimum_level,
        recruitment.minimum_points,
        at.as_microsecond(),
    )
    .fetch_optional(&mut *tx)
    .await
    .map_err(refused)?
    .map(ClanId)
    .ok_or(ClanError::Conflict(refusal::NO_MEMBER))?;
    insert_member(tx, clan, founding.leader, ClanAuthority::Leader, at).await?;
    note(tx, clan, Some(founding.leader), ClanLogEvent::Founded, at).await?;
    Ok(clan)
}

/// A new member, and the end of all its applications.
async fn insert_member(
    tx: &mut sqlx::PgConnection,
    clan: ClanId,
    character: CharacterId,
    authority: ClanAuthority,
    at: Timestamp,
) -> Result<(), ClanError> {
    sqlx::query!(
        "INSERT INTO game.clan_member (character_id, clan_id, authority, joined_at)
         VALUES ($1, $2, $3, TIMESTAMPTZ 'epoch' + $4::int8 * INTERVAL '1 microsecond')",
        character.0,
        clan.0,
        authority.code(),
        at.as_microsecond(),
    )
    .execute(&mut *tx)
    .await
    .map_err(refused)?;
    drop_applications(tx, character).await
}

/// Removes every application of `character`.
pub(in crate::repo) async fn drop_applications(
    tx: &mut sqlx::PgConnection,
    character: CharacterId,
) -> Result<(), ClanError> {
    sqlx::query!(
        "DELETE FROM game.clan_application WHERE character_id = $1",
        character.0
    )
    .execute(tx)
    .await?;
    Ok(())
}

async fn recruit(
    tx: &mut sqlx::PgConnection,
    clan: ClanId,
    recruitment: &Recruitment,
) -> Result<(), ClanError> {
    let done = sqlx::query!(
        "UPDATE game.clan
         SET description = $2, application_type = $3, minimum_level = $4, minimum_points = $5
         WHERE clan_id = $1 AND disbanded_at IS NULL",
        clan.0,
        recruitment.description,
        recruitment.application_type,
        recruitment.minimum_level,
        recruitment.minimum_points,
    )
    .execute(tx)
    .await?;
    one_row(&done, refusal::NO_CLAN)
}

async fn join(
    tx: &mut sqlx::PgConnection,
    clan: ClanId,
    character: CharacterId,
    member_limit: i64,
    at: Timestamp,
) -> Result<(), ClanError> {
    trade::lock_characters(tx, &[character]).await?;
    // The clan's row is locked, so the members cannot change while they are counted.
    lock_clan(tx, clan).await?;
    let fits = sqlx::query_scalar!(
        r#"SELECT k.nation = c.nation
                  AND (SELECT count(*) FROM game.clan_member m WHERE m.clan_id = k.clan_id) < $3
                  AS "fits!"
           FROM game.clan k, game.character c WHERE k.clan_id = $1 AND c.character_id = $2"#,
        clan.0,
        character.0,
        member_limit,
    )
    .fetch_one(&mut *tx)
    .await?;
    if !fits {
        return Err(ClanError::Conflict(refusal::CANNOT_JOIN));
    }
    insert_member(tx, clan, character, ClanAuthority::Member, at).await?;
    note(tx, clan, Some(character), ClanLogEvent::Joined, at).await
}

/// Ends the membership of `member`, who is not the leader; nothing comes back.
pub(in crate::repo) async fn leave(
    tx: &mut sqlx::PgConnection,
    clan: ClanId,
    member: CharacterId,
    at: Timestamp,
) -> Result<(), ClanError> {
    lock_clan(tx, clan).await?;
    let done = sqlx::query!(
        "DELETE FROM game.clan_member
         WHERE character_id = $1 AND clan_id = $2 AND authority <> $3",
        member.0,
        clan.0,
        ClanAuthority::Leader.code(),
    )
    .execute(&mut *tx)
    .await?;
    one_row(&done, refusal::NO_MEMBER)?;
    note(tx, clan, Some(member), ClanLogEvent::Left, at).await
}

/// Changes the rank of `member` from `from` to `to`.
async fn set_rank(
    tx: &mut sqlx::PgConnection,
    clan: ClanId,
    member: CharacterId,
    from: ClanAuthority,
    to: ClanAuthority,
) -> Result<(), ClanError> {
    let done = sqlx::query!(
        "UPDATE game.clan_member SET authority = $4
         WHERE character_id = $1 AND clan_id = $2 AND authority = $3",
        member.0,
        clan.0,
        from.code(),
        to.code(),
    )
    .execute(tx)
    .await?;
    one_row(&done, refusal::NO_MEMBER)
}

async fn assistant(
    tx: &mut sqlx::PgConnection,
    clan: ClanId,
    member: CharacterId,
    appoint: bool,
    limit: i64,
    at: Timestamp,
) -> Result<(), ClanError> {
    lock_clan(tx, clan).await?;
    let (rank, plain) = (ClanAuthority::Assistant, ClanAuthority::Member);
    if !appoint {
        set_rank(tx, clan, member, rank, plain).await?;
        return note(tx, clan, Some(member), ClanLogEvent::AssistantDismissed, at).await;
    }
    set_rank(tx, clan, member, plain, rank).await?;
    let assistants = sqlx::query_scalar!(
        r#"SELECT count(*) AS "assistants!" FROM game.clan_member
           WHERE clan_id = $1 AND authority = $2"#,
        clan.0,
        rank.code(),
    )
    .fetch_one(&mut *tx)
    .await?;
    if assistants > limit {
        return Err(ClanError::Conflict(refusal::ASSISTANTS));
    }
    note(tx, clan, Some(member), ClanLogEvent::AssistantAppointed, at).await
}

async fn leader(
    tx: &mut sqlx::PgConnection,
    clan: ClanId,
    from: CharacterId,
    to: CharacterId,
    at: Timestamp,
) -> Result<(), ClanError> {
    lock_clan(tx, clan).await?;
    let code = sqlx::query_scalar!(
        "SELECT authority FROM game.clan_member WHERE character_id = $1 AND clan_id = $2",
        to.0,
        clan.0,
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(ClanError::Conflict(refusal::NO_MEMBER))?;
    let rank = ClanAuthority::from_code(code)
        .filter(|rank| *rank != ClanAuthority::Leader)
        .ok_or(ClanError::Conflict(refusal::NO_MEMBER))?;
    set_rank(tx, clan, from, ClanAuthority::Leader, rank).await?;
    set_rank(tx, clan, to, rank, ClanAuthority::Leader).await?;
    let done = sqlx::query!(
        "UPDATE game.clan SET leader_character_id = $3
         WHERE clan_id = $1 AND leader_character_id = $2",
        clan.0,
        from.0,
        to.0,
    )
    .execute(&mut *tx)
    .await
    .map_err(refused)?;
    one_row(&done, refusal::NO_MEMBER)?;
    note(tx, clan, Some(to), ClanLogEvent::LeaderChanged, at).await
}

/// Locks two living clans, the lower number first.
async fn lock_pair(tx: &mut sqlx::PgConnection, a: ClanId, b: ClanId) -> Result<(), ClanError> {
    for clan in [a.min(b), a.max(b)] {
        lock_clan(tx, clan).await?;
    }
    Ok(())
}

async fn form_alliance(
    tx: &mut sqlx::PgConnection,
    parent: ClanId,
    child: ClanId,
    left_before: Timestamp,
    at: Timestamp,
) -> Result<(), ClanError> {
    lock_pair(tx, parent, child).await?;
    // Neither has an ally as parent or as child, so no chain and no circle can form.
    let done = sqlx::query!(
        "UPDATE game.clan c SET alliance_parent_clan_id = p.clan_id
         FROM game.clan p
         WHERE c.clan_id = $2 AND p.clan_id = $1 AND c.nation = p.nation
           AND c.alliance_parent_clan_id IS NULL AND p.alliance_parent_clan_id IS NULL
           AND NOT EXISTS (SELECT 1 FROM game.clan o WHERE o.alliance_parent_clan_id IN ($1, $2))
           AND COALESCE(c.alliance_left_at, '-infinity')
               <= TIMESTAMPTZ 'epoch' + $3::int8 * INTERVAL '1 microsecond'
           AND COALESCE(p.alliance_left_at, '-infinity')
               <= TIMESTAMPTZ 'epoch' + $3::int8 * INTERVAL '1 microsecond'",
        parent.0,
        child.0,
        left_before.as_microsecond(),
    )
    .execute(&mut *tx)
    .await?;
    one_row(&done, refusal::ALLIANCE)?;
    for clan in [parent, child] {
        note(tx, clan, None, ClanLogEvent::AllianceFormed, at).await?;
    }
    Ok(())
}

async fn end_alliance(
    tx: &mut sqlx::PgConnection,
    parent: ClanId,
    child: ClanId,
    at: Timestamp,
) -> Result<(), ClanError> {
    lock_pair(tx, parent, child).await?;
    let done = sqlx::query!(
        "UPDATE game.clan SET alliance_parent_clan_id = NULL
         WHERE clan_id = $2 AND alliance_parent_clan_id = $1",
        parent.0,
        child.0,
    )
    .execute(&mut *tx)
    .await?;
    one_row(&done, refusal::ALLIANCE)?;
    sqlx::query!(
        "UPDATE game.clan
         SET alliance_left_at = TIMESTAMPTZ 'epoch' + $3::int8 * INTERVAL '1 microsecond'
         WHERE clan_id IN ($1, $2)",
        parent.0,
        child.0,
        at.as_microsecond(),
    )
    .execute(&mut *tx)
    .await?;
    for clan in [parent, child] {
        note(tx, clan, None, ClanLogEvent::AllianceEnded, at).await?;
    }
    Ok(())
}

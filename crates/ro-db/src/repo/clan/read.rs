//! Reads clans from Postgres.

use std::collections::{BTreeMap, HashMap};

use ro_util::{CharacterId, ClanId};
use sqlx::PgPool;

use super::codes::{Balances, ClanAuthority, ClanCurrency, ClanLogEvent};
use super::record::Recruitment;
use super::{
    ClanApplicationRow, ClanBuildingRow, ClanLogRow, ClanMaterialRow, ClanMemberRow, ClanRow,
    ClanState,
};
use crate::DbError;
use crate::repo::character::{CharacterItem, fetch_server_items};
use crate::repo::timestamp;

/// Every read of the transaction sees one snapshot.
const BEGIN_SNAPSHOT: &str = "BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY";

fn optional(column: &'static str, micros: Option<i64>) -> Result<Option<jiff::Timestamp>, DbError> {
    micros.map(|us| timestamp(column, us)).transpose()
}

async fn rows(
    conn: &mut sqlx::PgConnection,
    id: Option<i32>,
) -> Result<BTreeMap<i32, ClanState>, DbError> {
    let rows = sqlx::query!(
        r#"SELECT clan_id, name, nation, type_flag, grade, notice, description, symbol,
                  application_type, minimum_level, minimum_points, leader_character_id, cape_id,
                  alliance_parent_clan_id, gold, battle_points, cash, action_points, bank_gold,
                  is_premium_nation_change_used,
                  (extract(epoch FROM alliance_left_at) * 1000000)::bigint AS left_us,
                  (extract(epoch FROM premium_ends_at) * 1000000)::bigint AS premium_us,
                  (extract(epoch FROM created_at) * 1000000)::bigint AS "created_us!",
                  (extract(epoch FROM name_changed_at) * 1000000)::bigint AS renamed_us,
                  pending_name,
                  (extract(epoch FROM pending_name_at) * 1000000)::bigint AS pending_us
           FROM game.clan
           WHERE disbanded_at IS NULL AND ($1::int4 IS NULL OR clan_id = $1)"#,
        id
    )
    .fetch_all(conn)
    .await?;
    rows.into_iter()
        .map(|r| {
            let clan = ClanRow {
                id: ClanId(r.clan_id),
                name: r.name,
                nation: r.nation,
                type_flag: r.type_flag,
                grade: r.grade,
                notice: r.notice,
                recruitment: Recruitment {
                    description: r.description,
                    application_type: r.application_type,
                    minimum_level: r.minimum_level,
                    minimum_points: r.minimum_points,
                },
                symbol: r.symbol,
                leader: CharacterId(r.leader_character_id),
                cape_id: r.cape_id,
                alliance_parent: r.alliance_parent_clan_id.map(ClanId),
                alliance_left_at: optional("alliance_left_at", r.left_us)?,
                balances: Balances {
                    gold: r.gold,
                    battle_points: r.battle_points,
                    cash: r.cash,
                    action_points: r.action_points,
                    bank_gold: r.bank_gold,
                },
                premium_ends_at: optional("premium_ends_at", r.premium_us)?,
                is_premium_nation_change_used: r.is_premium_nation_change_used,
                created_at: timestamp("created_at", r.created_us)?,
                name_changed_at: optional("name_changed_at", r.renamed_us)?,
                pending_name: r.pending_name,
                pending_name_at: optional("pending_name_at", r.pending_us)?,
            };
            let state = ClanState {
                clan,
                members: Vec::new(),
                applications: Vec::new(),
                buildings: Vec::new(),
                materials: Vec::new(),
                bank: Vec::new(),
            };
            Ok((r.clan_id, state))
        })
        .collect()
}

/// The living clans (or the one with `id`) with everything that belongs to them.
pub(super) async fn clans(pool: PgPool, id: Option<ClanId>) -> Result<Vec<ClanState>, DbError> {
    let id = id.map(|id| id.0);
    let mut tx = pool.begin_with(BEGIN_SNAPSHOT).await?;
    let mut clans = rows(&mut tx, id).await?;
    let members = sqlx::query!(
        r#"SELECT m.clan_id, m.character_id, m.authority, m.donated_gold, m.donated_battle_points,
                  m.donated_cash, m.donated_action_points, c.name, c.class, c.level, c.awake_level,
                  (extract(epoch FROM m.joined_at) * 1000000)::bigint AS "joined_us!",
                  (extract(epoch FROM c.logged_out_at) * 1000000)::bigint AS logged_out_us
           FROM game.clan_member m JOIN game.character c ON c.character_id = m.character_id
           WHERE $1::int4 IS NULL OR m.clan_id = $1
           ORDER BY m.character_id"#,
        id
    )
    .fetch_all(&mut *tx)
    .await?;
    for r in members {
        let row = ClanMemberRow {
            character: CharacterId(r.character_id),
            authority: ClanAuthority::from_code(r.authority)
                .ok_or(DbError::StoredValue("authority"))?,
            joined_at: timestamp("joined_at", r.joined_us)?,
            donated: Balances {
                gold: r.donated_gold,
                battle_points: r.donated_battle_points,
                cash: r.donated_cash,
                action_points: r.donated_action_points,
                bank_gold: 0,
            },
            name: r.name,
            class: r.class,
            level: r.level,
            awake_level: r.awake_level,
            logged_out_at: optional("logged_out_at", r.logged_out_us)?,
        };
        if let Some(state) = clans.get_mut(&r.clan_id) {
            state.members.push(row);
        }
    }
    let applications = sqlx::query!(
        r#"SELECT clan_id, clan_application_id, character_id,
                  (extract(epoch FROM created_at) * 1000000)::bigint AS "created_us!"
           FROM game.clan_application WHERE $1::int4 IS NULL OR clan_id = $1
           ORDER BY clan_application_id"#,
        id
    )
    .fetch_all(&mut *tx)
    .await?;
    for r in applications {
        let row = ClanApplicationRow {
            id: r.clan_application_id,
            character: CharacterId(r.character_id),
            created_at: timestamp("created_at", r.created_us)?,
        };
        if let Some(state) = clans.get_mut(&r.clan_id) {
            state.applications.push(row);
        }
    }
    let buildings = sqlx::query!(
        r#"SELECT clan_id, building_id, level, bonus_uses, sped_up_seconds, upgrade_total_seconds,
                  (extract(epoch FROM bonus_ends_at) * 1000000)::bigint AS bonus_ends_us,
                  (extract(epoch FROM bonus_available_at) * 1000000)::bigint AS bonus_available_us,
                  (extract(epoch FROM upgrade_ends_at) * 1000000)::bigint AS ends_us
           FROM game.clan_building WHERE $1::int4 IS NULL OR clan_id = $1
           ORDER BY clan_id, building_id"#,
        id
    )
    .fetch_all(&mut *tx)
    .await?;
    for r in buildings {
        let row = ClanBuildingRow {
            building_id: r.building_id,
            level: r.level,
            upgrade_ends_at: optional("upgrade_ends_at", r.ends_us)?,
            sped_up_seconds: r.sped_up_seconds,
            upgrade_total_seconds: r.upgrade_total_seconds,
            bonus_uses: r.bonus_uses,
            bonus_ends_at: optional("bonus_ends_at", r.bonus_ends_us)?,
            bonus_available_at: optional("bonus_available_at", r.bonus_available_us)?,
        };
        if let Some(state) = clans.get_mut(&r.clan_id) {
            state.buildings.push(row);
        }
    }
    let materials = sqlx::query!(
        "SELECT clan_id, item_id, amount FROM game.clan_material
         WHERE $1::int4 IS NULL OR clan_id = $1 ORDER BY clan_id, item_id",
        id
    )
    .fetch_all(&mut *tx)
    .await?;
    for r in materials {
        if let Some(state) = clans.get_mut(&r.clan_id) {
            state.materials.push(ClanMaterialRow {
                item_id: r.item_id,
                amount: r.amount,
            });
        }
    }
    let mut banked: HashMap<i64, CharacterItem> = fetch_server_items(&mut tx, None, None, true)
        .await?
        .into_iter()
        .map(|item| (item.serial, item))
        .collect();
    let slots = sqlx::query!(
        r#"SELECT clan_id AS "clan_id!", item_serial FROM game.inventory_slot
           WHERE clan_id IS NOT NULL AND ($1::int4 IS NULL OR clan_id = $1)
           ORDER BY clan_id, slot_number"#,
        id
    )
    .fetch_all(&mut *tx)
    .await?;
    for r in slots {
        if let (Some(state), Some(item)) =
            (clans.get_mut(&r.clan_id), banked.remove(&r.item_serial))
        {
            state.bank.push(item);
        }
    }
    tx.commit().await?;
    Ok(clans.into_values().collect())
}

/// The living clan `id` once no transaction that changed it runs any more. Every record holds the clan's
/// row until its transaction ends, a commit whose connection broke included; the lock here waits for
/// that. It is taken and released before the snapshot of the read begins, so the snapshot is newer.
pub(super) async fn decided(pool: PgPool, id: ClanId) -> Result<Option<ClanState>, DbError> {
    sqlx::query_scalar!(
        r#"SELECT 1 AS "one!" FROM game.clan WHERE clan_id = $1 FOR SHARE"#,
        id.0
    )
    .fetch_optional(&pool)
    .await?;
    Ok(clans(pool, Some(id)).await?.pop())
}

/// The clan of `member` once no record of the character runs any more ([`decided`]): a record with a
/// character's side holds the character's row.
pub(super) async fn of_member(
    pool: PgPool,
    member: CharacterId,
) -> Result<Option<ClanState>, DbError> {
    sqlx::query_scalar!(
        r#"SELECT 1 AS "one!" FROM game.character WHERE character_id = $1 FOR SHARE"#,
        member.0
    )
    .fetch_optional(&pool)
    .await?;
    let clan = sqlx::query_scalar!(
        "SELECT clan_id FROM game.clan_member WHERE character_id = $1",
        member.0
    )
    .fetch_optional(&pool)
    .await?;
    match clan {
        Some(clan) => decided(pool, ClanId(clan)).await,
        None => Ok(None),
    }
}

pub(super) async fn log(
    pool: PgPool,
    clan: ClanId,
    before: Option<i64>,
    limit: i64,
) -> Result<Vec<ClanLogRow>, DbError> {
    let rows = sqlx::query!(
        r#"SELECT clan_log_id, character_id, event_kind, currency_kind, item_id, delta,
                  balance_after,
                  (extract(epoch FROM happened_at) * 1000000)::bigint AS "happened_us!"
           FROM game.clan_log
           WHERE clan_id = $1 AND ($2::int8 IS NULL OR clan_log_id < $2)
           ORDER BY clan_log_id DESC LIMIT GREATEST($3::int8, 0)"#,
        clan.0,
        before,
        limit,
    )
    .fetch_all(&pool)
    .await?;
    rows.into_iter()
        .map(|r| {
            Ok(ClanLogRow {
                id: r.clan_log_id,
                character: r.character_id.map(CharacterId),
                event: ClanLogEvent::from_code(r.event_kind)
                    .ok_or(DbError::StoredValue("event_kind"))?,
                currency: r
                    .currency_kind
                    .map(|code| {
                        ClanCurrency::from_code(code).ok_or(DbError::StoredValue("currency_kind"))
                    })
                    .transpose()?,
                item_id: r.item_id,
                delta: r.delta,
                balance_after: r.balance_after,
                happened_at: timestamp("happened_at", r.happened_us)?,
            })
        })
        .collect()
}

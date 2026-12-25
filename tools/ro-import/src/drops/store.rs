//! Reading the display lists and the operator tables. Every query names fixed tables, binds its
//! values and is checked at compile time (K81).

use std::collections::BTreeSet;

use sqlx::PgConnection;

use super::DropError;
use super::rows::{
    Attributes, CandidateSettings, ChestCandidate, DisplayLists, DisplayRow, DropGroup,
    DropTableLink, GroupMember, MonsterSlot, OperatorRows, PoolMember, Reward, Target,
};

/// The imported tables the copy and the report read; each must have been imported.
pub(crate) const DISPLAY_TABLES: [&str; 4] = [
    "content.monster_drop_info",
    "content.monster_drop_pool_item",
    "content.exchange_reward_info",
    "content.exchange_pool_item",
];

/// Blocks other writers of the seven operator tables the copy writes until the transaction ends;
/// readers go on.
const LOCK_OPERATOR_TABLES: &str = "LOCK TABLE content.monster_drop_group, \
     content.monster_drop_group_item, content.monster_drop_table, content.monster_drop_slot, \
     content.exchange_reward_group, content.exchange_reward_group_item, content.exchange_reward \
     IN SHARE ROW EXCLUSIVE MODE";

/// Fails unless every display list was imported (`content.import_meta`): empty lists would copy nothing
/// and look like success.
pub(crate) async fn require_imported(conn: &mut PgConnection) -> Result<(), DropError> {
    let names: Vec<String> = DISPLAY_TABLES.iter().map(|t| (*t).to_owned()).collect();
    let found = sqlx::query_scalar!(
        "SELECT table_name FROM content.import_meta WHERE table_name = ANY($1)",
        &names[..]
    )
    .fetch_all(&mut *conn)
    .await?;
    let missing: Vec<String> = names.into_iter().filter(|n| !found.contains(n)).collect();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(DropError::NotImported(missing))
    }
}

/// The client build the display lists were imported from (`content.import_meta`), after
/// [`require_imported`]: all four must name the same one.
pub(crate) async fn display_build(conn: &mut PgConnection) -> Result<String, DropError> {
    let names: Vec<String> = DISPLAY_TABLES.iter().map(|t| (*t).to_owned()).collect();
    let builds = sqlx::query_scalar!(
        r#"SELECT DISTINCT client_build AS "client_build!" FROM content.import_meta
           WHERE table_name = ANY($1) ORDER BY 1"#,
        &names[..]
    )
    .fetch_all(&mut *conn)
    .await?;
    match <[String; 1]>::try_from(builds) {
        Ok([build]) => Ok(build),
        Err(builds) => Err(DropError::MixedBuilds(builds)),
    }
}

/// Takes [`LOCK_OPERATOR_TABLES`].
pub(crate) async fn lock_operator_tables(conn: &mut PgConnection) -> Result<(), DropError> {
    // runtime: a lock statement (K81)
    sqlx::query(LOCK_OPERATOR_TABLES)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

/// A row of a display list as read; the four lists name their columns differently and are read
/// under these names.
struct DisplayRecord {
    id: i32,
    owner: i32,
    item_or_pool_id: i32,
    amount: i32,
    duration: i32,
    expiration_time: i32,
    server_id: String,
}

fn display_rows(rows: Vec<DisplayRecord>) -> Vec<DisplayRow> {
    rows.into_iter()
        .map(|r| DisplayRow {
            id: r.id,
            owner: r.owner,
            item_or_pool_id: r.item_or_pool_id,
            attributes: Attributes {
                amount: r.amount,
                duration: r.duration,
                expiration_time: r.expiration_time,
            },
            server_id: r.server_id,
        })
        .collect()
}

fn pool_members(rows: Vec<DisplayRecord>) -> Vec<PoolMember> {
    display_rows(rows)
        .into_iter()
        .map(|r| PoolMember {
            id: r.id,
            pool_id: r.owner,
            item_id: r.item_or_pool_id,
            attributes: r.attributes,
            server_id: r.server_id,
        })
        .collect()
}

/// The four display lists, each in `id` order.
pub(crate) async fn display_lists(conn: &mut PgConnection) -> Result<DisplayLists, DropError> {
    let monster_rows = sqlx::query_as!(
        DisplayRecord,
        "SELECT monster_drop_info_id AS id, npc_id AS owner, item_or_pool_id, amount, duration, \
             expiration_time, server_id \
         FROM content.monster_drop_info ORDER BY monster_drop_info_id"
    )
    .fetch_all(&mut *conn)
    .await?;
    let monster_pools = sqlx::query_as!(
        DisplayRecord,
        "SELECT monster_drop_pool_item_id AS id, monster_drop_pool_id AS owner, \
             item_id AS item_or_pool_id, amount, duration, expiration_time, server_id \
         FROM content.monster_drop_pool_item ORDER BY monster_drop_pool_item_id"
    )
    .fetch_all(&mut *conn)
    .await?;
    let chest_rows = sqlx::query_as!(
        DisplayRecord,
        "SELECT exchange_reward_info_id AS id, exchange_item_id AS owner, item_or_pool_id, amount, \
             duration, expiration_time, server_id \
         FROM content.exchange_reward_info ORDER BY exchange_reward_info_id"
    )
    .fetch_all(&mut *conn)
    .await?;
    let chest_pools = sqlx::query_as!(
        DisplayRecord,
        "SELECT exchange_pool_item_id AS id, exchange_pool_id AS owner, item_id AS item_or_pool_id, \
             amount, duration, expiration_time, server_id \
         FROM content.exchange_pool_item ORDER BY exchange_pool_item_id"
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(DisplayLists {
        monster_rows: display_rows(monster_rows),
        monster_pools: pool_members(monster_pools),
        chest_rows: display_rows(chest_rows),
        chest_pools: pool_members(chest_pools),
    })
}

/// A row that breaks a check of its table (they forbid it, so the table was changed by hand).
fn inconsistent(table: &str, key: String) -> DropError {
    DropError::Source {
        table: table.to_owned(),
        key,
        msg: "names both an item and a group, or neither".to_owned(),
    }
}

/// A row of `content.monster_drop_group_item` or `content.exchange_reward_group_item` as stored.
struct MemberRecord {
    drop_group_id: i32,
    member_number: i16,
    item_id: i32,
    amount: i32,
    duration: i32,
    expiration_time: i32,
    weight: i32,
}

fn members(rows: Vec<MemberRecord>) -> Vec<GroupMember> {
    rows.into_iter()
        .map(|r| GroupMember {
            drop_group_id: r.drop_group_id,
            member_number: r.member_number,
            item_id: r.item_id,
            attributes: Attributes {
                amount: r.amount,
                duration: r.duration,
                expiration_time: r.expiration_time,
            },
            weight: r.weight,
        })
        .collect()
}

/// A row of `content.exchange_reward` as stored.
struct CandidateRecord {
    exchange_reward_id: i32,
    required_item_id: i32,
    slot_number: i16,
    group_description: String,
    zone_id: i32,
    nation: i32,
    level_minimum: i16,
    level_maximum: i16,
    item_id: Option<i32>,
    drop_group_id: Option<i32>,
    item_duration: Option<i32>,
    item_count: Option<i32>,
    rune_type: i32,
    item_flag: i16,
    item_expiration: Option<i32>,
    weight: Option<i32>,
    chance_basis_points: Option<i32>,
    is_active: bool,
    verified_on: Option<String>,
}

fn candidate(row: CandidateRecord) -> Result<ChestCandidate, DropError> {
    let CandidateRecord {
        exchange_reward_id,
        required_item_id,
        slot_number,
        group_description,
        zone_id,
        nation,
        level_minimum,
        level_maximum,
        item_id,
        drop_group_id,
        item_duration,
        item_count,
        rune_type,
        item_flag,
        item_expiration,
        weight,
        chance_basis_points,
        is_active,
        verified_on,
    } = row;
    let reward = match (
        item_id,
        drop_group_id,
        item_count,
        item_duration,
        item_expiration,
    ) {
        (Some(item_id), None, Some(amount), Some(duration), Some(expiration_time)) => {
            Reward::Item {
                item_id,
                attributes: Attributes {
                    amount,
                    duration,
                    expiration_time,
                },
            }
        }
        (None, Some(group), None, None, None) => Reward::Group(group),
        _ => {
            return Err(inconsistent(
                "content.exchange_reward",
                format!("candidate {exchange_reward_id}"),
            ));
        }
    };
    Ok(ChestCandidate {
        exchange_reward_id,
        required_item_id,
        slot_number,
        reward,
        settings: CandidateSettings {
            group_description,
            zone_id,
            nation,
            level_minimum,
            level_maximum,
            rune_type,
            item_flag,
            weight,
            chance_basis_points,
            is_active,
            verified_on,
        },
    })
}

/// The rows of the seven operator tables, each in key order.
pub(crate) async fn operator_rows(conn: &mut PgConnection) -> Result<OperatorRows, DropError> {
    let links = sqlx::query_as!(
        DropTableLink,
        "SELECT npc_id, drop_table_id FROM content.monster_drop_table ORDER BY npc_id"
    )
    .fetch_all(&mut *conn)
    .await?;
    let slots = sqlx::query!(
        "SELECT drop_table_id, slot_number, item_id, drop_group_id, drop_rate, rune_type, \
             verified_on::text AS verified_on \
         FROM content.monster_drop_slot ORDER BY drop_table_id, slot_number"
    )
    .fetch_all(&mut *conn)
    .await?;
    let monster_groups = sqlx::query_as!(
        DropGroup,
        "SELECT drop_group_id, description FROM content.monster_drop_group ORDER BY drop_group_id"
    )
    .fetch_all(&mut *conn)
    .await?;
    let monster_members = sqlx::query_as!(
        MemberRecord,
        "SELECT drop_group_id, member_number, item_id, amount, duration, expiration_time, weight \
         FROM content.monster_drop_group_item ORDER BY drop_group_id, member_number"
    )
    .fetch_all(&mut *conn)
    .await?;
    let candidates = sqlx::query_as!(
        CandidateRecord,
        "SELECT exchange_reward_id, required_item_id, slot_number, group_description, zone_id, nation, \
             level_minimum, level_maximum, item_id, drop_group_id, item_duration, item_count, rune_type, \
             item_flag, item_expiration, weight, chance_basis_points, is_active, \
             verified_on::text AS verified_on \
         FROM content.exchange_reward ORDER BY exchange_reward_id"
    )
    .fetch_all(&mut *conn)
    .await?;
    let chest_groups = sqlx::query_as!(
        DropGroup,
        "SELECT drop_group_id, description FROM content.exchange_reward_group ORDER BY drop_group_id"
    )
    .fetch_all(&mut *conn)
    .await?;
    let chest_members = sqlx::query_as!(
        MemberRecord,
        "SELECT drop_group_id, member_number, item_id, amount, duration, expiration_time, weight \
         FROM content.exchange_reward_group_item ORDER BY drop_group_id, member_number"
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(OperatorRows {
        links,
        slots: slots
            .into_iter()
            .map(|s| {
                let target = Target::from_columns(s.item_id, s.drop_group_id).ok_or_else(|| {
                    inconsistent(
                        "content.monster_drop_slot",
                        format!("drop table {} slot {}", s.drop_table_id, s.slot_number),
                    )
                })?;
                Ok(MonsterSlot {
                    drop_table_id: s.drop_table_id,
                    slot_number: s.slot_number,
                    target,
                    drop_rate: s.drop_rate,
                    rune_type: s.rune_type,
                    verified_on: s.verified_on,
                })
            })
            .collect::<Result<_, DropError>>()?,
        monster_groups,
        monster_members: members(monster_members),
        candidates: candidates
            .into_iter()
            .map(candidate)
            .collect::<Result<_, _>>()?,
        chest_groups,
        chest_members: members(chest_members),
    })
}

/// The items of `content.item` among `items`.
pub(crate) async fn known_items(
    conn: &mut PgConnection,
    items: &BTreeSet<i32>,
) -> Result<BTreeSet<i32>, DropError> {
    let wanted: Vec<i32> = items.iter().copied().collect();
    let found = sqlx::query_scalar!(
        "SELECT item_id FROM content.item WHERE item_id = ANY($1)",
        &wanted[..]
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(found.into_iter().collect())
}

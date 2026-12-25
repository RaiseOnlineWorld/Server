//! Loading the drop tables: the monster drop tables as the client's own drop generator reads them
//! (`fpl` §5.3, §5.4; K141, K143, K144; bounds in [`crate::drop_bounds`]), the item drop caps and the
//! chest lots (`docs/data/tables/monster_drop_*.md`, `item_drop_limit.md`, `exchange_reward*.md`).
//! Part of [`super`]: the same transaction, fixed-text SQL through `query!` (K81).

use std::collections::BTreeMap;

use ro_util::{ItemId, NpcId, ZoneId};
use sqlx::PgConnection;

use super::{enum_value, unsigned};
use crate::chest::{ChestChance, ChestLot, ChestTable};
use crate::drop::{
    DropGroupId, DropLimit, DropMember, DropRate, DropReward, DropSlotDef, DropTables, Expiration,
    ItemDropLimits, MemberConditions, MonsterGroupMember,
};
use crate::drop_bounds::{
    DropRowKey, DropRowProblem, GROUP_ID_MAXIMUM, MEMBER_AMOUNT_MAXIMUM, RuneLayout,
    is_group_number, slot_position,
};
use crate::{ContentError, InvalidValue};

/// A stored smallint as `u16`; a negative number is refused.
fn small_unsigned(
    table: &'static str,
    column: &'static str,
    value: i16,
) -> Result<u16, ContentError> {
    u16::try_from(value).map_err(|_| ContentError::InvalidValue {
        table,
        column,
        value: InvalidValue::Number(i64::from(value)),
    })
}

fn expiration(
    table: &'static str,
    column: &'static str,
    value: i32,
) -> Result<Expiration, ContentError> {
    Expiration::from_stored(value).ok_or(ContentError::InvalidValue {
        table,
        column,
        value: InvalidValue::Number(i64::from(value)),
    })
}

/// A slot or lot names an item or a group, exactly one (K56).
fn reward(
    table: &'static str,
    item_id: Option<i32>,
    drop_group_id: Option<i32>,
) -> Result<DropReward, ContentError> {
    match (item_id, drop_group_id) {
        (Some(item), None) => Ok(DropReward::Item(ItemId(item))),
        (None, Some(group)) => Ok(DropReward::Group(DropGroupId(group))),
        (item, group) => Err(ContentError::InvalidValue {
            table,
            column: "item_id",
            value: InvalidValue::Text(format!("item {item:?} and group {group:?}")),
        }),
    }
}

/// A stored amount or weight that must be at least 1 (the tables' checks; a member of weight 0 would
/// silently never be chosen).
fn at_least_one(
    table: &'static str,
    column: &'static str,
    value: i32,
) -> Result<u32, ContentError> {
    match unsigned(table, column, value)? {
        0 => Err(ContentError::InvalidValue {
            table,
            column,
            value: InvalidValue::Number(0),
        }),
        n => Ok(n),
    }
}

fn member(
    table: &'static str,
    item_id: i32,
    amount: i32,
    duration: i32,
    expiration_time: i32,
    weight: i32,
) -> Result<DropMember, ContentError> {
    Ok(DropMember {
        item: ItemId(item_id),
        amount: at_least_one(table, "amount", amount)?,
        duration,
        expiration: expiration(table, "expiration_time", expiration_time)?,
        weight: at_least_one(table, "weight", weight)?,
    })
}

/// The error of a monster drop row the client's generator cannot hold.
fn drop_row(row: DropRowKey, problem: DropRowProblem) -> ContentError {
    ContentError::DropRow { row, problem }
}

/// A slot's target in the client's single `iItem` column: a group 1..=1,000,000 or an item above it.
fn slot_reward(
    drop_table_id: i32,
    slot_number: i32,
    item_id: Option<i32>,
    drop_group_id: Option<i32>,
) -> Result<DropReward, ContentError> {
    let row = DropRowKey::Slot {
        drop_table_id,
        slot_number,
    };
    let reward = reward("monster_drop_slot", item_id, drop_group_id)?;
    match reward {
        DropReward::Item(item) if item.0 <= GROUP_ID_MAXIMUM => {
            Err(drop_row(row, DropRowProblem::DirectItem(item.0)))
        }
        DropReward::Group(group) if !is_group_number(group.0) => {
            Err(drop_row(row, DropRowProblem::GroupNumber(group.0)))
        }
        reward => Ok(reward),
    }
}

/// A slot's chance: the client's `u16` `sPercent`, 0 (or NULL) = off.
fn slot_rate(row: DropRowKey, stored: Option<i32>) -> Result<Option<DropRate>, ContentError> {
    match stored {
        None | Some(0) => Ok(None),
        Some(rate) => u16::try_from(rate)
            .map(|r| Some(DropRate(r)))
            .map_err(|_| drop_row(row, DropRowProblem::Rate(rate))),
    }
}

/// A member condition in the client's byte or unsigned field.
fn condition<T: TryFrom<i64>>(
    row: DropRowKey,
    column: &'static str,
    value: impl Into<i64>,
) -> Result<T, ContentError> {
    let value: i64 = value.into();
    T::try_from(value).map_err(|_| drop_row(row, DropRowProblem::Value { column, value }))
}

/// A member enum column (nation, item flag): a value outside the catalog enum stops the boot.
fn condition_enum<E: TryFrom<u8>>(
    row: DropRowKey,
    column: &'static str,
    value: impl Into<i64>,
) -> Result<E, ContentError> {
    let value: i64 = value.into();
    u8::try_from(value)
        .ok()
        .and_then(|byte| E::try_from(byte).ok())
        .ok_or_else(|| drop_row(row, DropRowProblem::Value { column, value }))
}

pub(super) async fn read_drops(conn: &mut PgConnection) -> Result<DropTables, ContentError> {
    const MEMBER: &str = "monster_drop_group_item";
    let links: Vec<(NpcId, i32)> = sqlx::query!(
        "SELECT npc_id, drop_table_id FROM content.monster_drop_table ORDER BY npc_id"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| (NpcId(r.npc_id), r.drop_table_id))
    .collect();
    let slot_rows = sqlx::query!(
        "SELECT drop_table_id, slot_number, item_id, drop_group_id, drop_rate, rune_type \
         FROM content.monster_drop_slot ORDER BY drop_table_id, slot_number"
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut slots = Vec::with_capacity(slot_rows.len());
    for r in slot_rows {
        let slot_number = i32::from(r.slot_number);
        slot_position(r.drop_table_id, slot_number)?;
        let row = DropRowKey::Slot {
            drop_table_id: r.drop_table_id,
            slot_number,
        };
        slots.push((
            r.drop_table_id,
            DropSlotDef {
                reward: slot_reward(r.drop_table_id, slot_number, r.item_id, r.drop_group_id)?,
                rate: slot_rate(row, r.drop_rate)?,
                rune_layout: RuneLayout::from_code(r.rune_type),
            },
        ));
    }
    let mut groups: BTreeMap<DropGroupId, Vec<MonsterGroupMember>> = BTreeMap::new();
    for r in
        sqlx::query!("SELECT drop_group_id FROM content.monster_drop_group ORDER BY drop_group_id")
            .fetch_all(&mut *conn)
            .await?
    {
        if !is_group_number(r.drop_group_id) {
            return Err(drop_row(
                DropRowKey::Group(r.drop_group_id),
                DropRowProblem::GroupNumber(r.drop_group_id),
            ));
        }
        groups.insert(DropGroupId(r.drop_group_id), Vec::new());
    }
    let member_rows = sqlx::query!(
        "SELECT drop_group_id, member_number, item_id, amount, duration, expiration_time, weight, \
         zone_id, nation, level_minimum, level_maximum, minimum_party_size, minimum_gear_score, \
         minimum_action_points, item_flag, rune_type, is_active \
         FROM content.monster_drop_group_item ORDER BY drop_group_id, member_number"
    )
    .fetch_all(&mut *conn)
    .await?;
    for r in member_rows {
        let row = DropRowKey::Member {
            drop_group_id: r.drop_group_id,
            member_number: i32::from(r.member_number),
        };
        if !(1..=MEMBER_AMOUNT_MAXIMUM).contains(&r.amount) {
            return Err(drop_row(row, DropRowProblem::Amount(r.amount)));
        }
        let conditions = MemberConditions {
            zone: match r.zone_id {
                0 => None,
                zone if zone > 0 => Some(ZoneId(zone)),
                zone => {
                    return Err(drop_row(
                        row,
                        DropRowProblem::Value {
                            column: "zone_id",
                            value: i64::from(zone),
                        },
                    ));
                }
            },
            nation: condition_enum(row, "nation", r.nation)?,
            level_minimum: condition(row, "level_minimum", r.level_minimum)?,
            level_maximum: condition(row, "level_maximum", r.level_maximum)?,
            minimum_party_size: condition(row, "minimum_party_size", r.minimum_party_size)?,
            minimum_gear_score: condition(row, "minimum_gear_score", r.minimum_gear_score)?,
            minimum_action_points: condition(
                row,
                "minimum_action_points",
                r.minimum_action_points,
            )?,
        };
        groups
            .entry(DropGroupId(r.drop_group_id))
            .or_default()
            .push(MonsterGroupMember {
                member_number: condition(row, "member_number", r.member_number)?,
                member: member(
                    MEMBER,
                    r.item_id,
                    r.amount,
                    r.duration,
                    r.expiration_time,
                    r.weight,
                )?,
                conditions,
                item_flag: condition_enum(row, "item_flag", r.item_flag)?,
                rune_layout: RuneLayout::from_code(r.rune_type),
                is_active: r.is_active,
            });
    }
    DropTables::new(links, slots, groups)
}

pub(super) async fn read_drop_limits(
    conn: &mut PgConnection,
) -> Result<ItemDropLimits, ContentError> {
    const TABLE: &str = "item_drop_limit";
    let rows = sqlx::query!(
        "SELECT item_id, item_maximum_drop, reset_minutes, item_rune_maximum_drop, \
         reset_rune_minutes FROM content.item_drop_limit ORDER BY item_id"
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        out.push((
            ItemId(r.item_id),
            DropLimit {
                maximum_drop: unsigned(TABLE, "item_maximum_drop", r.item_maximum_drop)?,
                reset_minutes: unsigned(TABLE, "reset_minutes", r.reset_minutes)?,
                rune_maximum_drop: unsigned(
                    TABLE,
                    "item_rune_maximum_drop",
                    r.item_rune_maximum_drop,
                )?,
                rune_reset_minutes: unsigned(TABLE, "reset_rune_minutes", r.reset_rune_minutes)?,
            },
        ));
    }
    Ok(ItemDropLimits::new(out))
}

pub(super) async fn read_chests(conn: &mut PgConnection) -> Result<ChestTable, ContentError> {
    const LOT: &str = "exchange_reward";
    const MEMBER: &str = "exchange_reward_group_item";
    let rows = sqlx::query!(
        "SELECT required_item_id, slot_number, item_id, drop_group_id, item_count, item_duration, \
         item_expiration, item_flag, nation, level_minimum, level_maximum, weight, \
         chance_basis_points, is_active \
         FROM content.exchange_reward ORDER BY required_item_id, slot_number"
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut lots = Vec::with_capacity(rows.len());
    for r in rows {
        let chance = match (r.weight, r.chance_basis_points) {
            (None, None) => None,
            (Some(weight), None) => Some(ChestChance::Weight(unsigned(LOT, "weight", weight)?)),
            (None, Some(points)) => Some(ChestChance::BasisPoints(u16::try_from(points).map_err(
                |_| ContentError::InvalidValue {
                    table: LOT,
                    column: "chance_basis_points",
                    value: InvalidValue::Number(i64::from(points)),
                },
            )?)),
            (Some(_), Some(_)) => {
                return Err(ContentError::InvalidValue {
                    table: LOT,
                    column: "chance_basis_points",
                    value: InvalidValue::Text("weight and chance together".to_owned()),
                });
            }
        };
        lots.push((
            ItemId(r.required_item_id),
            ChestLot {
                slot_number: small_unsigned(LOT, "slot_number", r.slot_number)?,
                reward: reward(LOT, r.item_id, r.drop_group_id)?,
                count: r
                    .item_count
                    .map(|c| unsigned(LOT, "item_count", c))
                    .transpose()?,
                duration: r.item_duration,
                expiration: r
                    .item_expiration
                    .map(|e| expiration(LOT, "item_expiration", e))
                    .transpose()?,
                item_flag: enum_value(LOT, "item_flag", r.item_flag)?,
                nation: enum_value(LOT, "nation", r.nation)?,
                level_minimum: small_unsigned(LOT, "level_minimum", r.level_minimum)?,
                level_maximum: small_unsigned(LOT, "level_maximum", r.level_maximum)?,
                chance,
                is_active: r.is_active,
            },
        ));
    }
    let mut groups: BTreeMap<DropGroupId, Vec<DropMember>> = sqlx::query!(
        "SELECT drop_group_id FROM content.exchange_reward_group ORDER BY drop_group_id"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| (DropGroupId(r.drop_group_id), Vec::new()))
    .collect();
    let member_rows = sqlx::query!(
        "SELECT drop_group_id, item_id, amount, duration, expiration_time, weight \
         FROM content.exchange_reward_group_item ORDER BY drop_group_id, member_number"
    )
    .fetch_all(&mut *conn)
    .await?;
    for r in member_rows {
        groups
            .entry(DropGroupId(r.drop_group_id))
            .or_default()
            .push(member(
                MEMBER,
                r.item_id,
                r.amount,
                r.duration,
                r.expiration_time,
                r.weight,
            )?);
    }
    // K313: the items of the client's wheel list, which the Fortune Teller's window opens.
    let wheel: Vec<ItemId> = sqlx::query_scalar!(
        "SELECT DISTINCT exchange_item_id AS \"exchange_item_id!\" FROM content.exchange_reward_info \
         ORDER BY exchange_item_id"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(ItemId)
    .collect();
    Ok(ChestTable::new(lots, groups).with_wheel(wheel))
}

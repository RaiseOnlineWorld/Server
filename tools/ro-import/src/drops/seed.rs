//! The seed: the operator rows the client's display lists translate to (`monster_drop_slot.md` 2d,
//! `exchange_reward.md` 2c). Pure; the database is read and written elsewhere.
//!
//! - one drop table per monster with a list, number = monster number (the client finds a monster's
//!   table by its number, `monster_drop_table.md` decision 2; K143);
//! - one slot per `monster_drop_info` row, numbered 1, 2, ... per monster in `id` order; the mixed
//!   `item_or_pool_id` becomes `item_id` or `drop_group_id` (K55, K56); the chance of the chance file
//!   of the lists' build ([`OfficialChances::for_build`]), else [`UNMEASURED_DROP_RATE`] (K238), rune
//!   type none;
//! - one group per Rise pool (group number = pool number), members numbered in `id` order with their
//!   attributes; a monster group's members share its 10,000 lottery cells as placeholder weights
//!   ([`placeholder_member_weight`], K172), a chest group's members get [`EQUAL_WEIGHT`]; a pool that
//!   a list names but the pool table lacks becomes an empty group with a description saying so;
//! - one chest candidate per `exchange_reward_info` row (id = source id), numbered per opened item; an
//!   item candidate carries amount, duration and expiry, a group candidate none (K33, K76); the
//!   conditions are the neutral values of section 2c; the weight [`EQUAL_WEIGHT`], no chance: one
//!   equal-weight outcome per client row (K294; before it the placeholder chance
//!   [`PLACEHOLDER_CHANCE_BASIS_POINTS`] of K172).
//!
//! The placeholders are guessed: the user's testing values until Task 36 rates every row (K172). The
//! seed only says what a row the table lacks starts with; a row the table holds keeps its operator
//! values (`diff`).
//!
//! A source row limited to certain servers (`ServerID` other than `"0"`) still gets its seed row, but
//! the row's key is recorded in [`ServerLimited`]: the operator tables have no server column, so the
//! copy never writes such a row and lists it as blocked (`monster_drop_slot.md` 2f).

use std::collections::{BTreeMap, BTreeSet};

use super::DropError;
use super::official::{OfficialChances, chest_weight};
use super::rows::{
    CandidateSettings, ChestCandidate, DisplayLists, DisplayRow, DropGroup, DropTableLink,
    GroupMember, MonsterSlot, OperatorRows, PoolMember, Reward, Target,
};

/// `item_or_pool_id` up to this value names a pool, above it an item (`monster_drop_info.md`,
/// `exchange_reward_info.md` section 2; client evidence E-3).
pub const POOL_ID_MAXIMUM: i32 = 100_000_000;
/// `rune_type` 0 = no rune slot (`monster_drop_slot.md` 2d; the display lists have no rune column).
pub const NO_RUNE: i32 = 0;
/// Start weight of every chest group member: a relative chance, so all members are equally likely
/// (`exchange_reward_group_item.md` decision 1; guessed). A monster group member gets it only
/// after the members the lottery reads (see [`placeholder_member_weight`]).
pub const EQUAL_WEIGHT: i32 = 1;
/// Slots in the client's native drop table row (`KMONSTERITEMTABLE`: 12 fixed slots; generator
/// 0x1457921B0, `monster_drop_slot.md` section 3, K143); a slot beyond it is blocked.
pub const MONSTER_SLOTS_MAXIMUM: i16 = 12;
/// The largest value the client's drop generator reads as a group; above it a value is an item
/// (`monster_drop_slot.md` section 3, K143). The display lists keep their own rule, [`POOL_ID_MAXIMUM`].
pub const MONSTER_GROUP_ID_MAXIMUM: i32 = 1_000_000;
/// The largest amount of a monster group member the generator gives (`monster_drop_group_item.md` section 3).
pub const MONSTER_MEMBER_AMOUNT_MAXIMUM: i32 = 9_999;
/// `zone_id` 0 = every zone (`exchange_reward.md` decision 6; guessed).
pub const EVERY_ZONE: i32 = 0;
/// `Nation::ALL` (catalog `rise/character.toml`).
pub const NATION_ALL: i32 = 0;
/// The neutral level range of a copied candidate (`exchange_reward.md` 2c; guessed).
pub const LEVEL_MINIMUM_ANY: i16 = 0;
/// See [`LEVEL_MINIMUM_ANY`].
pub const LEVEL_MAXIMUM_ANY: i16 = 255;
/// `ItemFlag::ITEM_FLAG_NONE` (catalog `rise/item.toml`).
pub const ITEM_FLAG_NONE: i16 = 0;
/// `ServerID` of a row that applies on every server (client parser, E-3).
pub const EVERY_SERVER: &str = "0";
/// The `drop_rate` of a monster slot no recording and no decision gives a chance: the slot never
/// fires (K238 (2); before it was the 50 % placeholder of K172).
pub const UNMEASURED_DROP_RATE: i32 = 0;
/// The `chance_basis_points` every chest candidate the copy inserted before K294: 5,000 of 10,000
/// (K172). Since K294 an opening gives exactly one lot, and the copy writes [`EQUAL_WEIGHT`] instead
/// (content 0183 turns the rows that still hold this value into it).
pub const PLACEHOLDER_CHANCE_BASIS_POINTS: i32 = 5_000;
/// The cells of a monster group's lottery (`monster_drop_group_item.md` 2c; `fpl` §5.3): the copy
/// of `ro_content::LOTTERY_CELLS` (ro-import does not depend on ro-content), pinned to it by
/// ro-content's `phase3_drops` test `the_copys_lottery_bounds_are_the_loaders`.
pub const MONSTER_GROUP_CELLS: usize = 10_000;
/// The members of a monster group the lottery reads, the first ones in member order
/// (`monster_drop_group_item.md` 2c; `fpl` §5.3): the copy of `ro_content::GROUP_MEMBER_LIMIT`,
/// pinned to it as [`MONSTER_GROUP_CELLS`] is.
pub const MONSTER_GROUP_MEMBERS_READ: usize = 251;

/// The weight of member `index` (from 0, in member order) of a monster group of `count` members as
/// the copy inserts it: a placeholder, guessed (K172). A cell no member fills gives nothing
/// (`monster_drop_group_item.md` 2c), so the members the lottery reads share the 10,000 cells
/// evenly, the first `10,000 mod n` of them one cell more: the weights fill every cell and a slot
/// that fires always gives a member. A member after the ones the lottery reads keeps
/// [`EQUAL_WEIGHT`] (the table's check needs at least 1).
pub(crate) fn placeholder_member_weight(index: usize, count: usize) -> i32 {
    let read = count.min(MONSTER_GROUP_MEMBERS_READ);
    if index >= read {
        return EQUAL_WEIGHT;
    }
    let (Some(share), Some(rest)) = (
        MONSTER_GROUP_CELLS.checked_div(read),
        MONSTER_GROUP_CELLS.checked_rem(read),
    ) else {
        return EQUAL_WEIGHT;
    };
    let weight = share.saturating_add(usize::from(index < rest));
    i32::try_from(weight).unwrap_or(EQUAL_WEIGHT)
}

/// The weight of every chest group member the copy inserts: a relative chance, so equal weights
/// already give one member per draw (`exchange_reward_group_item.md` decision 1).
fn chest_member_weight(_index: usize, _count: usize) -> i32 {
    EQUAL_WEIGHT
}

/// The seed rows that come from a server-limited source row, by key, with the source `ServerID`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ServerLimited {
    pub slots: BTreeMap<(i32, i16), String>,
    pub monster_members: BTreeMap<(i32, i16), String>,
    pub candidates: BTreeMap<i32, String>,
    pub chest_members: BTreeMap<(i32, i16), String>,
}

/// The seed rows and which of them are server-limited.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Seed {
    pub rows: OperatorRows,
    pub server_limited: ServerLimited,
}

/// The rows the client lists translate to, in key order of each table.
pub(crate) fn seed(lists: &DisplayLists, official: &OfficialChances) -> Result<Seed, DropError> {
    let mut rows = OperatorRows::default();
    let mut limited = ServerLimited::default();
    let monster_pools = group_rows(
        "content.monster_drop_info",
        &lists.monster_rows,
        &lists.monster_pools,
        (
            &mut rows.monster_groups,
            &mut rows.monster_members,
            &mut limited.monster_members,
        ),
        placeholder_member_weight,
    )?;
    for (npc_id, list) in by_owner(&lists.monster_rows) {
        rows.links.push(DropTableLink {
            npc_id,
            drop_table_id: npc_id,
        });
        for (slot_number, row) in numbered("content.monster_drop_info", &list)? {
            let target = target_of("content.monster_drop_info", row, &monster_pools)?;
            if row.server_id != EVERY_SERVER {
                limited
                    .slots
                    .insert((npc_id, slot_number), row.server_id.clone());
            }
            let measured = official.of(npc_id, slot_number, target);
            rows.slots.push(MonsterSlot {
                drop_table_id: npc_id,
                slot_number,
                target,
                drop_rate: Some(measured.map_or(UNMEASURED_DROP_RATE, |m| m.chance)),
                rune_type: NO_RUNE,
                verified_on: measured.and_then(|m| m.verified_on.clone()),
            });
        }
    }
    let chest_pools = group_rows(
        "content.exchange_reward_info",
        &lists.chest_rows,
        &lists.chest_pools,
        (
            &mut rows.chest_groups,
            &mut rows.chest_members,
            &mut limited.chest_members,
        ),
        chest_member_weight,
    )?;
    for (required_item_id, list) in by_owner(&lists.chest_rows) {
        for (slot_number, row) in numbered("content.exchange_reward_info", &list)? {
            let reward = match target_of("content.exchange_reward_info", row, &chest_pools)? {
                Target::Item(item_id) => Reward::Item {
                    item_id,
                    attributes: row.attributes,
                },
                Target::Group(group) => Reward::Group(group),
            };
            if row.server_id != EVERY_SERVER {
                limited.candidates.insert(row.id, row.server_id.clone());
            }
            rows.candidates.push(ChestCandidate {
                exchange_reward_id: row.id,
                required_item_id,
                slot_number,
                reward,
                settings: start_settings(row.id, required_item_id),
            });
        }
    }
    rows.candidates.sort_by_key(|c| c.exchange_reward_id);
    Ok(Seed {
        rows,
        server_limited: limited,
    })
}

/// The operator values a copied candidate starts with (`exchange_reward.md` 2c): the neutral
/// conditions and the equal weight of K294.
pub(crate) fn copied_candidate_settings() -> CandidateSettings {
    CandidateSettings {
        group_description: String::new(),
        zone_id: EVERY_ZONE,
        nation: NATION_ALL,
        level_minimum: LEVEL_MINIMUM_ANY,
        level_maximum: LEVEL_MAXIMUM_ANY,
        rune_type: NO_RUNE,
        item_flag: ITEM_FLAG_NONE,
        // K294: one equal-weight outcome per client row (`RATE_INFO_EXCHANGE`), never a chance as
        // well (`exchange_reward_chance_or_weight_check`).
        weight: Some(EQUAL_WEIGHT),
        chance_basis_points: None,
        is_active: true,
        verified_on: None,
    }
}

/// The operator values a candidate starts with: a published weight in place of the equal weight where
/// one is known.
fn start_settings(exchange_reward_id: i32, required_item_id: i32) -> CandidateSettings {
    let settings = copied_candidate_settings();
    match chest_weight(exchange_reward_id, required_item_id) {
        Some(weight) => CandidateSettings {
            weight: Some(weight),
            chance_basis_points: None,
            ..settings
        },
        None => settings,
    }
}

/// The description of a group that a list names but the client's pool table lacks.
pub(crate) fn missing_pool_description(list: &str, pool: i32) -> String {
    format!(
        "Rise pool {pool} is named by {list} but has no member in the client's pool table; created empty by the copy (no lot naming it can give anything)"
    )
}

/// Where [`group_rows`] writes: the groups, their members, and the keys of server-limited members.
type GroupOutput<'a> = (
    &'a mut Vec<DropGroup>,
    &'a mut Vec<GroupMember>,
    &'a mut BTreeMap<(i32, i16), String>,
);

/// The groups of one owner kind: every pool of the pool table with its members, then the pools the list
/// names but the pool table lacks, empty. `weight` gives a member's start weight from its index in the
/// group and the group's size. Returns the numbers of all groups.
fn group_rows(
    list: &str,
    display: &[DisplayRow],
    pools: &[PoolMember],
    (groups, members, limited): GroupOutput<'_>,
    weight: fn(usize, usize) -> i32,
) -> Result<BTreeSet<i32>, DropError> {
    let mut by_pool: BTreeMap<i32, Vec<&PoolMember>> = BTreeMap::new();
    for member in pools {
        by_pool.entry(member.pool_id).or_default().push(member);
    }
    let named: BTreeSet<i32> = display
        .iter()
        .filter(|r| r.item_or_pool_id <= POOL_ID_MAXIMUM)
        .map(|r| r.item_or_pool_id)
        .collect();
    let all: BTreeSet<i32> = by_pool.keys().chain(named.iter()).copied().collect();
    for &pool in &all {
        if pool < 1 {
            return Err(DropError::Source {
                table: list.to_owned(),
                key: format!("pool {pool}"),
                msg: "a pool number must be at least 1".to_owned(),
            });
        }
        let description = if by_pool.contains_key(&pool) {
            None
        } else {
            Some(missing_pool_description(list, pool))
        };
        groups.push(DropGroup {
            drop_group_id: pool,
            description,
        });
        let mut list_of_pool = by_pool.remove(&pool).unwrap_or_default();
        list_of_pool.sort_by_key(|m| m.id);
        let count = list_of_pool.len();
        for (index, member) in list_of_pool.into_iter().enumerate() {
            let member_number = position(list, &format!("pool member {}", member.id), index)?;
            if member.server_id != EVERY_SERVER {
                limited.insert((pool, member_number), member.server_id.clone());
            }
            members.push(GroupMember {
                drop_group_id: pool,
                member_number,
                item_id: member.item_id,
                attributes: member.attributes,
                weight: weight(index, count),
            });
        }
    }
    Ok(all)
}

/// The rows of each owner in `id` order, owners in ascending order.
fn by_owner(rows: &[DisplayRow]) -> BTreeMap<i32, Vec<&DisplayRow>> {
    let mut owners: BTreeMap<i32, Vec<&DisplayRow>> = BTreeMap::new();
    for row in rows {
        owners.entry(row.owner).or_default().push(row);
    }
    for list in owners.values_mut() {
        list.sort_by_key(|r| r.id);
    }
    owners
}

/// The rows of one owner with their slot numbers from 1.
fn numbered<'a>(
    table: &str,
    rows: &[&'a DisplayRow],
) -> Result<Vec<(i16, &'a DisplayRow)>, DropError> {
    rows.iter()
        .enumerate()
        .map(|(index, row)| Ok((position(table, &format!("row {}", row.id), index)?, *row)))
        .collect()
}

/// A 0-based index as a position from 1 in a `smallint` column.
fn position(table: &str, key: &str, index: usize) -> Result<i16, DropError> {
    index
        .checked_add(1)
        .and_then(|n| i16::try_from(n).ok())
        .ok_or_else(|| DropError::Source {
            table: table.to_owned(),
            key: key.to_owned(),
            msg: format!("position {index} does not fit a smallint slot number"),
        })
}

/// The item or group a display row names.
fn target_of(table: &str, row: &DisplayRow, groups: &BTreeSet<i32>) -> Result<Target, DropError> {
    let value = row.item_or_pool_id;
    if value > POOL_ID_MAXIMUM {
        Ok(Target::Item(value))
    } else if groups.contains(&value) {
        Ok(Target::Group(value))
    } else {
        Err(DropError::Source {
            table: table.to_owned(),
            key: format!("row {}", row.id),
            msg: format!("item_or_pool_id {value} is neither an item nor a pool"),
        })
    }
}

#[cfg(test)]
#[path = "seed_tests.rs"]
mod tests;

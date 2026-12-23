//! The report `drop_coverage` (`monster_drop_slot.md` 2e): where the client's display lists and the
//! operator tables differ. A report, not an error: the operator may differ on purpose. Pure.
//!
//! An item "can be given" by an owner when a lot of its drop table (monster) or one of its active
//! candidates (chest) names it, directly or through a group member; chances are judged separately
//! ("without chance"). A direct monster slot has no attributes of its own (`monster_drop_slot.md`
//! decision 5), so it matches the shown attributes of its item; everything else is compared exactly.

use std::collections::{BTreeMap, BTreeSet};

use super::rows::{
    Attributes, ChestCandidate, DisplayRow, DropGroup, GroupMember, OperatorRows, PoolMember,
    Reward, Target,
};
use super::{DisplayLists, POOL_ID_MAXIMUM};

/// Shown attributes and given attributes of one item that differ.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttributeDifference {
    pub item_id: i32,
    pub shown: BTreeSet<Attributes>,
    pub given: BTreeSet<Attributes>,
}

/// Lots of an owner that have no chance yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unrated {
    /// Monster: slots with NULL `drop_rate`. Chest: active candidates with neither weight nor chance.
    pub unrated: usize,
    /// Monster: slots of its drop table. Chest: its active candidates.
    pub lots: usize,
}

/// The weights of a chest (`exchange_reward.md` 2d; their target sum is not proven).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChestWeights {
    /// Active candidates with a weight.
    pub weighted: usize,
    pub weight_sum: i64,
    /// Active candidates with a percent chance.
    pub percent: usize,
    /// All candidates, active or not.
    pub candidates: usize,
}

/// The coverage of one owner kind: monsters or chests.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Coverage {
    /// Owners with a display list.
    pub listed: usize,
    /// Owners, with or without a display list, that have at least one slot (monster) or active
    /// candidate (chest).
    pub with_lots: BTreeSet<i32>,
    /// Owners with a display list that have none: they give nothing.
    pub without_lots: BTreeSet<i32>,
    /// Per owner: shown items that nothing of its operator rows can give.
    pub shown_cannot_drop: BTreeMap<i32, BTreeSet<i32>>,
    /// Per owner: items its operator rows can give that the client does not show.
    pub drops_not_shown: BTreeMap<i32, BTreeSet<i32>>,
    /// Per owner: the same item with another amount, duration or expiry.
    pub attribute_differences: BTreeMap<i32, Vec<AttributeDifference>>,
    /// Per owner with at least one lot without a chance.
    pub without_chance: BTreeMap<i32, Unrated>,
    /// Owners with a display list but no drop table (monster) or no candidate (chest).
    pub no_drop_table: BTreeSet<i32>,
    /// Pools the display list names but the pool table lacks, with the number of rows naming them.
    pub missing_pools: BTreeMap<i32, usize>,
    /// Monster: drop tables that no monster uses. Chest: opened items with candidates but no display
    /// list.
    pub unused_drop_tables: BTreeSet<i32>,
    /// Groups that no lot names.
    pub unnamed_groups: BTreeSet<i32>,
    /// Groups without members.
    pub empty_groups: BTreeSet<i32>,
    /// Chests only: per chest with candidates.
    pub weights: BTreeMap<i32, ChestWeights>,
}

/// The report `drop_coverage`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DropCoverage {
    pub monsters: Coverage,
    pub chests: Coverage,
}

/// What an owner can give: per item, its attributes, or `None` for a direct monster slot.
type Given = BTreeMap<i32, BTreeSet<Option<Attributes>>>;
/// What an owner's display list shows: per item, its attributes.
type Shown = BTreeMap<i32, BTreeSet<Attributes>>;

/// Computes the report from the display lists and the operator rows.
pub(crate) fn coverage(lists: &DisplayLists, rows: &OperatorRows) -> DropCoverage {
    DropCoverage {
        monsters: monsters(lists, rows),
        chests: chests(lists, rows),
    }
}

fn monsters(lists: &DisplayLists, rows: &OperatorRows) -> Coverage {
    let (shown, missing_pools) = shown(&lists.monster_rows, &lists.monster_pools);
    let members = members_by_group(&rows.monster_members);
    let links: BTreeMap<i32, i32> = rows
        .links
        .iter()
        .map(|l| (l.npc_id, l.drop_table_id))
        .collect();
    let mut tables: BTreeMap<i32, Vec<Target>> = BTreeMap::new();
    let mut rates: BTreeMap<i32, Unrated> = BTreeMap::new();
    for slot in &rows.slots {
        tables
            .entry(slot.drop_table_id)
            .or_default()
            .push(slot.target);
        let rate = rates.entry(slot.drop_table_id).or_insert(Unrated {
            unrated: 0,
            lots: 0,
        });
        rate.lots = rate.lots.saturating_add(1);
        if slot.drop_rate.is_none() {
            rate.unrated = rate.unrated.saturating_add(1);
        }
    }
    let mut report = Coverage {
        listed: shown.len(),
        missing_pools,
        ..Coverage::default()
    };
    let owners: BTreeSet<i32> = shown.keys().chain(links.keys()).copied().collect();
    let no_lots = Vec::new();
    for npc in owners {
        let Some(table) = links.get(&npc) else {
            report.no_drop_table.insert(npc);
            continue;
        };
        let lots = tables.get(table).unwrap_or(&no_lots);
        if !lots.is_empty() {
            report.with_lots.insert(npc);
        }
        let given = given(
            lots.iter().map(|t| match *t {
                Target::Item(item) => Lot::Direct(item, None),
                Target::Group(group) => Lot::Group(group),
            }),
            &members,
        );
        compare(&mut report, npc, shown.get(&npc), &given);
        if let Some(rate) = rates.get(table).filter(|r| r.unrated > 0) {
            report.without_chance.insert(npc, *rate);
        }
    }
    report.without_lots = shown
        .keys()
        .filter(|npc| !report.with_lots.contains(*npc))
        .copied()
        .collect();
    let used: BTreeSet<i32> = links.values().copied().collect();
    report.unused_drop_tables = tables
        .keys()
        .filter(|t| !used.contains(t))
        .copied()
        .collect();
    let named = rows.slots.iter().filter_map(|s| s.target.drop_group_id());
    orphan_groups(&mut report, &rows.monster_groups, &members, named.collect());
    report
}

fn chests(lists: &DisplayLists, rows: &OperatorRows) -> Coverage {
    let (shown, missing_pools) = shown(&lists.chest_rows, &lists.chest_pools);
    let members = members_by_group(&rows.chest_members);
    let mut by_chest: BTreeMap<i32, Vec<&ChestCandidate>> = BTreeMap::new();
    for candidate in &rows.candidates {
        by_chest
            .entry(candidate.required_item_id)
            .or_default()
            .push(candidate);
    }
    let mut report = Coverage {
        listed: shown.len(),
        missing_pools,
        ..Coverage::default()
    };
    let owners: BTreeSet<i32> = shown.keys().chain(by_chest.keys()).copied().collect();
    for chest in owners {
        let Some(candidates) = by_chest.get(&chest) else {
            report.no_drop_table.insert(chest);
            continue;
        };
        if !shown.contains_key(&chest) {
            report.unused_drop_tables.insert(chest);
        }
        let active: Vec<&&ChestCandidate> =
            candidates.iter().filter(|c| c.settings.is_active).collect();
        if !active.is_empty() {
            report.with_lots.insert(chest);
        }
        let given = given(
            active.iter().map(|c| match c.reward {
                Reward::Item {
                    item_id,
                    attributes,
                } => Lot::Direct(item_id, Some(attributes)),
                Reward::Group(group) => Lot::Group(group),
            }),
            &members,
        );
        compare(&mut report, chest, shown.get(&chest), &given);
        let mut weights = ChestWeights {
            weighted: 0,
            weight_sum: 0,
            percent: 0,
            candidates: candidates.len(),
        };
        let mut unrated = 0_usize;
        for c in &active {
            match (c.settings.weight, c.settings.chance_basis_points) {
                (Some(weight), _) => {
                    weights.weighted = weights.weighted.saturating_add(1);
                    weights.weight_sum = weights.weight_sum.saturating_add(i64::from(weight));
                }
                (None, Some(_)) => weights.percent = weights.percent.saturating_add(1),
                (None, None) => unrated = unrated.saturating_add(1),
            }
        }
        if unrated > 0 {
            report.without_chance.insert(
                chest,
                Unrated {
                    unrated,
                    lots: active.len(),
                },
            );
        }
        report.weights.insert(chest, weights);
    }
    report.without_lots = shown
        .keys()
        .filter(|chest| !report.with_lots.contains(*chest))
        .copied()
        .collect();
    let named = rows
        .candidates
        .iter()
        .filter_map(|c| c.reward.target().drop_group_id());
    orphan_groups(&mut report, &rows.chest_groups, &members, named.collect());
    report
}

/// Per owner the shown items (pools expanded), and the pools named but missing.
fn shown(
    rows: &[DisplayRow],
    pools: &[PoolMember],
) -> (BTreeMap<i32, Shown>, BTreeMap<i32, usize>) {
    let mut by_pool: BTreeMap<i32, Vec<&PoolMember>> = BTreeMap::new();
    for member in pools {
        by_pool.entry(member.pool_id).or_default().push(member);
    }
    let mut shown: BTreeMap<i32, Shown> = BTreeMap::new();
    let mut missing: BTreeMap<i32, usize> = BTreeMap::new();
    for row in rows {
        let items = shown.entry(row.owner).or_default();
        if row.item_or_pool_id > POOL_ID_MAXIMUM {
            items
                .entry(row.item_or_pool_id)
                .or_default()
                .insert(row.attributes);
        } else if let Some(members) = by_pool.get(&row.item_or_pool_id) {
            for m in members {
                items.entry(m.item_id).or_default().insert(m.attributes);
            }
        } else {
            let count = missing.entry(row.item_or_pool_id).or_insert(0);
            *count = count.saturating_add(1);
        }
    }
    (shown, missing)
}

fn members_by_group(members: &[GroupMember]) -> BTreeMap<i32, Vec<&GroupMember>> {
    let mut by_group: BTreeMap<i32, Vec<&GroupMember>> = BTreeMap::new();
    for member in members {
        by_group
            .entry(member.drop_group_id)
            .or_default()
            .push(member);
    }
    by_group
}

/// A lot as far as the items it can give are concerned.
enum Lot {
    /// An item, with its attributes (chest) or none (monster slot).
    Direct(i32, Option<Attributes>),
    Group(i32),
}

fn given(lots: impl Iterator<Item = Lot>, members: &BTreeMap<i32, Vec<&GroupMember>>) -> Given {
    let mut given = Given::new();
    for lot in lots {
        match lot {
            Lot::Direct(item, attributes) => {
                given.entry(item).or_default().insert(attributes);
            }
            Lot::Group(group) => {
                for m in members.get(&group).into_iter().flatten() {
                    given
                        .entry(m.item_id)
                        .or_default()
                        .insert(Some(m.attributes));
                }
            }
        }
    }
    given
}

fn compare(report: &mut Coverage, owner: i32, shown: Option<&Shown>, given: &Given) {
    let empty = Shown::new();
    let shown = shown.unwrap_or(&empty);
    let cannot: BTreeSet<i32> = shown
        .keys()
        .filter(|i| !given.contains_key(i))
        .copied()
        .collect();
    let not_shown: BTreeSet<i32> = given
        .keys()
        .filter(|i| !shown.contains_key(i))
        .copied()
        .collect();
    let mut differences = Vec::new();
    for (item, shown_attributes) in shown {
        let Some(given_attributes) = given.get(item) else {
            continue;
        };
        if given_attributes.contains(&None) {
            continue;
        }
        let given_attributes: BTreeSet<Attributes> =
            given_attributes.iter().flatten().copied().collect();
        if &given_attributes != shown_attributes {
            differences.push(AttributeDifference {
                item_id: *item,
                shown: shown_attributes.clone(),
                given: given_attributes,
            });
        }
    }
    if !cannot.is_empty() {
        report.shown_cannot_drop.insert(owner, cannot);
    }
    if !not_shown.is_empty() {
        report.drops_not_shown.insert(owner, not_shown);
    }
    if !differences.is_empty() {
        report.attribute_differences.insert(owner, differences);
    }
}

fn orphan_groups(
    report: &mut Coverage,
    groups: &[DropGroup],
    members: &BTreeMap<i32, Vec<&GroupMember>>,
    named: BTreeSet<i32>,
) {
    for group in groups {
        if !named.contains(&group.drop_group_id) {
            report.unnamed_groups.insert(group.drop_group_id);
        }
        if !members.contains_key(&group.drop_group_id) {
            report.empty_groups.insert(group.drop_group_id);
        }
    }
}

#[cfg(test)]
#[path = "coverage_tests.rs"]
mod tests;

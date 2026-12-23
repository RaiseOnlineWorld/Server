//! Comparing the seed with the operator tables, and deciding what the copy writes. Pure.
//!
//! Every seed row is, by its key: **same** (the copied columns equal the table's row), **different**
//! (they do not), **new** (the table lacks it and its owner — monster, chest or group — has no row at
//! all yet), or **missing** (the table lacks it but its owner has rows: the operator may have removed
//! it). A table row that is not in the seed is **extra** (an operator addition, or a row the client
//! no longer lists). Operator values (chances, weights, conditions, descriptions) are never compared.
//!
//! Without `overwrite` only new rows are written: an operator edit is never changed, the report lists
//! it. With `overwrite` missing rows are written as well, and different rows get the copied columns
//! of the client lists while keeping their operator values. Extra rows are never touched.
//! A row whose write would break a foreign key to `content.item` or the unique slot of a chest is
//! blocked and listed instead.

use std::collections::{BTreeMap, BTreeSet};

use super::rows::{
    ChestCandidate, DropGroup, DropTableLink, GroupMember, MonsterSlot, OperatorRows,
};
use super::seed::Seed;
pub(crate) use super::seed_row::SeedRow;
use super::seed_row::{monster_group_bounds, monster_member_bounds, no_bounds};

/// A row whose copied columns differ from the client lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Changed<R> {
    pub existing: R,
    /// The seed row with the operator values of `existing`.
    pub replacement: R,
}

/// The comparison of one table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TableDiff<R> {
    pub same: usize,
    pub new: Vec<R>,
    pub missing: Vec<R>,
    pub different: Vec<Changed<R>>,
    pub extra: Vec<R>,
}

/// Compares the seed rows of one table with its rows. `owner_is_new` says whether the owner of a seed
/// row (monster, chest, group) has no row at all yet.
pub(crate) fn diff<R: SeedRow>(
    seed: &[R],
    existing: &[R],
    owner_is_new: impl Fn(&R) -> bool,
) -> TableDiff<R> {
    let mut by_key: BTreeMap<R::Key, &R> = existing.iter().map(|r| (r.key(), r)).collect();
    let mut result = TableDiff {
        same: 0,
        new: Vec::new(),
        missing: Vec::new(),
        different: Vec::new(),
        extra: Vec::new(),
    };
    for row in seed {
        match by_key.remove(&row.key()) {
            Some(current) if current.copied() == row.copied() => result.same += 1,
            Some(current) => result.different.push(Changed {
                existing: current.clone(),
                replacement: row.keeping_operator_values(current),
            }),
            None if owner_is_new(row) => result.new.push(row.clone()),
            None => result.missing.push(row.clone()),
        }
    }
    result.extra = by_key.into_values().cloned().collect();
    result
}

/// A row the copy would write: inserted, or replacing `existing` (deleted first).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Write<R> {
    pub row: R,
    pub replaces: Option<R>,
}

/// What the copy does to one table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TablePlan<R> {
    pub diff: TableDiff<R>,
    pub writes: Vec<Write<R>>,
    /// Rows that would be written but are not, with the reason.
    pub blocked: Vec<(R, String)>,
}

impl<R: SeedRow> TablePlan<R> {
    /// The writes of `diff`. A write is blocked when the table's checks would refuse it (the row's own
    /// checks, then the `bounds` of its table), when its source row is limited to certain servers
    /// (`server_limited`, by key), or when it names an item that `content.item` lacks.
    fn new(
        diff: TableDiff<R>,
        overwrite: bool,
        known_items: &BTreeSet<i32>,
        server_limited: &BTreeMap<R::Key, String>,
        bounds: fn(&R) -> Option<String>,
    ) -> Self {
        let mut writes: Vec<Write<R>> = diff
            .new
            .iter()
            .map(|row| Write {
                row: row.clone(),
                replaces: None,
            })
            .collect();
        if overwrite {
            writes.extend(diff.missing.iter().map(|row| Write {
                row: row.clone(),
                replaces: None,
            }));
            writes.extend(diff.different.iter().map(|c| Write {
                row: c.replacement.clone(),
                replaces: Some(c.existing.clone()),
            }));
        }
        let mut plan = Self {
            diff,
            writes: Vec::new(),
            blocked: Vec::new(),
        };
        for write in writes {
            let unknown: Vec<String> = write
                .row
                .items()
                .into_iter()
                .filter(|item| !known_items.contains(item))
                .map(|item| item.to_string())
                .collect();
            let reason = if let Some(reason) = write.row.invalid().or_else(|| bounds(&write.row)) {
                Some(reason)
            } else if let Some(servers) = server_limited.get(&write.row.key()) {
                Some(format!(
                    "the client lists it for server(s) {servers} only (ServerID); the operator tables have no server column"
                ))
            } else if !unknown.is_empty() {
                Some(format!(
                    "item {} is not in content.item",
                    unknown.join(", ")
                ))
            } else {
                None
            };
            match reason {
                Some(reason) => plan.blocked.push((write.row, reason)),
                None => plan.writes.push(write),
            }
        }
        plan
    }

    /// The rows written without replacing one.
    pub(crate) fn inserted(&self) -> usize {
        self.writes.iter().filter(|w| w.replaces.is_none()).count()
    }

    /// The rows written in place of a different one.
    pub(crate) fn replaced(&self) -> usize {
        self.writes.iter().filter(|w| w.replaces.is_some()).count()
    }
}

/// What the copy does to the seven tables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CopyPlan {
    pub monster_groups: TablePlan<DropGroup>,
    pub monster_members: TablePlan<GroupMember>,
    pub links: TablePlan<DropTableLink>,
    pub slots: TablePlan<MonsterSlot>,
    pub chest_groups: TablePlan<DropGroup>,
    pub chest_members: TablePlan<GroupMember>,
    pub candidates: TablePlan<ChestCandidate>,
    /// Monsters of the client lists whose `monster_drop_table` row points to another drop table
    /// (npc, table): the operator's link; neither the link nor the monster's slots are compared.
    pub operator_links: Vec<(i32, i32)>,
}

/// Compares the seed with the tables and decides the writes. `known_items` holds every item of
/// `content.item` that a seed row refers to.
///
/// Monsters (`monster_drop_slot.md` 2f): a monster is known when it has a `monster_drop_table` row.
/// A monster whose row points to another drop table than its own number is the operator's: its link
/// and slots are not compared or written, only listed. A new monster whose own number is a drop table
/// that the operator's link of another monster uses is blocked (its rows would land in that table).
pub(crate) fn plan(
    seed: &Seed,
    current: &OperatorRows,
    known_items: &BTreeSet<i32>,
    overwrite: bool,
) -> CopyPlan {
    let limited = &seed.server_limited;
    let link_of: BTreeMap<i32, i32> = current
        .links
        .iter()
        .map(|l| (l.npc_id, l.drop_table_id))
        .collect();
    // drop tables that an operator link points to, with the first monster pointing there
    let mut linked_tables: BTreeMap<i32, i32> = BTreeMap::new();
    for (&npc, &table) in &link_of {
        if npc != table {
            linked_tables.entry(table).or_insert(npc);
        }
    }
    let mut operator_links = Vec::new();
    let mut taken_tables: BTreeMap<i32, i32> = BTreeMap::new();
    for link in &seed.rows.links {
        match link_of.get(&link.npc_id) {
            Some(&table) if table != link.npc_id => operator_links.push((link.npc_id, table)),
            Some(_) => {}
            None => {
                if let Some(&user) = linked_tables.get(&link.npc_id) {
                    taken_tables.insert(link.npc_id, user);
                }
            }
        }
    }
    let skipped =
        |npc: i32| operator_links.iter().any(|(n, _)| *n == npc) || taken_tables.contains_key(&npc);
    let seed_links: Vec<DropTableLink> = seed
        .rows
        .links
        .iter()
        .filter(|l| !skipped(l.npc_id))
        .cloned()
        .collect();
    let seed_slots: Vec<MonsterSlot> = seed
        .rows
        .slots
        .iter()
        .filter(|s| !skipped(s.drop_table_id))
        .cloned()
        .collect();
    // the operator's links are listed in `operator_links`, not again as kept rows
    let current_links: Vec<DropTableLink> = current
        .links
        .iter()
        .filter(|l| !operator_links.iter().any(|(n, _)| *n == l.npc_id))
        .cloned()
        .collect();
    let current_slots: Vec<MonsterSlot> = current
        .slots
        .iter()
        .filter(|s| !taken_tables.contains_key(&s.drop_table_id))
        .cloned()
        .collect();
    let monster_groups: BTreeSet<i32> = current
        .monster_groups
        .iter()
        .map(|g| g.drop_group_id)
        .collect();
    let chests: BTreeSet<i32> = current
        .candidates
        .iter()
        .map(|c| c.required_item_id)
        .collect();
    let chest_groups: BTreeSet<i32> = current
        .chest_groups
        .iter()
        .map(|g| g.drop_group_id)
        .collect();
    let none = BTreeMap::new();
    let mut candidates = TablePlan::new(
        diff(&seed.rows.candidates, &current.candidates, |c| {
            !chests.contains(&c.required_item_id)
        }),
        overwrite,
        known_items,
        &limited.candidates,
        no_bounds,
    );
    block_taken_chest_slots(&mut candidates, &current.candidates);
    let mut links = TablePlan::new(
        diff(&seed_links, &current_links, |l| {
            !link_of.contains_key(&l.npc_id)
        }),
        overwrite,
        known_items,
        &none,
        no_bounds,
    );
    let mut slots = TablePlan::new(
        diff(&seed_slots, &current_slots, |s| {
            !link_of.contains_key(&s.drop_table_id)
        }),
        overwrite,
        known_items,
        &limited.slots,
        no_bounds,
    );
    // the operator's own table keeps its rows: they are neither compared nor listed as kept here
    for (&npc, &user) in &taken_tables {
        let reason =
            format!("drop table {npc} is used by the operator link of npc {user}; resolve by hand");
        for link in seed.rows.links.iter().filter(|l| l.npc_id == npc) {
            links.blocked.push((link.clone(), reason.clone()));
        }
        for slot in seed.rows.slots.iter().filter(|s| s.drop_table_id == npc) {
            slots.blocked.push((slot.clone(), reason.clone()));
        }
    }
    CopyPlan {
        monster_groups: TablePlan::new(
            diff(&seed.rows.monster_groups, &current.monster_groups, |_| true),
            overwrite,
            known_items,
            &none,
            monster_group_bounds,
        ),
        monster_members: TablePlan::new(
            diff(&seed.rows.monster_members, &current.monster_members, |m| {
                !monster_groups.contains(&m.drop_group_id)
            }),
            overwrite,
            known_items,
            &limited.monster_members,
            monster_member_bounds,
        ),
        links,
        slots,
        chest_groups: TablePlan::new(
            diff(&seed.rows.chest_groups, &current.chest_groups, |_| true),
            overwrite,
            known_items,
            &none,
            no_bounds,
        ),
        chest_members: TablePlan::new(
            diff(&seed.rows.chest_members, &current.chest_members, |m| {
                !chest_groups.contains(&m.drop_group_id)
            }),
            overwrite,
            known_items,
            &limited.chest_members,
            no_bounds,
        ),
        candidates,
        operator_links,
    }
}

/// Blocks every candidate write whose (opened item, slot) another row would hold after the copy
/// (`exchange_reward_required_item_id_slot_number_key`). Rows that stay always win; among writes the
/// first in key order wins. Repeated until stable, because a blocked replacement keeps its old row.
fn block_taken_chest_slots(plan: &mut TablePlan<ChestCandidate>, current: &[ChestCandidate]) {
    loop {
        let replaced: BTreeSet<i32> = plan
            .writes
            .iter()
            .filter_map(|w| w.replaces.as_ref().map(|r| r.exchange_reward_id))
            .collect();
        let mut taken: BTreeSet<(i32, i16)> = current
            .iter()
            .filter(|c| !replaced.contains(&c.exchange_reward_id))
            .map(|c| (c.required_item_id, c.slot_number))
            .collect();
        let mut writes = std::mem::take(&mut plan.writes);
        writes.sort_by_key(|w| w.row.exchange_reward_id);
        let before = plan.blocked.len();
        for write in writes {
            if taken.insert((write.row.required_item_id, write.row.slot_number)) {
                plan.writes.push(write);
            } else {
                let reason = format!(
                    "chest {} slot {} is held by another row",
                    write.row.required_item_id, write.row.slot_number
                );
                plan.blocked.push((write.row, reason));
            }
        }
        if plan.blocked.len() == before {
            return;
        }
    }
}

#[cfg(test)]
#[path = "diff_tests.rs"]
mod tests;

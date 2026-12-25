//! The report `drop_coverage` without a database (`monster_drop_slot.md` 2e).
#![allow(clippy::unwrap_used, clippy::panic, reason = "test")]

use std::collections::{BTreeMap, BTreeSet};

use super::super::official::OfficialChances;
use super::super::rows::{
    Attributes, DisplayLists, DisplayRow, DropTableLink, OperatorRows, PoolMember, Reward,
};
use super::super::seed::seed;
use super::{AttributeDifference, ChestWeights, Unrated, coverage};

/// The chances of the lists of build 2026-12-04, which these lists stand in for.
fn older() -> OfficialChances {
    OfficialChances::for_build("2026-12-04").unwrap()
}

fn attributes(amount: i32) -> Attributes {
    Attributes {
        amount,
        duration: 0,
        expiration_time: 0,
    }
}

fn row(id: i32, owner: i32, item_or_pool_id: i32, amount: i32) -> DisplayRow {
    DisplayRow {
        id,
        owner,
        item_or_pool_id,
        attributes: attributes(amount),
        server_id: "0".to_owned(),
    }
}

fn member(id: i32, pool_id: i32, item_id: i32) -> PoolMember {
    PoolMember {
        id,
        pool_id,
        item_id,
        attributes: attributes(1),
        server_id: "0".to_owned(),
    }
}

/// Monster 10: item 200000001 and pool 7; monster 11: missing pool 11008 only; pool 9 unused.
/// Chest 900: item 300000001 (x5) and pool 1.
fn lists() -> DisplayLists {
    DisplayLists {
        monster_rows: vec![
            row(1, 10, 200_000_001, 1),
            row(2, 10, 7, 1),
            row(3, 11, 11008, 1),
        ],
        monster_pools: vec![member(1, 7, 200_000_007), member(2, 9, 200_000_009)],
        chest_rows: vec![row(1, 900, 300_000_001, 5), row(2, 900, 1, 0)],
        chest_pools: vec![member(1, 1, 300_000_011)],
    }
}

fn set<const N: usize>(values: [i32; N]) -> BTreeSet<i32> {
    values.into_iter().collect()
}

#[test]
fn before_the_copy_every_listed_owner_has_no_drop_table() {
    let report = coverage(&lists(), &OperatorRows::default());
    assert_eq!(report.monsters.listed, 2);
    assert_eq!(report.monsters.no_drop_table, set([10, 11]));
    assert_eq!(report.chests.no_drop_table, set([900]));
    assert!(report.monsters.shown_cannot_drop.is_empty());
    assert!(report.monsters.without_chance.is_empty());
    assert_eq!(report.monsters.missing_pools, BTreeMap::from([(11008, 1)]));
    assert!(report.monsters.unnamed_groups.is_empty());
}

#[test]
fn right_after_the_copy_every_lot_has_its_placeholder_chance_and_only_orphans_are_reported() {
    // K172: the copy rates every slot and candidate with the placeholder, so nothing is "without
    // chance"; K294: the chest's candidates are weighted ones of weight 1.
    let lists = lists();
    let report = coverage(&lists, &seed(&lists, &older()).unwrap().rows);
    let m = &report.monsters;
    assert!(m.shown_cannot_drop.is_empty(), "{m:?}");
    assert!(m.drops_not_shown.is_empty());
    assert!(m.attribute_differences.is_empty());
    assert!(m.no_drop_table.is_empty());
    assert!(m.without_chance.is_empty(), "{:?}", m.without_chance);
    assert!(m.unused_drop_tables.is_empty());
    assert_eq!(m.unnamed_groups, set([9]));
    assert_eq!(m.empty_groups, set([11008]));
    let c = &report.chests;
    assert!(c.shown_cannot_drop.is_empty() && c.drops_not_shown.is_empty());
    assert!(c.attribute_differences.is_empty());
    assert!(c.without_chance.is_empty(), "{:?}", c.without_chance);
    assert_eq!(
        c.weights,
        BTreeMap::from([(
            900,
            ChestWeights {
                weighted: 2,
                weight_sum: 2,
                percent: 0,
                candidates: 2
            }
        )])
    );
}

#[test]
fn operator_changes_show_up_in_their_sections() {
    let lists = lists();
    let mut rows = seed(&lists, &older()).unwrap().rows;
    // monster 10: slot 1 now gives another item with its own chance, slot 2 loses its chance; the
    // group member gets amount 3
    rows.slots[0].target = super::super::rows::Target::Item(200_000_099);
    rows.slots[0].drop_rate = Some(500);
    rows.slots[1].drop_rate = None;
    rows.monster_members[0].attributes.amount = 3;
    // monster 12 uses table 10 too; table 11 loses its monster
    rows.links.push(DropTableLink {
        npc_id: 12,
        drop_table_id: 10,
    });
    rows.links.retain(|l| l.npc_id != 11);
    // chest: the item candidate becomes a weighted one, the group candidate gets another chance and is
    // switched off
    rows.candidates[0].settings.weight = Some(70);
    rows.candidates[0].settings.chance_basis_points = None;
    rows.candidates[1].settings.weight = None;
    rows.candidates[1].settings.chance_basis_points = Some(10_000);
    rows.candidates[1].settings.is_active = false;
    let report = coverage(&lists, &rows);
    let m = &report.monsters;
    assert_eq!(
        m.shown_cannot_drop,
        BTreeMap::from([(10, set([200_000_001]))])
    );
    assert_eq!(
        m.drops_not_shown,
        BTreeMap::from([
            (10, set([200_000_099])),
            (12, set([200_000_007, 200_000_099]))
        ])
    );
    assert_eq!(
        m.attribute_differences[&10],
        [AttributeDifference {
            item_id: 200_000_007,
            shown: [attributes(1)].into_iter().collect(),
            given: [attributes(3)].into_iter().collect(),
        }]
    );
    assert_eq!(m.no_drop_table, set([11]));
    assert_eq!(m.unused_drop_tables, set([11]));
    assert_eq!(
        m.without_chance[&10],
        Unrated {
            unrated: 1,
            lots: 2
        }
    );
    let c = &report.chests;
    assert_eq!(
        c.shown_cannot_drop,
        BTreeMap::from([(900, set([300_000_011]))])
    );
    assert!(c.without_chance.is_empty());
    assert_eq!(
        c.weights[&900],
        ChestWeights {
            weighted: 1,
            weight_sum: 70,
            percent: 0,
            candidates: 2
        }
    );
}

#[test]
fn a_chest_item_with_other_attributes_is_an_attribute_difference() {
    let lists = lists();
    let mut rows = seed(&lists, &older()).unwrap().rows;
    rows.candidates[0].reward = Reward::Item {
        item_id: 300_000_001,
        attributes: attributes(6),
    };
    let report = coverage(&lists, &rows);
    assert_eq!(
        report.chests.attribute_differences[&900][0].item_id,
        300_000_001
    );
}

#[test]
fn a_direct_monster_slot_matches_any_shown_attributes() {
    let mut lists = lists();
    lists.monster_rows.push(row(4, 10, 200_000_007, 9));
    let mut rows = seed(&lists, &older()).unwrap().rows;
    rows.monster_members[0].attributes.amount = 4;
    let report = coverage(&lists, &rows);
    // item 200000007 is shown x1 (pool) and x9 (direct); the direct slot gives it, so no difference
    assert!(report.monsters.attribute_differences.is_empty());
}

#[test]
fn the_printed_report_has_every_section() {
    let lists = lists();
    let mut rows = seed(&lists, &older()).unwrap().rows;
    // the operator clears the chance of monster 10's first slot (the copy rates every slot, K172)
    rows.slots[0].drop_rate = None;
    let text = coverage(&lists, &rows).to_string();
    for line in [
        "drop_coverage monsters: 2 with a display list",
        "  shown, cannot drop: 0 monster(s), 0 item(s)",
        "  drops, not shown: 0 monster(s), 0 item(s)",
        "  attribute differences: 0 monster(s)",
        "  without chance: 1 monster(s), 1 slot(s)",
        "    npc 10: 1 of 2 slot(s)",
        "  no drop table: 0 monster(s): ",
        "  pools named by the display list but missing in the client: 1 pool(s), 1 row(s)",
        "    pool 11008: 1 row(s)",
        "  orphans: 0 drop table(s) used by no monster, 1 group(s) named by no slot, 1 group(s) without members",
        "    group(s) without members: 11008",
        "drop_coverage chests: 1 with a display list",
        "    chest 900: 2 weighted (sum 2), 0 percent, 2 candidate(s)",
    ] {
        assert!(
            text.lines().any(|l| l == line),
            "missing `{line}` in\n{text}"
        );
    }
}

#[test]
fn the_report_counts_monsters_without_drops() {
    let lists = lists();
    let mut rows = seed(&lists, &older()).unwrap().rows;
    let before = coverage(&lists, &rows);
    assert_eq!(
        before.summary().to_string(),
        "drop coverage, monsters: 2 with drop rows, 0 without: \n\
         drop coverage, chests: 1 with drop rows, 0 without: \n"
    );
    // Monster 10 loses its slots but keeps its table, monster 11 its table; the chest's candidates are
    // switched off. Monster 12, which the client does not list, drops too.
    rows.slots.retain(|slot| slot.drop_table_id != 10);
    for link in &mut rows.links {
        if link.npc_id == 11 {
            link.npc_id = 12;
        }
    }
    for candidate in &mut rows.candidates {
        candidate.settings.is_active = false;
    }
    let after = coverage(&lists, &rows);
    assert_eq!(after.monsters.with_lots, set([12]));
    assert_eq!(
        after.summary().to_string(),
        "drop coverage, monsters: 1 with drop rows, 2 without: 10, 11\n\
         drop coverage, chests: 0 with drop rows, 1 without: 900\n"
    );
}

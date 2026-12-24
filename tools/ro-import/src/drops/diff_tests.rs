//! Comparing the seed with the operator tables, without a database.
#![allow(clippy::unwrap_used, clippy::panic, reason = "test")]

use std::collections::{BTreeMap, BTreeSet};

use super::super::rows::{
    Attributes, ChestCandidate, DropGroup, DropTableLink, GroupMember, MonsterSlot, OperatorRows,
    Reward, Target,
};
use super::super::seed::{
    EQUAL_WEIGHT, Seed, ServerLimited, UNMEASURED_DROP_RATE, copied_candidate_settings,
};
use super::{CopyPlan, SeedRow};

/// The plan of a seed without server-limited rows.
fn plan(
    seed: &OperatorRows,
    current: &OperatorRows,
    items: &BTreeSet<i32>,
    overwrite: bool,
) -> CopyPlan {
    let seed = Seed {
        rows: seed.clone(),
        server_limited: ServerLimited::default(),
    };
    super::plan(&seed, current, items, overwrite)
}

/// A slot as the seed writes it when nothing measured it: chance 0 (K238).
fn slot(table: i32, number: i16, target: Target) -> MonsterSlot {
    MonsterSlot {
        drop_table_id: table,
        slot_number: number,
        target,
        drop_rate: Some(UNMEASURED_DROP_RATE),
        rune_type: 0,
        verified_on: None,
    }
}

fn member(group: i32, number: i16, item: i32, amount: i32) -> GroupMember {
    GroupMember {
        drop_group_id: group,
        member_number: number,
        item_id: item,
        attributes: Attributes {
            amount,
            duration: 0,
            expiration_time: 0,
        },
        weight: 1,
    }
}

fn group(id: i32) -> DropGroup {
    DropGroup {
        drop_group_id: id,
        description: None,
    }
}

fn candidate(id: i32, chest: i32, number: i16, reward: Reward) -> ChestCandidate {
    ChestCandidate {
        exchange_reward_id: id,
        required_item_id: chest,
        slot_number: number,
        reward,
        settings: copied_candidate_settings(),
    }
}

fn item(item_id: i32, amount: i32) -> Reward {
    Reward::Item {
        item_id,
        attributes: Attributes {
            amount,
            duration: 0,
            expiration_time: 0,
        },
    }
}

/// Monster 10 with two slots and group 7 (two members); chest 900 with two candidates.
fn seed() -> OperatorRows {
    OperatorRows {
        links: vec![DropTableLink {
            npc_id: 10,
            drop_table_id: 10,
        }],
        slots: vec![
            slot(10, 1, Target::Group(7)),
            slot(10, 2, Target::Item(SLOT_ITEM)),
        ],
        monster_groups: vec![group(7)],
        monster_members: vec![member(7, 1, 501, 1), member(7, 2, 502, 1)],
        candidates: vec![
            candidate(1, 900, 1, item(500, 5)),
            candidate(2, 900, 2, Reward::Group(3)),
        ],
        chest_groups: vec![group(3)],
        chest_members: vec![member(3, 1, 503, 1)],
    }
}

/// The items of the direct slots: above 1,000,000, so the client's generator reads them as items
/// (`monster_drop_slot.md` section 3); `SLOT_ITEM + n` stands beside the chest item `500 + n`.
const SLOT_ITEM: i32 = 110_000_500;

fn items() -> BTreeSet<i32> {
    [500, 501, 502, 503, 504, 900]
        .into_iter()
        .chain((0..=4).map(|n| SLOT_ITEM + n))
        .collect()
}

#[test]
fn a_first_copy_writes_every_row_as_new() {
    let plan = plan(&seed(), &OperatorRows::default(), &items(), false);
    assert_eq!(plan.links.inserted(), 1);
    assert_eq!(plan.slots.inserted(), 2);
    assert_eq!(plan.monster_groups.inserted(), 1);
    assert_eq!(plan.monster_members.inserted(), 2);
    assert_eq!(plan.candidates.inserted(), 2);
    assert_eq!(plan.chest_groups.inserted(), 1);
    assert_eq!(plan.chest_members.inserted(), 1);
    assert!(plan.slots.blocked.is_empty());
}

#[test]
fn a_second_copy_writes_nothing() {
    let plan = plan(&seed(), &seed(), &items(), false);
    assert_eq!((plan.slots.diff.same, plan.slots.writes.len()), (2, 0));
    assert_eq!(
        (plan.candidates.diff.same, plan.candidates.writes.len()),
        (2, 0)
    );
    assert_eq!(
        (plan.monster_members.diff.same, plan.links.diff.same),
        (2, 1)
    );
}

#[test]
fn operator_values_are_neither_compared_nor_changed() {
    let mut current = seed();
    current.slots[0].drop_rate = Some(500);
    current.slots[0].verified_on = Some("2026-12-12".to_owned());
    current.slots[1].rune_type = 2;
    current.monster_groups[0].description = Some("scrolls".to_owned());
    current.monster_members[0].weight = 9;
    current.candidates[0].settings.weight = Some(70);
    current.candidates[0].settings.chance_basis_points = None;
    current.candidates[1].settings.is_active = false;
    for overwrite in [false, true] {
        let plan = plan(&seed(), &current, &items(), overwrite);
        assert_eq!(plan.slots.diff.same, 2);
        assert_eq!(plan.links.diff.same, 1);
        assert_eq!(plan.monster_members.diff.same, 2);
        assert_eq!(plan.candidates.diff.same, 2);
        assert!(plan.slots.writes.is_empty() && plan.candidates.writes.is_empty());
    }
}

#[test]
fn a_different_copied_column_is_left_unchanged_without_overwrite() {
    let mut current = seed();
    current.slots[1].target = Target::Item(SLOT_ITEM + 4);
    current.monster_members[1].attributes.amount = 3;
    current.candidates[0].reward = item(500, 6);
    let plan = plan(&seed(), &current, &items(), false);
    assert_eq!(plan.slots.diff.different.len(), 1);
    assert_eq!(plan.monster_members.diff.different.len(), 1);
    assert_eq!(plan.candidates.diff.different.len(), 1);
    assert!(plan.slots.writes.is_empty());
    assert!(plan.monster_members.writes.is_empty());
    assert!(plan.candidates.writes.is_empty());
    let changed = &plan.slots.diff.different[0];
    assert_eq!(changed.existing.describe_key(), "drop table 10 slot 2");
    assert_eq!(changed.existing.describe_copied(), "item 110000504");
    assert_eq!(changed.replacement.describe_copied(), "item 110000500");
}

#[test]
fn overwrite_replaces_the_copied_columns_and_keeps_the_operator_values() {
    let mut current = seed();
    current.slots[1].target = Target::Item(SLOT_ITEM + 4);
    current.slots[1].drop_rate = Some(250);
    current.monster_members[1].attributes.amount = 3;
    current.monster_members[1].weight = 4;
    current.candidates[0].reward = item(500, 6);
    current.candidates[0].settings.weight = None;
    current.candidates[0].settings.chance_basis_points = Some(10_000);
    let plan = plan(&seed(), &current, &items(), true);
    assert_eq!((plan.slots.replaced(), plan.slots.inserted()), (1, 0));
    let write = &plan.slots.writes[0];
    assert_eq!(write.row.target, Target::Item(SLOT_ITEM));
    assert_eq!(write.row.drop_rate, Some(250));
    assert_eq!(write.replaces.as_ref(), Some(&current.slots[1]));
    let member = &plan.monster_members.writes[0].row;
    assert_eq!((member.attributes.amount, member.weight), (1, 4));
    let candidate = &plan.candidates.writes[0].row;
    assert_eq!(candidate.reward, item(500, 5));
    assert_eq!(candidate.settings.chance_basis_points, Some(10_000));
}

#[test]
fn the_placeholder_reaches_only_new_rows_and_never_replaces_an_operator_value() {
    // K172: the seed's placeholder chance is written only into a row the table lacks; a row the
    // table holds keeps its own value, rated or left unrated (NULL, a copy before K172), also when
    // `--overwrite` replaces its copied columns.
    let first = plan(&seed(), &OperatorRows::default(), &items(), false);
    let rates: Vec<Option<i32>> = first.slots.writes.iter().map(|w| w.row.drop_rate).collect();
    assert_eq!(rates, [Some(0), Some(0)]);
    let chances: Vec<(Option<i32>, Option<i32>)> = first
        .candidates
        .writes
        .iter()
        .map(|w| (w.row.settings.weight, w.row.settings.chance_basis_points))
        .collect();
    assert_eq!(chances, [(Some(EQUAL_WEIGHT), None); 2]);

    let mut current = seed();
    // every row differs from the client lists in a copied column and holds its own operator value
    current.slots[0].target = Target::Item(SLOT_ITEM + 3);
    current.slots[0].drop_rate = Some(250);
    current.slots[1].target = Target::Item(SLOT_ITEM + 4);
    current.slots[1].drop_rate = None;
    current.monster_members[0].attributes.amount = 3;
    current.monster_members[0].weight = 9;
    current.candidates[0].reward = item(500, 6);
    current.candidates[0].settings.weight = Some(70);
    current.candidates[0].settings.chance_basis_points = None;
    current.candidates[1].slot_number = 3;
    current.candidates[1].settings.weight = None;
    current.candidates[1].settings.chance_basis_points = None;
    let plan = plan(&seed(), &current, &items(), true);
    // vacuum guard: every differing row is replaced
    assert_eq!(
        (
            plan.slots.replaced(),
            plan.monster_members.replaced(),
            plan.candidates.replaced()
        ),
        (2, 1, 2)
    );
    let rates: Vec<((i32, i16), Option<i32>)> = plan
        .slots
        .writes
        .iter()
        .map(|w| (w.row.key(), w.row.drop_rate))
        .collect();
    assert_eq!(rates, [((10, 1), Some(250)), ((10, 2), None)]);
    assert_eq!(plan.monster_members.writes[0].row.weight, 9);
    let chances: Vec<(i32, Option<i32>, Option<i32>)> = plan
        .candidates
        .writes
        .iter()
        .map(|w| {
            (
                w.row.exchange_reward_id,
                w.row.settings.weight,
                w.row.settings.chance_basis_points,
            )
        })
        .collect();
    assert_eq!(chances, [(1, Some(70), None), (2, None, None)]);
}

#[test]
fn a_removed_row_of_a_known_owner_is_missing_and_written_only_with_overwrite() {
    let mut current = seed();
    current.slots.remove(0);
    current.monster_members.remove(1);
    let without = plan(&seed(), &current, &items(), false);
    assert_eq!(without.slots.diff.missing.len(), 1);
    assert_eq!(without.monster_members.diff.missing.len(), 1);
    assert!(without.slots.writes.is_empty() && without.monster_members.writes.is_empty());
    let with = plan(&seed(), &current, &items(), true);
    assert_eq!(with.slots.inserted(), 1);
    assert_eq!(with.monster_members.inserted(), 1);
    // a row written back is a row the table lacked: it gets the seed's values, the K172 placeholder
    assert_eq!(
        with.slots.writes[0].row.drop_rate,
        Some(UNMEASURED_DROP_RATE)
    );
}

#[test]
fn a_monster_is_known_by_its_link_only() {
    // the link was deleted; the remaining slot does not make the monster known, so the copy writes
    // the link and the slot that is not there as new rows
    let mut current = seed();
    current.links.clear();
    current.slots.remove(1);
    let plan = plan(&seed(), &current, &items(), false);
    assert_eq!(plan.links.inserted(), 1);
    assert_eq!((plan.slots.diff.same, plan.slots.inserted()), (1, 1));
    assert!(plan.slots.diff.missing.is_empty());
}

#[test]
fn a_monster_linked_to_another_table_is_not_compared() {
    // the operator points monster 10 at table 11 and removes table 10's slots
    let mut current = seed();
    current.links[0].drop_table_id = 11;
    current.slots = vec![slot(11, 1, Target::Item(SLOT_ITEM + 4))];
    for overwrite in [false, true] {
        let plan = plan(&seed(), &current, &items(), overwrite);
        assert_eq!(plan.operator_links, [(10, 11)]);
        assert!(plan.links.writes.is_empty() && plan.slots.writes.is_empty());
        assert!(plan.links.diff.missing.is_empty() && plan.slots.diff.missing.is_empty());
        assert!(
            plan.links.diff.extra.is_empty(),
            "the operator link is not listed twice"
        );
        // table 11 is the operator's: kept and listed
        assert_eq!(
            plan.slots.diff.extra,
            [slot(11, 1, Target::Item(SLOT_ITEM + 4))]
        );
        assert!(plan.slots.blocked.is_empty());
    }
}

#[test]
fn a_new_monster_whose_number_is_an_operator_table_is_blocked() {
    // monster 20 is new in the client lists; the operator already uses table 20 for monster 10
    let mut current = seed();
    current.links[0].drop_table_id = 20;
    current.slots = vec![slot(20, 1, Target::Item(SLOT_ITEM + 4))];
    let mut seed = seed();
    seed.links.push(DropTableLink {
        npc_id: 20,
        drop_table_id: 20,
    });
    seed.slots.push(slot(20, 1, Target::Item(SLOT_ITEM + 1)));
    seed.slots.push(slot(20, 2, Target::Item(SLOT_ITEM + 2)));
    for overwrite in [false, true] {
        let plan = plan(&seed, &current, &items(), overwrite);
        assert_eq!(plan.operator_links, [(10, 20)]);
        assert!(plan.slots.writes.is_empty() && plan.links.writes.is_empty());
        let reason = "drop table 20 is used by the operator link of npc 10; resolve by hand";
        assert_eq!(
            plan.links.blocked,
            [(seed.links[1].clone(), reason.to_owned())]
        );
        let blocked: Vec<(i32, i16)> = plan.slots.blocked.iter().map(|(s, _)| s.key()).collect();
        assert_eq!(blocked, [(20, 1), (20, 2)]);
        // the operator's table 20 is neither compared with monster 20 nor reported as different
        assert!(plan.slots.diff.different.is_empty() && plan.slots.diff.extra.is_empty());
    }
}

#[test]
fn rows_limited_to_certain_servers_are_blocked() {
    let seed = Seed {
        rows: seed(),
        server_limited: ServerLimited {
            slots: BTreeMap::from([((10, 2), "1,3".to_owned())]),
            monster_members: BTreeMap::from([((7, 1), "2".to_owned())]),
            candidates: BTreeMap::from([(2, "4".to_owned())]),
            chest_members: BTreeMap::new(),
        },
    };
    let plan = super::plan(&seed, &OperatorRows::default(), &items(), false);
    assert_eq!(plan.slots.inserted(), 1);
    assert_eq!(
        plan.slots.blocked[0].1,
        "the client lists it for server(s) 1,3 only (ServerID); the operator tables have no server column"
    );
    assert_eq!(plan.monster_members.blocked.len(), 1);
    assert_eq!(plan.candidates.blocked.len(), 1);
    assert_eq!(plan.candidates.blocked[0].0.exchange_reward_id, 2);
}

#[test]
fn rows_with_amount_zero_are_blocked_instead_of_breaking_a_check() {
    let mut seed = seed();
    seed.monster_members[0].attributes.amount = 0;
    seed.candidates[0].reward = item(500, 0);
    let plan = plan(&seed, &OperatorRows::default(), &items(), false);
    assert_eq!(
        plan.monster_members.blocked[0].1,
        "amount 0 is below 1 (the member would give nothing; amount check)"
    );
    assert_eq!(
        plan.candidates.blocked[0].1,
        "item count 0 is below 1 (the candidate would give nothing; exchange_reward_item_count_check)"
    );
    assert_eq!(
        (plan.monster_members.inserted(), plan.candidates.inserted()),
        (1, 1)
    );
}

#[test]
fn a_new_owner_is_written_while_a_known_one_is_left_alone() {
    let mut current = seed();
    current.slots[1].target = Target::Item(SLOT_ITEM + 4);
    let mut seed = seed();
    seed.links.push(DropTableLink {
        npc_id: 20,
        drop_table_id: 20,
    });
    seed.slots.push(slot(20, 1, Target::Item(SLOT_ITEM + 1)));
    let plan = plan(&seed, &current, &items(), false);
    assert_eq!(plan.links.inserted(), 1);
    assert_eq!(plan.slots.writes.len(), 1);
    assert_eq!(plan.slots.writes[0].row.drop_table_id, 20);
    assert_eq!(plan.slots.diff.different.len(), 1);
}

#[test]
fn operator_additions_are_extra_and_kept() {
    let mut current = seed();
    current.slots.push(slot(10, 3, Target::Item(SLOT_ITEM + 4)));
    current.monster_groups.push(group(99));
    current.monster_members.push(member(99, 1, 504, 1));
    current.candidates.push(candidate(50, 900, 3, item(504, 1)));
    for overwrite in [false, true] {
        let plan = plan(&seed(), &current, &items(), overwrite);
        assert_eq!(
            plan.slots.diff.extra,
            [slot(10, 3, Target::Item(SLOT_ITEM + 4))]
        );
        assert_eq!(plan.monster_groups.diff.extra, [group(99)]);
        assert_eq!(plan.monster_members.diff.extra.len(), 1);
        assert_eq!(plan.candidates.diff.extra.len(), 1);
        assert!(plan.slots.writes.is_empty() && plan.candidates.writes.is_empty());
    }
}

#[test]
fn a_row_naming_an_unknown_item_is_blocked() {
    let items: BTreeSet<i32> = [501, 502, 503, 900, SLOT_ITEM + 1].into_iter().collect();
    let plan = plan(&seed(), &OperatorRows::default(), &items, false);
    assert_eq!(plan.slots.inserted(), 1);
    assert_eq!(plan.slots.blocked.len(), 1);
    assert_eq!(
        plan.slots.blocked[0].1,
        "item 110000500 is not in content.item"
    );
    assert_eq!(plan.candidates.blocked.len(), 1);
    assert_eq!(plan.candidates.blocked[0].0.exchange_reward_id, 1);
}

#[test]
fn a_chest_slot_held_by_an_operator_row_blocks_the_missing_candidate() {
    let mut current = seed();
    current.candidates.remove(0);
    current.candidates.push(candidate(77, 900, 1, item(504, 1)));
    let plan = plan(&seed(), &current, &items(), true);
    assert!(plan.candidates.writes.is_empty());
    assert_eq!(plan.candidates.blocked.len(), 1);
    assert_eq!(
        plan.candidates.blocked[0].1,
        "chest 900 slot 1 is held by another row"
    );
    assert_eq!(plan.candidates.diff.extra.len(), 1);
}

#[test]
fn swapped_chest_slots_are_replaced_together() {
    let mut current = seed();
    current.candidates[0].slot_number = 2;
    current.candidates[1].slot_number = 1;
    let plan = plan(&seed(), &current, &items(), true);
    assert_eq!(plan.candidates.replaced(), 2);
    assert!(plan.candidates.blocked.is_empty());
}

#[test]
fn a_blocked_replacement_keeps_its_slot_for_the_old_row() {
    let mut current = seed();
    // candidate 1 moved to slot 3; the operator's row 60 holds slot 1; the client moved candidate 2
    // to slot 3 as well
    current.candidates[0].slot_number = 3;
    current.candidates.push(candidate(60, 900, 1, item(504, 1)));
    let mut seed = seed();
    seed.candidates[1].slot_number = 3;
    let plan = plan(&seed, &current, &items(), true);
    // 1 cannot return to slot 1 (row 60 stays), so it keeps slot 3, and 2 cannot take slot 3
    let blocked: Vec<i32> = plan
        .candidates
        .blocked
        .iter()
        .map(|(c, _)| c.exchange_reward_id)
        .collect();
    assert_eq!(blocked, [1, 2]);
    assert!(plan.candidates.writes.is_empty());
}

#[test]
fn rows_outside_the_generator_bounds_are_blocked() {
    // monster_drop_slot.md 2f (K143): a future client list outside the bounds of the client's drop
    // generator is listed, not written (the table checks would abort the copy's transaction).
    let mut seed = seed();
    // a 13th slot, a direct item the client would read as a group, a group it would read as an item
    for number in 3..=13 {
        seed.slots.push(slot(10, number, Target::Item(SLOT_ITEM)));
    }
    seed.slots.push(slot(11, 1, Target::Item(1_000_000)));
    seed.slots.push(slot(11, 2, Target::Group(1_000_001)));
    seed.links.push(DropTableLink {
        npc_id: 11,
        drop_table_id: 11,
    });
    // the pool 1,000,001 with a member, and a member above 9,999 pieces
    seed.monster_groups.push(group(1_000_001));
    seed.monster_members.push(member(1_000_001, 1, 501, 1));
    seed.monster_members.push(member(7, 3, 501, 10_000));
    // the same numbers in the chest tables are not bounded: chests are not part of the generator
    seed.chest_groups.push(group(1_000_001));
    seed.chest_members.push(member(1_000_001, 1, 503, 10_000));
    let plan = plan(&seed, &OperatorRows::default(), &items(), false);
    let reasons = |blocked: &[(MonsterSlot, String)]| -> Vec<((i32, i16), String)> {
        blocked.iter().map(|(s, r)| (s.key(), r.clone())).collect()
    };
    assert_eq!(
        reasons(&plan.slots.blocked),
        [
            (
                (10, 13),
                "slot 13 is beyond the client's 12 slots (monster_drop_slot_slot_number_check)"
                    .to_owned()
            ),
            (
                (11, 1),
                "item 1000000 is at most 1000000: the client would read it as a group (monster_drop_slot_item_id_check)"
                    .to_owned()
            ),
            (
                (11, 2),
                "group 1000001 is above 1000000: the client would read it as an item (drop_group_id check)"
                    .to_owned()
            ),
        ]
    );
    assert_eq!(plan.slots.inserted(), 2 + 10);
    assert_eq!(
        plan.monster_groups.blocked,
        [(
            group(1_000_001),
            "group 1000001 is above 1000000: the client would read it as an item (drop_group_id check)"
                .to_owned()
        )]
    );
    let members: Vec<((i32, i16), String)> = plan
        .monster_members
        .blocked
        .iter()
        .map(|(m, r)| (m.key(), r.clone()))
        .collect();
    assert_eq!(
        members,
        [
            (
                (1_000_001, 1),
                "group 1000001 is above 1000000: the client would read it as an item (drop_group_id check)"
                    .to_owned()
            ),
            (
                (7, 3),
                "amount 10000 is above 9999: the client skips the member (amount check)".to_owned()
            ),
        ]
    );
    assert_eq!(plan.monster_members.inserted(), 2);
    assert!(plan.chest_groups.blocked.is_empty() && plan.chest_members.blocked.is_empty());
    assert_eq!(
        (plan.chest_groups.inserted(), plan.chest_members.inserted()),
        (2, 2)
    );
}

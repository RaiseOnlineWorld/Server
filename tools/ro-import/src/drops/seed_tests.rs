//! The seed without a database (`monster_drop_slot.md` 2d, `exchange_reward.md` 2c).
#![allow(clippy::unwrap_used, clippy::panic, reason = "test")]

use super::super::DropError;
use super::super::official::OfficialChances;
use super::super::rows::{
    Attributes, DisplayLists, DisplayRow, DropGroup, DropTableLink, PoolMember, Reward, Target,
};
use super::{
    EQUAL_WEIGHT, MONSTER_GROUP_CELLS, PLACEHOLDER_CHANCE_BASIS_POINTS, UNMEASURED_DROP_RATE,
    copied_candidate_settings, missing_pool_description, placeholder_member_weight, seed,
};

/// The chances of the lists of build 2026-12-04, which these lists stand in for.
fn older() -> OfficialChances {
    OfficialChances::for_build("2026-12-04").unwrap()
}

fn attributes(amount: i32, duration: i32, expiration_time: i32) -> Attributes {
    Attributes {
        amount,
        duration,
        expiration_time,
    }
}

fn row(id: i32, owner: i32, item_or_pool_id: i32, amount: i32) -> DisplayRow {
    DisplayRow {
        id,
        owner,
        item_or_pool_id,
        attributes: attributes(amount, 1, 0),
        server_id: "0".to_owned(),
    }
}

fn member(id: i32, pool_id: i32, item_id: i32, amount: i32) -> PoolMember {
    PoolMember {
        id,
        pool_id,
        item_id,
        attributes: attributes(amount, 0, 0),
        server_id: "0".to_owned(),
    }
}

/// Two monsters (rows out of id order, a repeated row, the boundary 100,000,000 and a missing pool) and
/// one chest with an item and a group row.
fn lists() -> DisplayLists {
    DisplayLists {
        monster_rows: vec![
            row(12, 501, 100_000_001, 1),
            row(10, 501, 7, 1),
            row(11, 501, 7, 1),
            row(13, 400, 100_000_000, 1),
            row(14, 400, 11008, 50),
        ],
        monster_pools: vec![
            member(3, 7, 200_000_002, 2),
            member(1, 7, 200_000_001, 1),
            member(2, 9, 200_000_009, 1),
            member(4, 100_000_000, 200_000_100, 1),
        ],
        chest_rows: vec![
            row(31, 379_101_000, 1, 0),
            row(30, 379_101_000, 391_010_000, 50),
        ],
        chest_pools: vec![member(1, 1, 379_016_000, 1)],
    }
}

#[test]
fn every_monster_with_a_list_gets_its_own_drop_table() {
    let rows = seed(&lists(), &older()).unwrap().rows;
    assert_eq!(
        rows.links,
        [
            DropTableLink {
                npc_id: 400,
                drop_table_id: 400
            },
            DropTableLink {
                npc_id: 501,
                drop_table_id: 501
            },
        ]
    );
}

#[test]
fn slots_are_numbered_per_monster_in_id_order_and_split_into_item_or_group() {
    let rows = seed(&lists(), &older()).unwrap().rows;
    let slots: Vec<(i32, i16, Target)> = rows
        .slots
        .iter()
        .map(|s| (s.drop_table_id, s.slot_number, s.target))
        .collect();
    assert_eq!(
        slots,
        [
            // 100,000,000 itself is a pool; 11008 is named but missing
            (400, 1, Target::Group(100_000_000)),
            (400, 2, Target::Group(11008)),
            // the repeated row stays a slot of its own (reading R1)
            (501, 1, Target::Group(7)),
            (501, 2, Target::Group(7)),
            (501, 3, Target::Item(100_000_001)),
        ]
    );
    for slot in &rows.slots {
        assert_eq!(
            (slot.drop_rate, slot.rune_type),
            (Some(UNMEASURED_DROP_RATE), 0),
            "{slot:?}"
        );
    }
}

#[test]
fn a_slot_nobody_measured_never_fires_and_a_chest_reward_is_one_equal_outcome() {
    // K238: no copied slot starts at the 50 % of K172 any more; K294: neither does a chest candidate,
    // which is one equal-weight outcome of its chest.
    assert_eq!(UNMEASURED_DROP_RATE, 0);
    assert_eq!(PLACEHOLDER_CHANCE_BASIS_POINTS, 5_000);
    let rows = seed(&lists(), &older()).unwrap().rows;
    // vacuum guard: the five slots and two candidates of `lists`
    assert_eq!((rows.slots.len(), rows.candidates.len()), (5, 2));
    assert!(rows.slots.iter().all(|s| s.drop_rate == Some(0)));
    for candidate in &rows.candidates {
        // a weighted candidate, never a percent one as well: the table refuses both together
        // (`exchange_reward_chance_or_weight_check`)
        assert_eq!(
            (
                candidate.settings.weight,
                candidate.settings.chance_basis_points
            ),
            (Some(EQUAL_WEIGHT), None),
            "candidate {}",
            candidate.exchange_reward_id
        );
    }
}

#[test]
fn monster_group_weights_fill_the_ten_thousand_cells_and_chest_group_weights_stay_equal() {
    // K172: a monster group's lottery gives nothing on a cell no member fills
    // (`monster_drop_group_item.md` 2c), so the placeholder weights split the 10,000 cells: a slot
    // that fires always gives a member. A chest group draws in proportion to the weights and always
    // gives one, so its members keep the equal weight 1.
    let mut lists = lists();
    lists.monster_pools.extend([
        member(5, 20, 200_000_201, 1),
        member(6, 20, 200_000_202, 1),
        member(7, 20, 200_000_203, 1),
    ]);
    lists.chest_pools.push(member(2, 1, 379_017_000, 1));
    let rows = seed(&lists, &older()).unwrap().rows;
    let weights = |group: i32| -> Vec<i32> {
        rows.monster_members
            .iter()
            .filter(|m| m.drop_group_id == group)
            .map(|m| m.weight)
            .collect()
    };
    assert_eq!(weights(20), [3_334, 3_333, 3_333]);
    assert_eq!(weights(7), [5_000, 5_000]);
    assert_eq!(weights(9), [10_000]);
    let chest: Vec<i32> = rows.chest_members.iter().map(|m| m.weight).collect();
    assert_eq!(chest, [EQUAL_WEIGHT, EQUAL_WEIGHT]);
    // every monster group with members fills exactly the 10,000 cells
    let mut sums: std::collections::BTreeMap<i32, i32> = std::collections::BTreeMap::new();
    for m in &rows.monster_members {
        *sums.entry(m.drop_group_id).or_default() += m.weight;
    }
    // vacuum guard: groups 7, 9, 20 and 100,000,000
    assert_eq!(sums.len(), 4);
    assert!(sums.values().all(|s| *s == 10_000), "{sums:?}");
}

#[test]
fn placeholder_member_weights_split_the_cells_over_the_members_the_lottery_reads() {
    assert_eq!(MONSTER_GROUP_CELLS, 10_000);
    // 7 members: 10,000 = 4 × 1,429 + 3 × 1,428, the larger shares first
    let seven: Vec<i32> = (0..7).map(|i| placeholder_member_weight(i, 7)).collect();
    assert_eq!(seven, [1_429, 1_429, 1_429, 1_429, 1_428, 1_428, 1_428]);
    // the largest pool of build 2026-12-04 has 160 members: 80 × 63 + 80 × 62
    let largest: Vec<i32> = (0..160)
        .map(|i| placeholder_member_weight(i, 160))
        .collect();
    assert_eq!(largest.iter().sum::<i32>(), 10_000);
    assert_eq!((largest[79], largest[80]), (63, 62));
    // the lottery reads the first 251 members only: they share the cells, the rest keep weight 1
    let long: Vec<i32> = (0..300)
        .map(|i| placeholder_member_weight(i, 300))
        .collect();
    assert_eq!(long[..251].iter().sum::<i32>(), 10_000);
    assert_eq!((long[0], long[250]), (40, 39));
    assert!(long[251..].iter().all(|w| *w == EQUAL_WEIGHT));
    // a lone member takes every cell
    assert_eq!(placeholder_member_weight(0, 1), 10_000);
}

#[test]
fn every_pool_becomes_a_group_and_a_missing_pool_an_empty_group() {
    let rows = seed(&lists(), &older()).unwrap().rows;
    assert_eq!(
        rows.monster_groups,
        [
            DropGroup {
                drop_group_id: 7,
                description: None
            },
            DropGroup {
                drop_group_id: 9,
                description: None
            },
            DropGroup {
                drop_group_id: 11008,
                description: Some(missing_pool_description("content.monster_drop_info", 11008)),
            },
            DropGroup {
                drop_group_id: 100_000_000,
                description: None
            },
        ]
    );
    let members: Vec<(i32, i16, i32, i32, i32)> = rows
        .monster_members
        .iter()
        .map(|m| {
            (
                m.drop_group_id,
                m.member_number,
                m.item_id,
                m.attributes.amount,
                m.weight,
            )
        })
        .collect();
    // the placeholder weights fill each group's 10,000 cells (K172)
    assert_eq!(
        members,
        [
            (7, 1, 200_000_001, 1, 5_000),
            (7, 2, 200_000_002, 2, 5_000),
            (9, 1, 200_000_009, 1, 10_000),
            (100_000_000, 1, 200_000_100, 1, 10_000),
        ]
    );
}

#[test]
fn chest_candidates_keep_the_source_id_and_carry_attributes_only_for_items() {
    let rows = seed(&lists(), &older()).unwrap().rows;
    let candidates: Vec<(i32, i32, i16, Reward)> = rows
        .candidates
        .iter()
        .map(|c| {
            (
                c.exchange_reward_id,
                c.required_item_id,
                c.slot_number,
                c.reward,
            )
        })
        .collect();
    assert_eq!(
        candidates,
        [
            (
                30,
                379_101_000,
                1,
                Reward::Item {
                    item_id: 391_010_000,
                    attributes: attributes(50, 1, 0)
                }
            ),
            // amount 0 of a group row is not carried (the members' own values apply)
            (31, 379_101_000, 2, Reward::Group(1)),
        ]
    );
    for candidate in &rows.candidates {
        assert_eq!(candidate.settings, copied_candidate_settings());
    }
    let settings = copied_candidate_settings();
    assert_eq!(
        (
            settings.group_description.as_str(),
            settings.zone_id,
            settings.nation,
            settings.level_minimum,
            settings.level_maximum,
            settings.rune_type,
            settings.item_flag,
            settings.weight,
            settings.chance_basis_points,
            settings.is_active
        ),
        // K294: the equal weight, no chance
        ("", 0, 0, 0, 255, 0, 0, Some(1), None, true)
    );
    assert_eq!(rows.chest_groups.len(), 1);
    assert_eq!(rows.chest_members.len(), 1);
}

#[test]
fn monster_and_chest_pools_keep_separate_number_spaces() {
    let rows = seed(&lists(), &older()).unwrap().rows;
    // chest pool 1 exists, monster pool 1 does not
    assert!(rows.chest_groups.iter().any(|g| g.drop_group_id == 1));
    assert!(!rows.monster_groups.iter().any(|g| g.drop_group_id == 1));
}

#[test]
fn a_pool_number_below_one_is_refused() {
    let mut lists = lists();
    lists.monster_rows.push(row(99, 400, 0, 1));
    match seed(&lists, &older()) {
        Err(DropError::Source { table, key, msg }) => {
            assert_eq!(table, "content.monster_drop_info");
            assert_eq!(key, "pool 0");
            assert!(msg.contains("at least 1"), "{msg}");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn empty_lists_give_no_rows() {
    let rows = seed(&DisplayLists::default(), &older()).unwrap().rows;
    assert_eq!(rows, Default::default());
}

#[test]
fn rows_limited_to_certain_servers_are_recorded_by_their_seed_key() {
    let mut limited_lists = lists();
    limited_lists.monster_rows[0].server_id = "1,3".to_owned(); // id 12: monster 501 slot 3
    limited_lists.monster_pools[0].server_id = "2".to_owned(); // id 3: pool 7 member 2
    limited_lists.chest_rows[1].server_id = "4".to_owned(); // id 30
    limited_lists.chest_pools[0].server_id = "5".to_owned(); // pool 1 member 1
    let seed = seed(&limited_lists, &older()).unwrap();
    let limited = &seed.server_limited;
    assert_eq!(
        limited.slots.get(&(501, 3)).map(String::as_str),
        Some("1,3")
    );
    assert_eq!(limited.slots.len(), 1);
    assert_eq!(
        limited.monster_members.get(&(7, 2)).map(String::as_str),
        Some("2")
    );
    assert_eq!(limited.candidates.get(&30).map(String::as_str), Some("4"));
    assert_eq!(
        limited.chest_members.get(&(1, 1)).map(String::as_str),
        Some("5")
    );
    // the seed rows themselves are unchanged
    assert_eq!(seed.rows, super::seed(&lists(), &older()).unwrap().rows);
}

//! Unit tests of the drop tables (no database).

use super::*;

#[test]
fn expiration_follows_the_client_tooltip_rule() {
    assert_eq!(Expiration::from_stored(0), Some(Expiration::Never));
    assert_eq!(Expiration::from_stored(60), Some(Expiration::Minutes(60)));
    assert_eq!(
        Expiration::from_stored(9_999_999),
        Some(Expiration::Minutes(9_999_999))
    );
    assert_eq!(
        Expiration::from_stored(10_000_000),
        Some(Expiration::UnixSeconds(10_000_000))
    );
    assert_eq!(Expiration::from_stored(-1), None);
}

fn slot(rate: Option<u16>) -> DropSlotDef {
    DropSlotDef {
        reward: DropReward::Item(ItemId(1)),
        rate: rate.map(DropRate),
        rune_layout: RuneLayout::None,
    }
}

#[test]
fn a_table_without_any_chance_is_counted_by_the_coverage_report() {
    let drops = DropTables::new(
        [(NpcId(10), 10), (NpcId(11), 11), (NpcId(12), 12)],
        [
            (10, slot(None)),
            (10, slot(None)),
            (11, slot(None)),
            (11, slot(Some(5))),
        ],
        BTreeMap::new(),
    )
    .unwrap();
    let coverage = drops.coverage();
    assert_eq!(coverage.monsters_with_table, 3);
    // Monster 10 has no chance; monster 12 has a drop table and no slot at all.
    assert_eq!(coverage.monsters_without_chance, 2);
    assert_eq!((coverage.slots, coverage.slots_without_chance), (4, 3));
    assert_eq!(coverage.slots_above_scale, 0);
    assert!(drops.table_for(NpcId(12)).unwrap().slots.is_empty());
    assert!(drops.table_for(NpcId(99)).is_none());
}

#[test]
fn a_slots_table_without_a_monster_row_is_no_monsters_table() {
    // The rows say which monsters have a table; slots alone make none.
    let drops = DropTables::new([], [(10, slot(Some(5)))], BTreeMap::new()).unwrap();
    assert!(drops.table_for(NpcId(10)).is_none());
    assert_eq!(drops.coverage().monsters_with_table, 0);
}

#[test]
fn a_link_to_another_number_and_a_thirteenth_slot_stop_the_build() {
    match DropTables::new([(NpcId(10), 11)], [], BTreeMap::new()).unwrap_err() {
        ContentError::DropRow { row, problem } => {
            assert_eq!(row, DropRowKey::Monster(10));
            assert_eq!(problem, DropRowProblem::LinkedTable(11));
        }
        other => panic!("{other}"),
    }
    let twelve = (0..DROP_SLOTS).map(|_| (10, slot(None)));
    assert!(DropTables::new([(NpcId(10), 10)], twelve, BTreeMap::new()).is_ok());
    let thirteen = (0..=DROP_SLOTS).map(|_| (10, slot(None)));
    match DropTables::new([(NpcId(10), 10)], thirteen, BTreeMap::new()).unwrap_err() {
        ContentError::DropRow { row, problem } => {
            assert_eq!(
                row,
                DropRowKey::Slot {
                    drop_table_id: 10,
                    slot_number: 13
                }
            );
            assert_eq!(problem, DropRowProblem::SlotPosition(13));
        }
        other => panic!("{other}"),
    }
}

#[test]
fn drop_rate_is_a_chance_of_ten_thousand() {
    // fpl 5.3: roll 1..=10000, the slot fires when roll <= chance.
    let rate = DropRate(2500);
    assert!(rate.fires_on(1) && rate.fires_on(2500));
    assert!(!rate.fires_on(2501) && !rate.fires_on(DROP_ROLL_SCALE));
    assert!(!rate.always_fires());
    assert!(DropRate(1).fires_on(1) && !DropRate(1).fires_on(2));
    assert!(DropRate(DROP_ROLL_SCALE).always_fires());
    assert!(DropRate(DROP_ROLL_SCALE).fires_on(DROP_ROLL_SCALE));
    assert!(DropRate(u16::MAX).always_fires());
    let drops = DropTables::new(
        [(NpcId(10), 10)],
        [(10, slot(Some(10_000))), (10, slot(Some(10_001)))],
        BTreeMap::new(),
    )
    .unwrap();
    assert_eq!(drops.coverage().slots_above_scale, 1);
}

#[test]
fn box_mode_reads_the_sign_of_the_stored_value() {
    // fpl 5.1: m_iItem < 0 no drops, 0 one shared roll, > 0 one roll per player.
    for (stored, mode) in [
        (i32::MIN, BoxMode::NoDrops),
        (-1, BoxMode::NoDrops),
        (0, BoxMode::Shared),
        (1, BoxMode::PerPlayer),
        (55_001, BoxMode::PerPlayer),
        (i32::MAX, BoxMode::PerPlayer),
    ] {
        assert_eq!(BoxMode::from_stored(stored), mode, "{stored}");
    }
}

#[test]
fn drop_limit_zero_means_no_cap() {
    let limit = |maximum_drop, rune_maximum_drop| DropLimit {
        maximum_drop,
        reset_minutes: 60,
        rune_maximum_drop,
        rune_reset_minutes: 60,
    };
    assert_eq!(limit(0, 0).item_cap(), None);
    assert_eq!(limit(0, 0).rune_cap(), None);
    assert_eq!(limit(3, 1).item_cap(), Some(3));
    assert_eq!(limit(3, 1).rune_cap(), Some(1));
}

#[test]
fn an_unconditional_member_carries_the_column_defaults() {
    let member = DropMember {
        item: ItemId(2),
        amount: 1,
        duration: 0,
        expiration: Expiration::Never,
        weight: 1,
    };
    let m = MonsterGroupMember::unconditional(3, member);
    assert_eq!((m.member_number, m.member), (3, member));
    assert_eq!(m.conditions, MemberConditions::NONE);
    assert_eq!(m.conditions.nation, Nation::All);
    assert_eq!(m.conditions.zone, None);
    assert_eq!(m.item_flag, ItemFlag::ItemFlagNone);
    assert_eq!(m.rune_layout, RuneLayout::None);
    assert!(m.is_active);
}

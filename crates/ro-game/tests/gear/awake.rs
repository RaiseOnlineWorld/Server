//! Step 8 of the recalc, the awake-level bonuses (Phase 4 Task 27; `0x145777DA0`,
//! `formulas-progression-loot.md`): the row of the awake level adds `BonusData` and the own class's list
//! through the rune-line adder, at the row's character level only, before the limits.

use std::collections::BTreeMap;

use ro_content::{AwakeBonus, AwakeBonusList, AwakeRow, BonusLimitTable};
use ro_protocol::enums::ERuinType;

use super::Setup;

/// An active row of character level `level`: fire resistance 10 and defence 5 for every class, strength
/// and stamina 1 for a priest, strength 50 for a warrior.
fn row(level: i32) -> AwakeRow {
    let list = |entries: &[(ERuinType, i32)]| {
        entries
            .iter()
            .map(|&(kind, value)| AwakeBonus { kind, value })
            .collect::<Vec<_>>()
    };
    AwakeRow {
        main_character_level: level,
        is_active: true,
        required: Vec::new(),
        bonuses: BTreeMap::from([
            (
                AwakeBonusList::Every,
                list(&[(ERuinType::Flameresistance, 10), (ERuinType::Acbonus, 5)]),
            ),
            (
                AwakeBonusList::Priest,
                list(&[(ERuinType::Strstat, 1), (ERuinType::Healthstat, 1)]),
            ),
            (AwakeBonusList::Warrior, list(&[(ERuinType::Strstat, 50)])),
        ]),
    }
}

#[test]
fn the_awake_row_adds_every_class_list_and_the_own_class_list() {
    // The setup's Paladin is a priest (category 4) of level 82.
    let mut setup = Setup::new();
    let without = setup.derive(&[]);
    setup.awake = Some(row(setup.level));
    let with = setup.derive(&[]);
    assert_eq!(
        with.resistances.fire,
        without.resistances.fire + 10,
        "BonusData"
    );
    assert_eq!(with.item_ac, without.item_ac + 5, "BonusData");
    assert_eq!(
        with.item_stats.strength,
        without.item_stats.strength + 1,
        "the priest list, not the warrior's 50"
    );
    assert_eq!(with.item_stats.stamina, without.item_stats.stamina + 1);
    assert!(with.max_health > without.max_health, "stamina counts in HP");
}

#[test]
fn the_awake_row_counts_only_at_its_character_level() {
    let mut setup = Setup::new();
    let without = setup.derive(&[]);
    setup.awake = Some(row(setup.level + 3));
    let with = setup.derive(&[]);
    assert_eq!(with, without);
    setup.awake = Some(row(setup.level));
    assert_ne!(
        setup.derive(&[]),
        without,
        "vacuum guard: the row counts at its level"
    );
}

#[test]
fn the_limits_come_after_the_awake_bonuses() {
    let mut setup = Setup::new();
    // Resistances (limit 56) at most 4.
    setup.limits =
        BonusLimitTable::new((38..=56).map(|id| (id, if id == 56 { 4 } else { i32::MAX })));
    setup.awake = Some(row(setup.level));
    assert_eq!(setup.derive(&[]).resistances.fire, 4);
}

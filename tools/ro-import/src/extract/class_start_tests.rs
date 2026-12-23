//! The formulas of `class_start.md` 1c against the captured characters whose inputs are known.

use super::{Factors, maximum_health, maximum_mana, stored_class};

/// COEFFICIENT rows of the client as its f32 values widened to f64. The snapshot holds their shortest
/// decimals (`0.0026`); the two give the same level-1 values (`the_shortest_decimals_give_the_same_values`).
const WARRIOR: Factors = Factors {
    health: 0.002_600_000_007_078_051_6,
    intelligence_mana: 0.0,
    stamina_mana: 0.003_000_000_026_077_032,
};
const ROGUE: Factors = Factors {
    health: 0.001_500_000_013_038_516,
    intelligence_mana: 0.0,
    stamina_mana: 0.003_000_000_026_077_032,
};
const PRIEST: Factors = Factors {
    health: 0.001_500_000_013_038_516,
    intelligence_mana: 0.001_500_000_013_038_516,
    stamina_mana: 0.0,
};
const MAGE: Factors = Factors {
    health: 0.001_000_000_047_497_451_3,
    intelligence_mana: 0.001_799_999_969_080_090_5,
    stamina_mana: 0.0,
};

/// A captured character: stats include item bonuses; HP and MP or SP as the server sent them.
struct Captured {
    name: &'static str,
    factors: Factors,
    level: i32,
    stamina: i32,
    intelligence: i32,
    item_health: i64,
    item_mana: i64,
    health: i64,
    mana: i64,
}

const fn captured(
    name: &'static str,
    factors: Factors,
    [level, stamina, intelligence]: [i32; 3],
    [item_health, item_mana, health, mana]: [i64; 4],
) -> Captured {
    Captured {
        name,
        factors,
        level,
        stamina,
        intelligence,
        item_health,
        item_mana,
        health,
        mana,
    }
}

/// The captured characters of 1c whose inputs are known: [level, STA, INT], [item HP, item MP, HP, MP
/// or SP]. The level-82 priest of 1c is not here: its item bonuses are not part of the documents in the
/// repository.
const CAPTURED: [Captured; 6] = [
    // class 106 and 206, level 1 (three actors): STA 70
    captured("warrior level 1", WARRIOR, [1, 70, 50], [0, 0, 41, 21]),
    // class 106, level 2: STA 70
    captured("warrior level 2", WARRIOR, [2, 70, 50], [0, 0, 48, 28]),
    // class 208, level 1: STA 55 (55..58 allowed)
    captured("rogue level 1", ROGUE, [1, 55, 55], [0, 0, 36, 16]),
    // class 108, level 63: STA 84 solved from HP and SP together
    captured("rogue level 63", ROGUE, [63, 84, 55], [0, 0, 1065, 1545]),
    // class 112, level 57, own stats sent: STA 60, INT 75 + 4 from items, weapon HP and MP 150 each
    captured(
        "priest level 57",
        PRIEST,
        [57, 60, 79],
        [150, 150, 816, 1964],
    ),
    // class 112, level 85 without equipment: STA 80, INT 162 (stat total 602)
    captured("priest level 85", PRIEST, [85, 80, 162], [0, 0, 1583, 5402]),
];

#[test]
fn the_formulas_reproduce_the_captured_characters() {
    for c in CAPTURED {
        assert_eq!(
            maximum_health(&c.factors, c.level, c.stamina).map(|v| v + c.item_health),
            Some(c.health),
            "{}",
            c.name
        );
        assert_eq!(
            maximum_mana(&c.factors, c.level, c.stamina, c.intelligence).map(|v| v + c.item_mana),
            Some(c.mana),
            "{}",
            c.name
        );
    }
}

#[test]
fn the_level_one_values_of_the_mapping_params() {
    // class_start.md 1c, "How sure": warrior 41/21, rogue 36/16, priest 38/62, mage 32/62
    for (factors, stamina, intelligence, hp, mp) in [
        (WARRIOR, 70, 50, 41, 21),
        (ROGUE, 55, 55, 36, 16),
        (PRIEST, 60, 75, 38, 62),
        (MAGE, 40, 75, 32, 62),
    ] {
        assert_eq!(maximum_health(&factors, 1, stamina), Some(hp));
        assert_eq!(maximum_mana(&factors, 1, stamina, intelligence), Some(mp));
    }
}

#[test]
fn the_shortest_decimals_give_the_same_values() {
    // dump_ram_COEFFICIENT.jsonl, classes 106, 108, 112, 110
    let shortest = |health, intelligence_mana, stamina_mana| Factors {
        health,
        intelligence_mana,
        stamina_mana,
    };
    for (widened, short, stamina, intelligence) in [
        (WARRIOR, shortest(0.0026, 0.0, 0.003), 70, 50),
        (ROGUE, shortest(0.0015, 0.0, 0.003), 55, 55),
        (PRIEST, shortest(0.0015, 0.0015, 0.0), 60, 75),
        (MAGE, shortest(0.001, 0.0018, 0.0), 40, 75),
    ] {
        assert_eq!(
            maximum_health(&widened, 1, stamina),
            maximum_health(&short, 1, stamina)
        );
        assert_eq!(
            maximum_mana(&widened, 1, stamina, intelligence),
            maximum_mana(&short, 1, stamina, intelligence)
        );
    }
}

#[test]
fn a_new_character_gets_the_class_of_its_nation_and_family() {
    let classes = |nation| [0, 1, 2, 3].map(|family| stored_class(nation, family));
    assert_eq!(classes(1), [Some(106), Some(108), Some(110), Some(112)]);
    assert_eq!(classes(2), [Some(206), Some(208), Some(210), Some(212)]);
    assert_eq!(stored_class(i64::MAX, 0), None);
}

#[test]
fn values_outside_the_i32_range_are_refused() {
    let huge = Factors {
        health: 1e30,
        intelligence_mana: 0.0,
        stamina_mana: 1e30,
    };
    assert_eq!(maximum_health(&huge, 1, 1), None);
    assert_eq!(maximum_mana(&huge, 1, 1, 1), None);
    assert_eq!(maximum_mana(&PRIEST, 1, 1, i32::MAX), None);
}

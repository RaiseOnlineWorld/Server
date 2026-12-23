//! The buff kinds that feed the stat calculation (Phase 4 Task 38c), each with the columns of its rows of
//! build 2026-12-04: the amounts, the inputs they reach, and what the ported bodies make of them.

use ro_content::MagicType4;
use ro_game::buff::fields::{field_inputs, write_monster_fields, write_player_fields};
use ro_game::buff::{
    AppliedAmounts, BuffType, CombatInputs, Unbuffed, amounts, columns, erase, has_effect,
    is_debuff, write,
};
use ro_game::combat::CombatFields;
use ro_game::combat::damage::{Terms, terms};
use ro_game::combat::stats::ClassCategory;
use ro_game::magic::MagicSettings;
use ro_game::magic::type3::magic_damage;
use ro_game::player::RecalcTerms;
use ro_game::random_stream::FRandomStream;
use ro_protocol::enums::UnitType;

use crate::skills::row;

/// `ClassCategory::Mage`: the first mage class.
const MAGE: u8 = 110;
/// The first warrior class.
const WARRIOR: u8 = 101;

fn applied(row: &MagicType4) -> AppliedAmounts {
    let set = columns(BuffType(row.buff_type)).expect("a kind of the table");
    amounts(set, row, Unbuffed { max_health: 4000 })
}

type Edit = fn(&mut MagicType4);
type Want = fn(&mut AppliedAmounts);

/// Skill, kind, its columns, whether it is a debuff, and the amounts.
const ROWS: [(i32, i32, Edit, bool, Want); 27] = [
    // Magic Boost, Manaflux, Conjure.
    (
        30_154_765,
        10,
        |r| r.magic_attack = 110,
        false,
        |a| a.magic_power = 10,
    ),
    (
        30_154_807,
        10,
        |r| {
            r.magic_attack = 130;
            r.defense_percent = 80;
        },
        false,
        |a| {
            a.magic_power = 30;
            a.defence_percent = -20;
        },
    ),
    (
        30_155_963,
        10,
        |r| r.magic_attack = 80,
        true,
        |a| a.magic_power = -20,
    ),
    // Napoleon Fish.
    (
        30_029_290,
        16,
        |r| r.experience_percent = 10,
        false,
        |a| a.gold_percent = 10,
    ),
    // Frenzy.
    (
        30_149_771,
        18,
        |r| {
            r.attack = 125;
            r.defense = -400;
            r.special_amount = 400;
        },
        false,
        |a| {
            a.capped_attack_percent = 25;
            a.attack_gain_cap = 400;
            a.defence = -400;
        },
    ),
    // Mega Attack Potion, Mega Defense Potion.
    (
        30_029_205,
        33,
        |r| r.attack = 110,
        false,
        |a| a.attack_percent = 10,
    ),
    (
        30_029_211,
        33,
        |r| r.defense = 50,
        false,
        |a| a.defence = 50,
    ),
    // Carp.
    (
        30_029_260,
        165,
        |r| r.maximum_health = 100,
        false,
        |a| a.max_health = 100,
    ),
    // Magic Weakness.
    (
        30_154_809,
        181,
        |r| {
            r.resistances.fire = 70;
            r.resistances.cold = 70;
            r.resistances.lightning = 70;
        },
        true,
        |a| a.resistance_percent = [-30, -30, -30, 0, 0, 0],
    ),
    // Beef Bourguignon, Skipjack, Magic Barrier.
    (
        30_029_284,
        213,
        |r| r.experience_percent = 10,
        false,
        |a| a.experience_percent = 10,
    ),
    (
        30_029_261,
        214,
        |r| r.maximum_mana = 250,
        false,
        |a| a.max_mana = 250,
    ),
    (30_024_814, 219, |_| {}, false, |a| a.block_magic = 1),
    // Rampage.
    (
        30_159_301,
        221,
        |r| {
            r.attack = 115;
            r.defense_percent = 80;
            r.resistances.fire = 25;
            r.resistances.cold = 25;
            r.resistances.lightning = 25;
            r.special_amount = 125;
        },
        false,
        |a| {
            a.attack_percent = 15;
            a.defence_percent = -20;
            a.resistance_percent = [-25, -25, -25, 0, 0, 0];
        },
    ),
    // Meat and Vegetable Stir Fry, Green Salad.
    (
        30_029_201,
        223,
        |r| r.special_amount = 15,
        false,
        |a| a.attack_against_monsters = 15,
    ),
    (
        30_029_202,
        224,
        |r| r.special_amount = 15,
        false,
        |a| a.defence_against_monsters = 15,
    ),
    // The weapon defence scrolls: dagger, sword, axe, club, spear, bow, claw, and all.
    (
        30_028_434,
        226,
        |r| r.special_amount = 5,
        false,
        |a| a.weapon_defence[0] = 5,
    ),
    (
        30_028_432,
        227,
        |r| r.special_amount = 5,
        false,
        |a| a.weapon_defence[1] = 5,
    ),
    (
        30_028_431,
        228,
        |r| r.special_amount = 5,
        false,
        |a| a.weapon_defence[2] = 5,
    ),
    (
        30_028_430,
        229,
        |r| r.special_amount = 5,
        false,
        |a| a.weapon_defence[3] = 5,
    ),
    (
        30_028_433,
        230,
        |r| r.special_amount = 5,
        false,
        |a| a.weapon_defence[4] = 5,
    ),
    (
        30_028_428,
        231,
        |r| r.special_amount = 5,
        false,
        |a| a.weapon_defence[5] = 5,
    ),
    (
        30_028_427,
        232,
        |r| r.special_amount = 5,
        false,
        |a| a.weapon_defence[6] = 5,
    ),
    // The staff scroll holds its number in `MagicAttack` ("by 5"), and so does the staff part of 234.
    (
        30_028_429,
        233,
        |r| r.magic_attack = 5,
        false,
        |a| a.staff_defence = 5,
    ),
    (
        30_028_425,
        234,
        |r| {
            r.magic_attack = 2;
            r.special_amount = 2;
        },
        false,
        |a| {
            a.weapon_defence = [2; 7];
            a.staff_defence = 2;
        },
    ),
    // Guacamole; an accessory's proc.
    (
        30_029_199,
        244,
        |r| r.magic_attack = 105,
        false,
        |a| a.magic_power = 5,
    ),
    (
        30_028_733,
        244,
        |r| r.attack = 110,
        false,
        |a| a.attack_percent = 10,
    ),
    // Fragility.
    (
        30_156_902,
        252,
        |r| r.special_amount = 50,
        true,
        |a| a.weapon_defence_reduction = 50,
    ),
];

/// Every row gives the numbers its text names, and what it wrote is taken back exactly.
#[test]
fn every_kind_writes_the_numbers_of_its_text() {
    for (magic, kind, edit, debuff, want) in ROWS {
        let r = row(magic, kind, 60, edit);
        let mut expected = AppliedAmounts::default();
        want(&mut expected);
        let got = applied(&r);
        assert_eq!(got, expected, "{magic}");
        assert!(!got.is_empty(), "{magic}: vacuum guard");
        assert_eq!(is_debuff(&r), debuff, "{magic}");
        assert!(has_effect(BuffType(kind)), "{magic}");
        let neutral = CombatInputs::new(RecalcTerms::neutral(true, 85));
        let mut inputs = neutral;
        write(&got, &mut inputs);
        // The gains of a kill and a box are no input of the calculation.
        if ![16, 213].contains(&kind) {
            assert_ne!(inputs, neutral, "{magic}: it reaches an input");
        }
        erase(&got, &mut inputs);
        assert_eq!(inputs, neutral, "{magic}");
    }
}

/// The staff scroll works now (its item is used up, K222), and its defence reaches the player's fields.
#[test]
fn the_staff_defence_scroll_has_an_effect_and_reaches_the_fields() {
    assert!(has_effect(BuffType::STAFF_DEFENCE_SCROLL));
    let scroll = applied(&row(30_028_429, 233, 1200, |r| r.magic_attack = 5));
    let mut p = player(WARRIOR);
    write_player_fields(&field_inputs(&scroll), &mut p);
    assert_eq!(p.staff_defence, 5);
    // The weapon-kind block, which has no staff column, is untouched.
    assert_eq!(p.weapon_defence.rows, [[0; 7]; 3]);
}

fn player(class: u8) -> CombatFields {
    CombatFields {
        class_id: class,
        hp: 5000,
        max_hp: 5000,
        total_hit: 1000,
        total_ac: 300,
        ..CombatFields::default()
    }
}

fn monster() -> CombatFields {
    CombatFields {
        unit_type: UnitType::UnitMonster,
        hp: 5000,
        max_hp: 5000,
        total_ac: 100,
        ..CombatFields::default()
    }
}

/// The attack term against a monster and against a player.
fn attack_terms(a: &CombatFields) -> (i32, i32) {
    let of = |t: &CombatFields| match terms(a, t).unwrap() {
        Terms::Computed { ap, .. } => ap,
        Terms::Fixed(damage) => panic!("a fixed damage {damage}"),
    };
    (of(&monster()), of(&player(WARRIOR)))
}

#[test]
fn attack_against_monsters_raises_the_hit_on_a_monster_alone() {
    let food = applied(&row(30_029_201, 223, 600, |r| r.special_amount = 15));
    let mut a = player(WARRIOR);
    let before = attack_terms(&a);
    write_player_fields(&field_inputs(&food), &mut a);
    let after = attack_terms(&a);
    assert_eq!(after.0, before.0 * 115 / 100);
    assert_eq!(after.1, before.1);
}

#[test]
fn lowered_resistances_follow_the_raised_ones() {
    let up = applied(&row(1, 8, 60, |r| r.resistances.fire = 40));
    let down = applied(&row(2, 181, 60, |r| {
        r.resistances.fire = 70;
        r.resistances.cold = 70;
        r.resistances.lightning = 70;
    }));
    let mut fields = player(WARRIOR);
    fields.resistances = [60, 50, 0, 80, 0, 0];
    write_player_fields(&field_inputs(&up.plus(&down)), &mut fields);
    assert_eq!(
        fields.resistances,
        [70, 35, 0, 80, 0, 0],
        "(60 + 40) x 70 %"
    );
}

#[test]
fn weapon_defences_go_into_the_skill_row_and_fragility_halves_a_monsters_own() {
    let scroll = applied(&row(1, 226, 60, |r| r.special_amount = 5));
    let mut p = player(WARRIOR);
    p.weapon_defence.rows[0] = [30; 7];
    write_player_fields(&field_inputs(&scroll), &mut p);
    assert_eq!(
        p.weapon_defence.rows,
        [[30; 7], [5, 0, 0, 0, 0, 0, 0], [0; 7]]
    );
    let fragility = applied(&row(2, 252, 5, |r| r.special_amount = 50));
    let mut m = monster();
    m.weapon_defence.rows[0] = [31; 7];
    write_monster_fields(&field_inputs(&fragility), &mut m);
    assert_eq!(m.weapon_defence.rows[0], [15; 7]);
    // A player's own row is the recalc's.
    let mut inputs = CombatInputs::new(RecalcTerms::neutral(true, 85));
    write(&fragility, &mut inputs);
    assert_eq!(inputs.recalc.weapon_kind_reduction_percent, 50);
}

/// F9 by hand: CHA 205 doubles 1000; x 110 %; 485 x 2200 / 510 = 2092; the spread; less the power 110.
#[test]
fn magic_attack_enters_the_magic_damage() {
    let guess = MagicSettings::from_mechanics(&crate::common::content().mechanics).magic_damage;
    let mut mage = player(MAGE);
    assert_eq!(mage.category(), ClassCategory::Mage, "vacuum guard");
    mage.base.charisma = 205;
    let boost = applied(&row(30_154_765, 10, 30, |r| r.magic_attack = 110));
    write_player_fields(&field_inputs(&boost), &mut mage);
    let mut stream = FRandomStream::with_seed(5);
    let mut same = stream;
    let roll = same.rand_range(-1046, 0);
    let spread = (roll as f32 * 0.1 + -2092.0_f32 * 0.85).trunc() as i32;
    let damage = magic_damage(&mage, &monster(), -1000, 0, &mut stream, &guess).unwrap();
    assert_eq!(damage, spread - 110);
}

#[test]
fn the_magic_barrier_stops_magic_damage() {
    let guess = MagicSettings::from_mechanics(&crate::common::content().mechanics).magic_damage;
    let barrier = applied(&row(30_024_814, 219, 10, |_| {}));
    let hit = |target: &CombatFields| {
        let mut stream = FRandomStream::with_seed(5);
        magic_damage(&player(MAGE), target, -1000, 1, &mut stream, &guess).unwrap()
    };
    let mut target = player(WARRIOR);
    assert!(hit(&target) < 0, "vacuum guard");
    write_player_fields(&field_inputs(&barrier), &mut target);
    assert_eq!(hit(&target), 0);
}

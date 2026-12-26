//! The buff kinds that feed the stat calculation (Phase 4 Task 38c), each with the columns of its rows of
//! build 2026-12-04: the amounts, the inputs they reach, and what the ported bodies make of them.

use ro_content::{
    BonusLimitTable, ItemDef, MagicType4, PlayerClass, Race, RuneScoreTable, SetBonusTable,
};
use ro_game::buff::fields::{field_inputs, write_monster_fields, write_player_fields};
use ro_game::buff::{
    AppliedAmounts, BuffType, CombatInputs, Unbuffed, amounts, columns, erase, has_effect,
    is_debuff, write,
};
use ro_game::combat::CombatFields;
use ro_game::combat::damage::{Terms, terms};
use ro_game::combat::stats::ClassCategory;
use ro_game::combat::stats::ExternalBonuses;
use ro_game::item::ItemInstance;
use ro_game::magic::MagicSettings;
use ro_game::magic::type3::magic_damage;
use ro_game::player::stats::{DerivedStats, RecalcInput, WornItem, recalc};
use ro_game::player::{RecalcTerms, RuneSlot, Stats};
use ro_game::random_stream::FRandomStream;
use ro_protocol::enums::{ERuinLimitedSlotType, ERuinType, PlayerResHpType, UnitType};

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

/// One food or scroll of each profession kind with the column of its row (build 2026-12-04) and the percent
/// of its text: skill, kind, its column, the percent.
const PROFESSION_ROWS: [(i32, i32, Edit, i32); 20] = [
    // Fish Soup, Carrot Soup.
    (30_029_304, 182, |r| r.experience_percent = 115, 15),
    (30_029_248, 183, |r| r.attack_speed_percent = 120, 20),
    // Bacon Wrapped Asparagus, Omelette.
    (30_029_287, 185, |r| r.experience_percent = 115, 15),
    (30_029_252, 186, |r| r.attack_speed_percent = 120, 20),
    // Filet Mignon, Tomato Soup.
    (30_029_280, 188, |r| r.experience_percent = 115, 15),
    (30_029_249, 189, |r| r.attack_speed_percent = 120, 20),
    // Cream of Asparagus Soup, Delicious Salmon Steak.
    (30_029_281, 191, |r| r.experience_percent = 115, 15),
    (30_030_849, 192, |r| r.attack_speed_percent = 140, 40),
    // Puffer, Blue Marlin, Swordfish.
    (30_029_255, 194, |r| r.experience_percent = 150, 50),
    (30_029_254, 195, |r| r.attack_speed_percent = 150, 50),
    (30_029_253, 196, |r| r.hit_rate = 150, 50),
    // Delicious Corn Soup, Baked Bonito.
    (30_030_848, 197, |r| r.experience_percent = 125, 25),
    (30_029_309, 198, |r| r.attack_speed_percent = 120, 20),
    // Roast Chicken, Asparagus with Poached Egg.
    (30_029_299, 200, |r| r.experience_percent = 115, 15),
    (30_029_311, 201, |r| r.attack_speed_percent = 120, 20),
    // Cream of Mushroom Soup, Grilled Perch.
    (30_029_306, 203, |r| r.experience_percent = 115, 15),
    (30_029_310, 204, |r| r.attack_speed_percent = 120, 20),
    // Zucchini with Sauce.
    (30_029_285, 206, |r| r.attack_speed_percent = 130, 30),
    // Stuffed Eggplant, Crafting Speed Potion.
    (30_029_200, 209, |r| r.experience_percent = 115, 15),
    (30_029_274, 225, |r| r.attack_speed_percent = 110, 10),
];

/// Every profession kind writes the percent of its text and nothing else, is the player's own buff, does
/// something (its item is used, K222) and reaches no input of the stat calculation.
#[test]
fn every_profession_kind_writes_the_percent_of_its_text() {
    for (magic, kind, edit, percent) in PROFESSION_ROWS {
        let r = row(magic, kind, 600, edit);
        let got = applied(&r);
        let expected = AppliedAmounts {
            profession_percent: percent,
            ..AppliedAmounts::default()
        };
        assert_eq!(got, expected, "{magic}");
        assert!(!is_debuff(&r), "{magic}");
        assert!(has_effect(BuffType(kind)), "{magic}");
        let neutral = CombatInputs::new(RecalcTerms::neutral(true, 85));
        let mut inputs = neutral;
        write(&got, &mut inputs);
        assert_eq!(inputs, neutral, "{magic}: no input of the calculation");
        // Vacuum guard: the neutral row writes nothing.
        assert!(
            applied(&row(magic, kind, 600, |_| {})).is_empty(),
            "{magic}"
        );
    }
}

/// K269 (1): the three `Gathering Speed Scroll`s take the percent of their texts (their column names the bonus
/// itself); a food of the same kind keeps its column less 100 (`Zucchini with Sauce` 130, "by 30%").
#[test]
fn the_gathering_speed_scrolls_follow_their_texts() {
    for (magic, column, percent) in [
        (30_029_206, 100, 100),
        (30_029_207, 200, 200),
        (30_029_208, 400, 400),
        (30_029_285, 130, 30),
    ] {
        let r = row(magic, 206, 7200, |r| r.attack_speed_percent = column);
        assert_eq!(applied(&r).profession_percent, percent, "{magic}");
        assert!(!ro_game::buff::profession::adds_nothing(&r), "{magic}");
    }
}

/// A speed kind reads `AttackSpeed` only: the experience column of the same row does nothing, and the other
/// way round (`Omelette` holds `ExpPct` 100 beside its speed, `Sauteed Mussels` 0).
#[test]
fn a_profession_kind_reads_only_its_own_column() {
    let speed = row(30_029_198, 195, 1200, |r| {
        r.attack_speed_percent = 150;
        r.experience_percent = 0;
        r.hit_rate = 180;
    });
    assert_eq!(applied(&speed).profession_percent, 50);
    let experience = row(30_029_197, 194, 1200, |r| {
        r.experience_percent = 150;
        r.attack_speed_percent = 300;
    });
    assert_eq!(applied(&experience).profession_percent, 50);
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

// covers-skill: buff-223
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

// covers-skill: buff-181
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

// covers-skill: buff-226 buff-252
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
// covers-skill: buff-10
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

// covers-skill: buff-219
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

/// The recalc of a level-82 Paladin wearing `cap` as `instance` in slot 1, with `terms`; every bonus limit at its
/// highest, so a rune line is not cut.
fn derive_wearing(cap: &ItemDef, instance: &ItemInstance, terms: &RecalcTerms) -> DerivedStats {
    let coefficient = crate::common::coefficient(PlayerClass::Paladin, 0.0015, 0.0015, 0.0);
    let limits = BonusLimitTable::new((38..=56).map(|id| (id, i32::MAX)));
    let worn = [WornItem {
        slot: 1,
        instance,
        def: cap,
    }];
    recalc(&RecalcInput {
        class: PlayerClass::Paladin,
        coefficient: &coefficient,
        shield_defense_rate: 100,
        bonus_limits: &limits,
        set_bonuses: &SetBonusTable::default(),
        rune_scores: &RuneScoreTable::default(),
        external: &ExternalBonuses::default(),
        now_unix_s: 1_765_000_000,
        level: 82,
        race: Race::OrcPriestMale,
        stats: Stats {
            strength: 255,
            stamina: 152,
            dexterity: 55,
            intelligence: 75,
            charisma: 50,
        },
        posture: PlayerResHpType::PlayerUserStanding,
        worn: &worn,
        terms,
        awake: None,
    })
    .unwrap()
}

/// RE8-13 as corrected: the number 10 names two different things. A rune of type 10 is
/// `ERuinType::Flameresistance` (`AddItemBonusByType` `0x1457BD490` takes a rune type, `fad` 1.3): fire
/// resistance. A buff of type 10 is magic attack (`docs/data/tables/magic_type_4.md` 4.2, `Magic Boost`).
/// Neither takes the other's way, whatever other columns its row holds.
// covers-skill: buff-10
#[test]
fn a_fire_rune_and_a_magic_attack_buff_are_not_mixed_up() {
    assert_eq!(ERuinType::try_from(10_u8), Ok(ERuinType::Flameresistance));
    // The buff: a type-10 row that also holds a fire-resistance column gives magic power alone.
    let boost = applied(&row(30_154_765, 10, 30, |r| {
        r.magic_attack = 110;
        r.resistances.fire = 40;
    }));
    assert_eq!(
        boost,
        AppliedAmounts {
            magic_power: 10,
            ..AppliedAmounts::default()
        }
    );
    let mut mage = player(MAGE);
    mage.resistances = [60, 50, 0, 80, 0, 0];
    let before = mage.clone();
    write_player_fields(&field_inputs(&boost), &mut mage);
    assert_eq!(
        mage.resistances, before.resistances,
        "a magic attack buff adds no fire resistance"
    );
    assert_ne!(
        mage.magic_power, before.magic_power,
        "vacuum guard: the buff did something"
    );

    // The rune: fire resistance in the recalc, and the buff's inputs leave it as it is.
    let cap = crate::item_rows::armour(1, 7, 0);
    let bare = crate::item_rows::instance(1, &cap, 100);
    let mut fire = bare;
    fire.runes[0] = RuneSlot {
        is_open: true,
        kind: ERuinType::Flameresistance,
        value: 11,
        limited: ERuinLimitedSlotType::None,
        ..RuneSlot::default()
    };
    let mut inputs = CombatInputs::new(RecalcTerms::neutral(true, 85));
    let neutral = inputs.recalc;
    write(&boost, &mut inputs);
    let without = derive_wearing(&cap, &bare, &neutral);
    let with_rune = derive_wearing(&cap, &fire, &neutral);
    assert_eq!(
        with_rune.resistances.fire,
        without.resistances.fire + 11,
        "a rune of type 10 is fire resistance"
    );
    // It changes nothing but the fire resistance: no magic, no other resistance.
    assert_eq!(
        DerivedStats {
            resistances: without.resistances,
            ..with_rune
        },
        without
    );
    let with_both = derive_wearing(&cap, &fire, &inputs.recalc);
    assert_eq!(
        with_both.resistances, with_rune.resistances,
        "the buff of type 10 adds no resistance in the recalc"
    );
}

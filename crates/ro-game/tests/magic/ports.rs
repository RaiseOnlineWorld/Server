//! The ports of the client's bodies against the specifications' worked examples (K141 porting rule
//! 8): the skill legs of `GetDamage` (`fsd` §6.2, §6.3, §6.5; `fad` §2.7), `FlySkillConsume`
//! (`fsd` §10) and `isInAttackRange` (`fsd` §9).

use std::time::Instant;

use ro_content::{MagicDef, MagicEffect, MagicTable, RawSuccessRate};
use ro_game::combat::stats::{CombatFields, WornItem, WornRow};
use ro_game::combat::{CombatSettings, HitBand};
use ro_game::magic::costs::{ReleaseInputs, release_costs};
use ro_game::magic::reach::in_attack_range;
use ro_game::magic::type1::{hit, skill_rows};
use ro_game::random_stream::{FRandomStream, UnitStreams};
use ro_protocol::enums::UnitType;
use ro_util::ItemId;

use crate::rows::{self, ARROW_ITEM, SPEAR_ITEM};

/// The settings of the seeded mechanic rows.
pub fn combat() -> CombatSettings {
    CombatSettings::from_mechanics(&crate::common::content().mechanics)
}

/// A player of `class` with `total_hit` and `total_ac`, rates 52.3, neutral percents.
pub fn player(class: u8, total_hit: i32, total_ac: i32) -> CombatFields {
    CombatFields {
        unit_type: UnitType::UnitPlayer,
        class_id: class,
        level: 82,
        hp: 4154,
        max_hp: 4154,
        mana: 3336,
        max_mana: 3336,
        total_hit,
        total_ac,
        hit_rate: 52.3,
        evasion_rate: 52.3,
        ..CombatFields::default()
    }
}

/// A monster with `total_ac`, `m_sACPercent` 100, rates 52.3.
pub fn monster(total_ac: i32) -> CombatFields {
    CombatFields {
        unit_type: UnitType::UnitMonster,
        level: 60,
        hp: 16480,
        max_hp: 16480,
        total_ac,
        hit_rate: 52.3,
        evasion_rate: 52.3,
        ..CombatFields::default()
    }
}

/// A table that holds `skill` (its rows by id, as the loader's).
fn table(skill: (ro_content::MagicBase, Vec<MagicEffect>)) -> (MagicTable, MagicDef) {
    let id = skill.0.magic_id;
    let content = crate::common::content_builder(crate::common::dorion())
        .magic_def(skill.0, skill.1)
        .build()
        .unwrap();
    let def = content.magic.get(id).unwrap().clone();
    (content.magic, def)
}

/// The damage of `skill` from `a` on `t` for every seed in `0..n` that lands, and the bands.
fn sweep(
    skill: (ro_content::MagicBase, Vec<MagicEffect>),
    a: &CombatFields,
    t: &CombatFields,
    n: u32,
) -> Vec<(i32, Option<HitBand>)> {
    let (table, def) = table(skill);
    let rows = skill_rows(&def, &table);
    let settings = combat();
    (0..n)
        .map(|seed| {
            let mut streams = UnitStreams::seeded(seed);
            let out = hit(a, t, &rows, &mut streams, &settings, Instant::now()).unwrap();
            (out.damage, out.band)
        })
        .collect()
}

/// The landed damages of a sweep: their least, their largest, and all of them.
fn landed(results: &[(i32, Option<HitBand>)]) -> (i32, i32, Vec<i32>) {
    let hits: Vec<i32> = results
        .iter()
        .filter(|(_, band)| band.is_some_and(HitBand::lands))
        .map(|(d, _)| *d)
        .collect();
    assert!(hits.len() > 100, "vacuum guard: {} landed hits", hits.len());
    (
        *hits.iter().min().unwrap(),
        *hits.iter().max().unwrap(),
        hits,
    )
}

/// `fsd` §6.5 examples 1–3 and `fad` §2.7's skill vector.
#[test]
fn type1_leg_matches_the_worked_examples() {
    // 1. Superior Impact, attacker 511, a monster with ac 30: hitB 378 → 1096 … 1162.
    let (lo, hi, _) = landed(&sweep(
        rows::superior_impact(),
        &player(112, 511, 0),
        &monster(30),
        3000,
    ));
    assert_eq!((lo, hi), (1096, 1162));
    // The skill vector: attacker 1332, a monster with ac 50: hitB 918 → 2662 … 2822.
    let (lo, hi, _) = landed(&sweep(
        rows::superior_impact(),
        &player(112, 1332, 0),
        &monster(50),
        3000,
    ));
    assert_eq!((lo, hi), (2662, 2822));
    // 2. Against a warrior-line player (class 106) of ac 30: sHitForWarriors 300 → 1134 … 1202
    // before steps B–J; step D halves it toward zero: 567 … 601.
    let (lo, hi, _) = landed(&sweep(
        rows::superior_impact(),
        &player(112, 511, 0),
        &player(106, 0, 30),
        3000,
    ));
    assert_eq!((lo, hi), (567, 601));
    // 3. Toxic Dagger, a rogue-line attacker (108) with m_sTotalHit 600, variant 2: 144 … 151,
    // independent of the target's defence.
    for ac in [0, 30, 300] {
        let (lo, hi, _) = landed(&sweep(
            rows::toxic_dagger(),
            &player(108, 600, 0),
            &monster(ac),
            3000,
        ));
        assert_eq!((lo, hi), (144, 151), "ac {ac}");
    }
}

/// The spread of example 1 for fixed seeds: the fixed hit roll `RandRange(0, 100)`, then
/// `r = RandRange(0, 219)` and `trunc(r × 0.3f + 1096 + 0.99f)`.
#[test]
fn type1_leg_with_fixed_seeds_follows_the_draw_order() {
    let (table, def) = table(rows::superior_impact());
    let rows = skill_rows(&def, &table);
    for seed in [0_u32, 1, 0x1234_5678, 0xDEAD_BEEF] {
        let mut streams = UnitStreams::seeded(seed);
        let mut probe = streams.a;
        let out = hit(
            &player(112, 511, 0),
            &monster(30),
            &rows,
            &mut streams,
            &combat(),
            Instant::now(),
        )
        .unwrap();
        let _roll = probe.rand_range(0, 100);
        let r = probe.rand_range(0, 219);
        let expected =
            (r as f32 * f32::from_bits(0x3E99_999A) + 1096.0 + f32::from_bits(0x3F7D_70A4)).trunc()
                as i32;
        assert_eq!(out.damage, expected, "seed {seed:#x}");
        assert_eq!(streams.a, probe, "two draws, in this order");
    }
}

/// `fsd` §6.2: against a monster the row's `hit` (290), never a class column (300).
#[test]
fn type1_against_a_monster_uses_the_hit_column() {
    let (lo, hi, _) = landed(&sweep(
        rows::superior_impact(),
        &player(112, 511, 0),
        &monster(30),
        2000,
    ));
    // With the 300 column the range would be 1134 … 1202.
    assert_eq!((lo, hi), (1096, 1162));
}

/// `fsd` §6.2: a priest-line target with base STR at most 150 takes `sHitForPriests`, else
/// `sHitForPriestAttacker`.
#[test]
fn priest_target_column_depends_on_base_strength() {
    let (mut base, mut effects) = rows::superior_impact();
    base.magic_id = ro_content::MagicId(rows::SUPERIOR_IMPACT);
    if let Some(MagicEffect::Melee(row)) = effects.first_mut() {
        row.hit_against.priests = 300;
        row.hit_against_attacker_priests = 200;
    }
    let mut priest = player(112, 0, 30);
    priest.base.strength = 150;
    let (lo, hi, _) = landed(&sweep(
        (base.clone(), effects.clone()),
        &player(112, 511, 0),
        &priest,
        2000,
    ));
    assert_eq!((lo, hi), (567, 601), "STR 150: the 300 column");
    priest.base.strength = 151;
    let (lo, hi, _) = landed(&sweep((base, effects), &player(112, 511, 0), &priest, 2000));
    // 200 % of 378 = 756, spread 0 … 151: 756 … 802, halved 378 … 401.
    assert_eq!((lo, hi), (378, 401), "STR 151: the attacker column");
}

/// `fsd` §6.2: a row whose `Type` is not 0 misses only when `Hitrate < RandRange(0, 100)`, so
/// `Hitrate` 100 never misses.
#[test]
fn fixed_roll_with_hitrate_100_never_misses() {
    let results = sweep(
        rows::superior_impact(),
        &player(112, 511, 0),
        &monster(30),
        5000,
    );
    assert_eq!(results.len(), 5000);
    assert!(
        results
            .iter()
            .all(|(d, band)| *d >= 1096 && band.is_some_and(HitBand::lands))
    );
    // Vacuum guard: with Hitrate 50 about half miss.
    let (base, mut effects) = rows::superior_impact();
    if let Some(MagicEffect::Melee(row)) = effects.first_mut() {
        row.hit_rate = 50;
    }
    let results = sweep((base, effects), &player(112, 511, 0), &monster(30), 5000);
    let misses = results.iter().filter(|(d, _)| *d == 0).count();
    assert!((2000..3000).contains(&misses), "{misses} misses");
}

/// `fsd` §6.5 examples 4 and 5: `Rapid Arrow` on a monster (column `sAddDamageKurians` 100, hitB 444)
/// 267 … 293; against a rogue-line player (125) 333 … 367, halved 166 … 183; `Arrow Shower` (273)
/// 728 … 800.
#[test]
fn type2_leg_matches_the_worked_examples() {
    let archer = player(108, 600, 0);
    let (lo, hi, _) = landed(&sweep(rows::rapid_arrow(), &archer, &monster(30), 4000));
    assert_eq!((lo, hi), (267, 293));
    let (lo, hi, _) = landed(&sweep(
        rows::rapid_arrow(),
        &archer,
        &player(108, 0, 30),
        4000,
    ));
    assert_eq!((lo, hi), (166, 183));
    let (lo, hi, _) = landed(&sweep(rows::arrow_shower(), &archer, &monster(30), 4000));
    assert_eq!((lo, hi), (728, 800));
}

/// `fsd` §5.2, §6.3: the six arrow-area skills (`Type1` 3) take the type-2 leg with their type-2
/// row; another type-3 skill gains nothing from the legs.
// covers-skill: arrow-area
#[test]
fn arrow_area_skills_use_the_type2_leg() {
    let archer = player(108, 600, 0);
    let (lo, _, _) = landed(&sweep(rows::arrow_shower(), &archer, &monster(30), 2000));
    assert!(lo >= 728);
    let (mut base, effects) = rows::arrow_shower();
    base.magic_id = ro_content::MagicId(30_000_001);
    let effects: Vec<MagicEffect> = effects
        .into_iter()
        .map(|e| match e {
            MagicEffect::Vital(mut r) => {
                r.magic_id = ro_content::MagicId(30_000_001);
                MagicEffect::Vital(r)
            }
            MagicEffect::Arrow(mut r) => {
                r.magic_id = ro_content::MagicId(30_000_001);
                MagicEffect::Arrow(r)
            }
            other => other,
        })
        .collect();
    let results = sweep((base, effects), &archer, &monster(30), 500);
    assert!(
        results.iter().all(|(d, _)| *d == 0),
        "not one of the six: no leg"
    );
}

/// `fsd` §6.3: a landed arrow draws the critical roll `RandRange(1, 100)` and the spread even with a
/// critical chance of 0 (the compiled `0x14C48DEF4`).
#[test]
fn arrow_leg_takes_two_draws_even_without_a_critical_chance() {
    let (base, mut effects) = rows::rapid_arrow();
    if let Some(MagicEffect::Arrow(row)) = effects.first_mut() {
        row.hit_type = 1; // the fixed roll: one draw of its own
    }
    let (table, def) = table((base, effects));
    let rows = skill_rows(&def, &table);
    let start = FRandomStream::with_seed(7);
    let mut streams = UnitStreams::seeded(0);
    streams.a = start;
    let out = hit(
        &player(108, 600, 0),
        &monster(30),
        &rows,
        &mut streams,
        &combat(),
        Instant::now(),
    )
    .unwrap();
    assert!(out.band.is_some_and(HitBand::lands));
    let mut probe = start;
    probe.step();
    probe.step();
    probe.step();
    assert_eq!(
        streams.a, probe,
        "the hit roll, the critical roll and the spread"
    );
}

/// `fsd` §10: `Rapid Arrow` 1 × 391010000, 7 MP, no cooldown; `Tripple Shot` 3 arrows, 35 MP;
/// `Spectral Spear` 1 × 370008000, 150 MP, 60 s; the captured MP costs equal `Msp`.
#[test]
fn release_costs_follow_the_client() {
    let on = ReleaseInputs {
        cooldown_stamp_on: true,
        instant_cast: false,
    };
    let costs = |s: (ro_content::MagicBase, Vec<MagicEffect>)| {
        let (table, def) = table(s);
        release_costs(&def.base, table.type2_row_of(def.base.magic_id), on)
    };
    let c = costs(rows::rapid_arrow());
    assert_eq!(
        (c.item, c.mana, c.cooldown),
        (Some((ItemId(ARROW_ITEM), 1)), 7, None)
    );
    let c = costs(rows::tripple_shot());
    assert_eq!((c.item, c.mana), (Some((ItemId(ARROW_ITEM), 3)), 35));
    let c = costs(rows::spectral_spear());
    assert_eq!(c.item, Some((ItemId(SPEAR_ITEM), 1)));
    assert_eq!(c.mana, 150);
    assert_eq!(c.cooldown, Some(std::time::Duration::from_secs(60)));
    // The captured MP costs (official-session-mining.md §3): Sprint −2, Superior Impact −280,
    // Chosen −480, Healing Spring −90.
    for (skill, mp) in [
        (rows::sprint(), 2),
        (rows::superior_impact(), 280),
        (rows::chosen(), 480),
        (rows::healing_spring(), 90),
    ] {
        assert_eq!(costs(skill).mana, mp);
    }
    // The tunable off, or an instant caster: no cooldown.
    let (table, def) = table(rows::spectral_spear());
    let row = table.type2_row_of(def.base.magic_id);
    let off = release_costs(
        &def.base,
        row,
        ReleaseInputs {
            cooldown_stamp_on: false,
            instant_cast: false,
        },
    );
    assert_eq!(off.cooldown, None);
    let instant = release_costs(
        &def.base,
        row,
        ReleaseInputs {
            cooldown_stamp_on: true,
            instant_cast: true,
        },
    );
    assert_eq!(instant.cooldown, None);
}

/// A player of class 112 wearing a weapon of `range` in slot 6.
fn armed(range: i32) -> CombatFields {
    let mut f = player(112, 511, 0);
    f.equipment.right = WornItem {
        item_num: 974_190_236,
        duration: 1000,
        row: WornRow {
            num: 974_190_236,
            kind: 42,
            damage: 88,
            delay: 149,
            range,
            duration: 12_000,
            bonus: [0; 9],
        },
        drains: Default::default(),
    };
    f
}

/// `fsd` §9: `Holy Shock II` 35 m; `Healing Spring` 35 m; `Chosen` 300010 m; `Superior Impact`
/// 2 × weapon + 10; an area skill unmeasured; an arrow `AddRange + weapon + 50`.
#[test]
fn reach_follows_the_client_gate_per_type() {
    let def = |s: (ro_content::MagicBase, Vec<MagicEffect>)| table(s).1;
    let unarmed = player(112, 511, 0);
    let holy = def(rows::holy_shock_ii());
    assert!(in_attack_range(&unarmed, &holy.base, None, 35.0, 1.0));
    assert!(!in_attack_range(&unarmed, &holy.base, None, 35.01, 1.0));
    let spring = def(rows::healing_spring());
    assert!(in_attack_range(&unarmed, &spring.base, None, 35.0, 1.0));
    assert!(!in_attack_range(&unarmed, &spring.base, None, 35.5, 1.0));
    let chosen = def(rows::chosen());
    assert!(in_attack_range(
        &unarmed,
        &chosen.base,
        None,
        300_010.0,
        1.0
    ));
    let impact = def(rows::superior_impact());
    assert!(in_attack_range(&armed(5), &impact.base, None, 20.0, 1.0));
    assert!(!in_attack_range(&armed(5), &impact.base, None, 20.5, 1.0));
    assert!(in_attack_range(&unarmed, &impact.base, None, 10.0, 1.0));
    assert!(!in_attack_range(&unarmed, &impact.base, None, 10.5, 1.0));
    // The landing factor widens the bound: 2 × 35 m.
    assert!(in_attack_range(&unarmed, &holy.base, None, 70.0, 2.0));
    // An area skill (Moral 10) is not measured.
    let shower = def(rows::arrow_shower());
    assert!(in_attack_range(&unarmed, &shower.base, None, 1.0e6, 1.0));
    // An arrow: AddRange 100 + weapon 5 + 50.
    let (table, rapid) = table(rows::rapid_arrow());
    let row = table.type2_row_of(rapid.base.magic_id);
    assert!(in_attack_range(&armed(5), &rapid.base, row, 155.0, 1.0));
    assert!(!in_attack_range(&armed(5), &rapid.base, row, 155.5, 1.0));
    assert!(
        !in_attack_range(&armed(5), &rapid.base, None, 1.0, 1.0),
        "no row: false"
    );
    // A monster caster is never measured.
    assert!(in_attack_range(&monster(0), &holy.base, None, 1.0e6, 1.0));
}

/// `fsd` §5.2: `SuccessRate` is read by no formula: the damage of the same seed is the same with
/// any value.
#[test]
fn success_rate_is_read_by_no_formula() {
    let (mut base, effects) = rows::superior_impact();
    let reference = sweep(
        (base.clone(), effects.clone()),
        &player(112, 511, 0),
        &monster(30),
        300,
    );
    for rate in [0, 1, 50, 99] {
        base.success_rate = RawSuccessRate(rate);
        let other = sweep(
            (base.clone(), effects.clone()),
            &player(112, 511, 0),
            &monster(30),
            300,
        );
        assert_eq!(other, reference, "SuccessRate {rate}");
    }
}

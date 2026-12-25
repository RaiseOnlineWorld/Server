//! K318 group 2, the combat buffs and debuffs that move a stat: `Frenzy`, `Rampage`, the resistance curses,
//! the magic attack foods and potions, and the shorter debuffs of `De Buff Reduce`; each with the columns of
//! its row of build 2026-12-04 (`dump_ram_MAGIC_TYPE4.jsonl`), on the warrior of [`crate::consumables`].
//!
//! The kinds that act where their holder acts (blind, silence, the immunity and the reflection of
//! debuffs, the reflecting shields, `Fresh Mind`, `Resilient`, `Missing Recovery`, the MP regeneration, the
//! teleport block) are proven by `magic::debuffs`, `magic_types::mage_priest`, `magic_types::class_buffs`
//! and `magic_types::teleports`.

use std::time::Duration;

use ro_content::MagicId;
use ro_game::buff::{AppliedAmounts, Buff, BuffType};
use ro_game::effect::Effect;
use ro_game::unit::UnitRef;

use crate::consumables::Eater;
use crate::skills::row;

/// `Fire Resistance Potion` (30075625, kind 8, `FireR` 40, 300 s): a resistance the curses can lower.
const FIRE_POTION: i32 = 30_075_625;

fn fire_potion() -> ro_content::MagicType4 {
    row(FIRE_POTION, 8, 300, |r| r.resistances.fire = 40)
}

/// `Frenzy` (30149771): `Attack` 125, `AC` -400, `SpecialAmount` 400, 20 s: "Increases physical attack power
/// by 25% (Max 400AP) but decreases physical defense by 400".
// covers-skill: buff-18
#[test]
fn frenzy_raises_the_attack_by_a_quarter_up_to_400_and_takes_400_defence() {
    let frenzy = row(30_149_771, 18, 20, |r| {
        r.attack = 125;
        r.defense = -400;
        r.special_amount = 400;
    });
    let mut e = Eater::new(&[frenzy]);
    e.wear_vest();
    let (hit, ac) = (e.player().derived.total_hit, e.player().derived.total_ac);
    assert!(hit * 25 / 100 > 0, "vacuum guard: attack {hit}");
    assert!(ac > 400, "vacuum guard: defence {ac}");
    e.eat(30_149_771, 18);
    assert_eq!(
        e.player().derived.total_hit,
        hit + (hit * 25 / 100).min(400)
    );
    assert_eq!(e.player().derived.total_ac, ac - 400);
}

/// `Rampage` (30159301): `Attack` 115, `ACPct` 80, `FireR`/`ColdR`/`LightningR` 25, `SpecialAmount` 125, 20
/// s: "boosting attack by 15% but weakening defenses %20 and resistances by 25%". The attack is 115 %, the
/// recalc's defence percent 80 and the defence lower, the fire resistance of a potion 75 %. The critical damage
/// it takes (`SpecialAmount` 125) is not asserted: no critical hit of a target is scaled (`buff::kinds`).
// covers-skill: buff-221
#[test]
fn rampage_raises_the_attack_and_lowers_defence_and_resistances() {
    let rampage = row(30_159_301, 221, 20, |r| {
        r.attack = 115;
        r.defense_percent = 80;
        r.resistances.fire = 25;
        r.resistances.cold = 25;
        r.resistances.lightning = 25;
        r.special_amount = 125;
    });
    let mut e = Eater::new(&[rampage, fire_potion()]);
    e.wear_vest();
    e.eat(FIRE_POTION, 8);
    let (hit, ac) = (e.player().derived.total_hit, e.player().derived.total_ac);
    let fire = e.fields().resistances[0];
    assert!(hit >= 10 && fire >= 40, "vacuum guard: {hit}, {fire}");
    e.eat(30_159_301, 221);
    assert_eq!(e.player().derived.total_hit, hit * 115 / 100);
    assert_eq!(
        e.player().buffed_terms(&e.w.content).ac_percent,
        80,
        "the recalc's defence percent"
    );
    assert!(e.player().derived.total_ac < ac, "{ac}");
    assert_eq!(e.fields().resistances[0], fire * 75 / 100);
}

/// `Magic Weakness` (30154809, 70) and `Misfortune` (30156965, 50): "Decreases the target's magical
/// resistances ... by 30%" (by 50 %): fire, cold and lightning at 70 % (50 %) of what the holder has, here
/// a fire potion's 40 among it; the other three stay. The texts limit the decrease to "the resistance bonus
/// from items and buffs only": the engine scales the whole resistance
/// (`kinds::lowered_resistances_follow_the_raised_ones`), which this test keeps; the text's narrower reading
/// is an open question of the contract.
// covers-skill: buff-181
#[test]
fn a_resistance_curse_lowers_fire_cold_and_lightning_by_its_percent() {
    for (magic, column) in [(30_154_809, 70), (30_156_965, 50)] {
        let curse = row(magic, 181, 90, |r| {
            r.resistances.fire = column;
            r.resistances.cold = column;
            r.resistances.lightning = column;
        });
        let mut e = Eater::new(&[curse, fire_potion()]);
        let bare = e.fields().resistances;
        e.eat(FIRE_POTION, 8);
        let before = e.fields().resistances;
        assert_eq!(before[0], bare[0] + 40, "{magic}: vacuum guard");
        e.land(&curse);
        assert!(
            e.player()
                .unit
                .buffs
                .get(BuffType(181))
                .is_some_and(|b| b.debuff),
            "{magic}: a debuff"
        );
        let after = e.fields().resistances;
        let mut expected = before;
        for resistance in &mut expected[..3] {
            *resistance = *resistance * column / 100;
        }
        assert_eq!(after, expected, "{magic}");
    }
}

/// The magic attack of the foods and the potion of kind 244: `Guacamole` (30029199, `MagicAttack` 105, "by
/// 5%"), `Magic Attack Potion` (30029212, 110, "by 10%"); the magic power the magic damage reads.
// covers-skill: buff-244
#[test]
fn a_magic_attack_food_raises_the_magic_power() {
    for (magic, column, by) in [(30_029_199, 105, 5), (30_029_212, 110, 10)] {
        let food = row(magic, 244, 300, |r| r.magic_attack = column);
        let mut e = Eater::new(&[food]);
        let before = e.fields().magic_power;
        e.eat(magic, 244);
        assert_eq!(e.fields().magic_power, before + by, "{magic}");
    }
}

/// `De Buff Reduce %20` (30028206, `SpecialAmount` 80, 10 s) and `%10` (30028207, 90): a debuff that lands on
/// the holder lasts `SpecialAmount` percent of its time (`guessed`: from the names and the column; no RE
/// settles the body, the kind is a set proc of Phase 7). A slow of 5 s lasts 4 s (4.5 s).
// covers-skill: buff-236
#[test]
fn a_debuff_reduce_shortens_a_landing_debuff() {
    let slow = row(30_900_040, 40, 5, |r| r.movement_speed_percent = 50);
    for (magic, special, lasts_ms) in [(30_028_206, 80, 4000), (30_028_207, 90, 4500)] {
        let reduce_row = row(magic, 236, 10, |r| r.special_amount = special);
        let mut e = Eater::new(&[slow, reduce_row]);
        let reduce = Buff {
            magic: MagicId(magic),
            kind: BuffType(236),
            ends_at: e.w.clock_now() + Duration::from_secs(10),
            caster: UnitRef::Player(e.p),
            applied: AppliedAmounts::default(),
            debuff: false,
            speed_percent: 100,
        };
        let me = UnitRef::Player(e.p);
        e.w.apply(vec![Effect::ApplyBuff {
            to: me,
            buff: reduce,
        }]);
        assert!(
            e.player().unit.buffs.get(BuffType(236)).is_some(),
            "{magic}: set-up ({special})"
        );
        let now = e.w.clock_now();
        e.land(&slow);
        let landed = e
            .player()
            .unit
            .buffs
            .get(BuffType::SLOW)
            .expect("the slow lands");
        assert_eq!(
            landed.ends_at - now,
            Duration::from_millis(lasts_ms),
            "{magic}"
        );
    }
}

/// `Marauder` (30149791): a weapon skill (`Type1` 1: its type-1 row, `Type` 10, `Hit` 140, `AddDamage` 100,
/// `ComboDamage` 5) whose skill names no type-4 row, beside a row of its number the build holds: `BuffType` 7,
/// `MaxHPPct` 105, 300 s. K318 builds the unnamed stat row: the hit lands it on the caster, a raise of 5 % of
/// the unbuffed maximum HP for 300 s (`guessed`: whom it lands on, from the raise of 105 and a text that names
/// no debuff; the percent form of `BuffType` 7 is the table's, `buff::kinds`).
// covers-skill: unnamed-buff-7
#[test]
fn marauder_lands_its_unnamed_stat_row_on_the_caster() {
    const MARAUDER: i32 = 30_149_791;
    let all = |v: i32| ro_content::PerClass {
        warriors: v,
        rogues: v,
        mages: v,
        priests: v,
        kurians: v,
    };
    let melee = ro_content::MagicType1 {
        magic_id: MagicId(MARAUDER),
        attack_type: 10,
        hit_rate: 100,
        hit_percent: 140,
        hit_against: all(140),
        hit_against_attacker_priests: 140,
        area_range: ro_content::RawAreaRange(0),
        additional_damage: 100,
        additional_damage_against: all(100),
        additional_damage_against_attacker_priests: 100,
        combo_damage: 5,
        combo_type: 0,
        setting: ro_content::DamagePercentSetting::default(),
    };
    let hidden = row(MARAUDER, 7, 300, |r| r.maximum_health_percent = 105);
    let base = crate::rows::base(
        MARAUDER,
        1060,
        0,
        0,
        0,
        0.0,
        0.0,
        0.0,
        ro_protocol::enums::SkillMoral::MoralEnemy,
        (1, 0),
        100,
        9,
    );
    let mut e = Eater::with_skills(vec![(
        base,
        vec![
            ro_content::MagicEffect::Melee(melee),
            ro_content::MagicEffect::Buff(hidden),
        ],
    )]);
    let before = e.player().derived.max_health;
    let monster = UnitRef::Npc(e.w.npc);
    let full = e.w.unit(monster).health;
    e.hit_monster(MARAUDER);
    assert!(
        e.w.unit(monster).health < full,
        "vacuum guard: the hit lands"
    );
    assert!(
        e.player().unit.buffs.get(BuffType::STATS).is_some(),
        "the stat row runs on the caster"
    );
    assert_eq!(e.player().derived.max_health, before + before * 5 / 100);
    assert!(
        e.w.unit(monster).buffs.get(BuffType::STATS).is_none(),
        "not on the monster"
    );
}

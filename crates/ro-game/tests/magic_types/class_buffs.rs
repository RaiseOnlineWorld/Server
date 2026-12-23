//! The buffs of the Warrior and Rogue that are no amount of the calculation (Phase 4 Task 38c, K224):
//! `Meditate`, `Last Bastion`, `Resilient`, `Vital Surge`, `Mana Judgment`; and a class skill whose buff
//! does nothing, which costs nothing. The rows are those of build 2026-12-04, on the caster's page.

use std::time::Duration;

use ro_content::{DamagePercentSetting, MagicEffect, MagicId, MagicType1, PerClass, RawAreaRange};
use ro_game::combat::DamageKind;
use ro_game::effect::Effect;
use ro_game::unit::{PlayerId, UnitRef};
use ro_protocol::enums::{ReplicationType, SkillFailedType, SkillMoral};

use crate::harness::{CASTING, Types, on_self, result_of, targeted};
use crate::mage_priest::{buff_row, holds, hurt};
use crate::rows::{self, Skill};

const MEDITATE: i32 = 30_158_955;
const LAST_BASTION: i32 = 30_159_197;
const RESILIENT: i32 = 30_158_975;
const VITAL_SURGE: i32 = 30_159_309;
const MANA_JUDGMENT: i32 = 30_161_349;
const WARRIORS_SURGE: i32 = 30_159_304;
/// A weapon skill of these tests.
pub(crate) const STRIKE: i32 = 30_900_310;
/// A page of the caster, whose tree holds enough points.
pub(crate) const PAGE: i32 = 1125;

/// An instant self buff of the caster's page for 100 MP with a cooldown of 90 s.
fn self_buff(id: i32, row: MagicEffect) -> Skill {
    let base = rows::base(
        id,
        PAGE,
        1,
        100,
        0,
        0.0,
        90.0,
        0.0,
        SkillMoral::MoralSelf,
        (4, 0),
        100,
    );
    (base, vec![row])
}

/// An instant weapon skill `id` of the caster's page that never misses: `hit` percent for `mana` MP.
pub(crate) fn strike(id: i32, hit: i32, mana: i32) -> Skill {
    let base = rows::base(
        id,
        PAGE,
        1,
        mana,
        0,
        0.0,
        0.0,
        0.0,
        SkillMoral::MoralEnemy,
        (1, 0),
        100,
    );
    let all = |v: i32| PerClass {
        warriors: v,
        rogues: v,
        mages: v,
        priests: v,
        kurians: v,
    };
    let row = MagicType1 {
        magic_id: MagicId(id),
        attack_type: 1,
        hit_rate: 100,
        hit_percent: hit,
        hit_against: all(hit),
        hit_against_attacker_priests: hit,
        area_range: RawAreaRange(0),
        additional_damage: 0,
        additional_damage_against: all(0),
        additional_damage_against_attacker_priests: 0,
        combo_damage: 0,
        combo_type: 0,
        setting: DamagePercentSetting::default(),
    };
    (base, vec![MagicEffect::Melee(row)])
}

/// The caster's `skill` at player `at`.
pub(crate) fn cast_at(t: &mut Types, skill: i32, at: PlayerId) {
    let actor = t.player(at).actor_id.get();
    t.send(targeted(CASTING, skill, actor, ReplicationType::PlayerRep));
}

/// Gives the caster the attack of the tests again: a buff runs the recalc.
pub(crate) fn arm(t: &mut Types) {
    let p = t.p;
    t.player_mut(p).derived.total_hit = 1332;
}

/// "Goes into meditation mode and absorbs all types of damages for a while. Cannot use any skill on
/// meditation mod but can get healings."
// covers-skill: buff-210
#[test]
fn meditate_takes_no_damage_and_casts_nothing() {
    let row = buff_row(MEDITATE, 210, |r| {
        r.duration_seconds = 5;
        r.movement_speed_percent = 1;
    });
    let mut t = Types::new(vec![self_buff(MEDITATE, row), strike(STRIKE, 100, 0)], None);
    let (me, monster, p) = (UnitRef::Player(t.p), t.monster(), t.p);
    let enemy = UnitRef::Player(t.enemy(9, 400.0));
    t.player_mut(p).unit.health = 1000;
    let swing = targeted(CASTING, STRIKE, t.w.monster_actor(), ReplicationType::AiRep);
    assert_eq!(result_of(&t.judge(&swing)), Some(None), "the control");
    t.cast_self(MEDITATE);
    assert!(holds(&t, me, 210), "set-up");
    let before = t.me().health;
    for from in [monster, enemy] {
        hurt(&mut t, from, me, 100);
    }
    t.w.apply(vec![Effect::Damage {
        from: monster,
        to: me,
        amount: 100,
        kind: DamageKind::OverTime,
        magic: None,
    }]);
    assert_eq!(t.me().health, before, "nothing hurts");
    assert_eq!(
        result_of(&t.judge(&swing)),
        Some(Some(SkillFailedType::UnknowFailed)),
        "no skill"
    );
    t.w.apply(vec![Effect::Heal {
        from: me,
        to: me,
        hp: 50,
        mp: 0,
        magic: MagicId(1),
    }]);
    assert_eq!(t.me().health, before + 50, "a heal passes");
    t.w.run(Duration::from_millis(5200));
    let before = t.me().health;
    hurt(&mut t, monster, me, 100);
    assert!(t.me().health < before, "over after 5 s");
    assert_eq!(result_of(&t.judge(&swing)), Some(None));
}

/// "Absorbs the first incoming hit upon activation. However, attack is reduced by 20% for 5 seconds."
// covers-skill: buff-248
#[test]
fn last_bastion_takes_the_first_hit() {
    let row = || {
        buff_row(LAST_BASTION, 248, |r| {
            r.duration_seconds = 5;
            r.attack = 80;
            r.special_amount = 1;
        })
    };
    let mut t = Types::new(vec![self_buff(LAST_BASTION, row())], None);
    let (me, monster) = (UnitRef::Player(t.p), t.monster());
    t.cast_self(LAST_BASTION);
    assert!(holds(&t, me, 248), "set-up");
    assert_eq!(t.me().buffs.terms().attack_percent, -20);
    assert!(
        t.me().buffs.iter().all(|b| !b.debuff),
        "it may be cancelled"
    );
    let full = t.me().health;
    t.w.apply(vec![Effect::Damage {
        from: monster,
        to: me,
        amount: 100,
        kind: DamageKind::OverTime,
        magic: None,
    }]);
    let bled = t.me().health;
    assert!(bled < full, "a step of poison is no hit");
    assert!(holds(&t, me, 248));
    hurt(&mut t, monster, me, 500);
    assert_eq!(t.me().health, bled, "the first hit does nothing");
    assert!(!holds(&t, me, 248), "and spends it");
    hurt(&mut t, monster, me, 500);
    assert!(t.me().health < bled, "the second one lands");
}

/// "Absorbs the taken damage from Mana Points instead of Health Points for 10 sec."
// covers-skill: buff-173
#[test]
fn resilient_pays_damage_with_mana() {
    let row = buff_row(RESILIENT, 173, |r| r.duration_seconds = 10);
    let mut t = Types::new(vec![self_buff(RESILIENT, row)], None);
    let (me, monster, p) = (UnitRef::Player(t.p), t.monster(), t.p);
    t.cast_self(RESILIENT);
    t.player_mut(p).unit.mana = 600;
    let health = t.me().health;
    hurt(&mut t, monster, me, 500);
    assert_eq!((t.me().health, t.me().mana), (health, 100), "all of it");
    hurt(&mut t, monster, me, 500);
    assert_eq!(t.me().mana, 0);
    let lost = health - t.me().health;
    assert!(lost > 0 && lost <= 400, "the rest comes off the HP: {lost}");
}

/// "Channels a surge of vitality that heal by 1% depending on damage output."
// covers-skill: buff-222
#[test]
fn vital_surge_heals_a_share_of_the_damage() {
    let row = buff_row(VITAL_SURGE, 222, |r| {
        r.duration_seconds = 10;
        r.special_amount = 1;
    });
    let mut t = Types::new(
        vec![self_buff(VITAL_SURGE, row), strike(STRIKE, 300, 0)],
        None,
    );
    let p = t.p;
    let monster = t.monster();
    t.cast_self(VITAL_SURGE);
    arm(&mut t);
    t.player_mut(p).unit.health = 1000;
    let before = t.unit(monster).health;
    t.cast_monster(STRIKE);
    let dealt = before - t.unit(monster).health;
    assert!(dealt >= 200, "vacuum guard: {dealt}");
    assert_eq!(t.me().health, 1000 + dealt / 100);
}

/// "While active, the first skill to hit an enemy removes Mana equal to 50% of damage dealt, capped at
/// 2000 Mana."
// covers-skill: buff-253
#[test]
fn mana_judgment_burns_once() {
    let row = || {
        buff_row(MANA_JUDGMENT, 253, |r| {
            r.duration_seconds = 10;
            r.attack = 50;
        })
    };
    for (hit, capped) in [(100, false), (2000, true)] {
        let mut t = Types::new(
            vec![self_buff(MANA_JUDGMENT, row()), strike(STRIKE, hit, 0)],
            None,
        );
        let me = UnitRef::Player(t.p);
        let enemy = t.enemy(9, 400.0);
        {
            let unit = &mut t.player_mut(enemy).unit;
            (unit.max_health, unit.health) = (1_000_000, 1_000_000);
            (unit.max_mana, unit.mana) = (50_000, 50_000);
        }
        t.cast_self(MANA_JUDGMENT);
        arm(&mut t);
        cast_at(&mut t, STRIKE, enemy);
        let dealt = 1_000_000 - t.player(enemy).unit.health;
        assert!(dealt > 100, "vacuum guard: {dealt}");
        let burnt = 50_000 - t.player(enemy).unit.mana;
        assert_eq!(dealt / 2 > 2000, capped, "vacuum guard: {dealt}");
        assert_eq!(burnt, (dealt / 2).min(2000));
        assert!(!holds(&t, me, 253), "spent");
        cast_at(&mut t, STRIKE, enemy);
        assert_eq!(50_000 - t.player(enemy).unit.mana, burnt, "once");
    }
}

/// `Warrior's Surge` (kind 220) does nothing here yet: refused before its MP and its cooldown.
#[test]
fn a_class_buff_without_an_effect_costs_nothing() {
    let row = buff_row(WARRIORS_SURGE, 220, |r| r.special_amount = 1);
    let mut t = Types::new(vec![self_buff(WARRIORS_SURGE, row)], None);
    let mana = t.me().mana;
    assert_eq!(
        result_of(&t.judge(&on_self(CASTING, WARRIORS_SURGE))),
        Some(Some(SkillFailedType::UnknowFailed))
    );
    t.cast_self(WARRIORS_SURGE);
    assert_eq!(t.me().mana, mana);
    assert!(t.me().combat.cooldowns.is_empty());
    assert!(t.me().buffs.is_empty());
}

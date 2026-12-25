//! The charge triggers (Phase 4 Task 38c, G-P3-85; [`ro_game::magic::trigger`]): `Onslaught` and `Fatal
//! Arrow` cast a second skill after their hits, `Shatter` clears the opponent's charges, `Keen Strike`
//! counts players only.

use std::time::Duration;

use ro_content::{MagicId, MagicTrigger, MagicTriggerId, MagicType2, PerClass};
use ro_game::unit::UnitRef;
use ro_protocol::enums::{
    EMagicTriggerBaseType, EMagicTriggerChargeType, EMagicTriggerExecutionTypes, SkillMoral,
};

use crate::class_buffs::{PAGE, STRIKE, cast_at, strike};
use crate::harness::Types;
use crate::mage_priest::{buff_row, holds};
use crate::rows::{self, Skill};

/// The skill a trigger of these tests executes.
const EXECUTED: i32 = 30_900_311;

/// The trigger of [`STRIKE`]: `count` hits, one per 2 s, within 15 s.
fn trigger(
    count: i32,
    charge_type: EMagicTriggerChargeType,
    execution_type: EMagicTriggerExecutionTypes,
    executed: Option<i32>,
) -> MagicTrigger {
    MagicTrigger {
        base_id: MagicTriggerId(STRIKE),
        base_type: EMagicTriggerBaseType::WarriorSkills,
        required_charge_count: count,
        charge_cooldown: Duration::from_secs(2),
        resets_on_death: true,
        charge_type,
        trigger_success_rate: 10_000,
        execution_type,
        executed_magic: executed.map(MagicId),
        charge_lifetime: Duration::from_secs(15),
    }
}

fn with(skills: Vec<Skill>, trigger: MagicTrigger) -> Types {
    Types::with_content(skills, None, |b| b.magic_trigger(trigger))
}

/// What the monster loses to a [`STRIKE`] and to the tick after it.
fn strike_and_wait(t: &mut Types) -> (i32, i32) {
    let monster = t.monster();
    let before = t.unit(monster).health;
    t.cast_monster(STRIKE);
    let hit = t.unit(monster).health;
    t.w.step();
    (before - hit, hit - t.unit(monster).health)
}

/// An arrow skill as `Fatal Arrow`'s second one: no item, no MP.
fn free_arrow(percent: i32) -> Skill {
    let base = rows::base(
        EXECUTED,
        PAGE,
        1,
        0,
        0,
        13.0,
        0.0,
        0.0,
        SkillMoral::MoralEnemy,
        (2, 0),
        10,
    );
    let row = MagicType2 {
        magic_id: MagicId(EXECUTED),
        hit_type: 2,
        hit_rate: 100,
        additional_range: 100,
        required_arrow_count: 1,
        additional_damage_against: PerClass {
            warriors: percent,
            rogues: percent,
            mages: percent,
            priests: percent,
            kurians: percent,
        },
        setting: ro_content::DamagePercentSetting::default(),
    };
    (base, vec![ro_content::MagicEffect::Arrow(row)])
}

/// "If you achieve to hit 2 times in 2s intervals within 15s, inflicts an additional 300% damage": the
/// second counted hit casts the other skill in the next tick, without its MP, cooldown or arrow.
// covers-skill: charge-trigger
#[test]
fn a_full_trigger_casts_its_skill_at_the_target_for_nothing() {
    use EMagicTriggerExecutionTypes as Type;
    for (second, execution) in [
        (strike(EXECUTED, 300, 500), Type::ExecutionBasicAttack),
        (free_arrow(500), Type::ExecutionArcherAttack),
    ] {
        let trigger = trigger(
            2,
            EMagicTriggerChargeType::TriggerTarget,
            execution,
            Some(EXECUTED),
        );
        let mut t = with(vec![strike(STRIKE, 100, 0), second], trigger);
        let mana = t.me().mana;
        let (first, extra) = strike_and_wait(&mut t);
        assert!(first > 0 && extra == 0, "one hit: {first}, {extra}");
        t.w.run(Duration::from_secs(1));
        let (_, extra) = strike_and_wait(&mut t);
        assert_eq!(extra, 0, "inside the 2 s: not counted");
        t.w.run(Duration::from_secs(1));
        let (hit, extra) = strike_and_wait(&mut t);
        assert!(extra > hit * 3 / 2, "{execution:?}: {extra} after {hit}");
        assert!(t.me().mana >= mana, "no MP");
        assert_eq!(
            t.me().combat.cooldowns.until(MagicId(EXECUTED), t.now()),
            None
        );
        let (_, extra) = strike_and_wait(&mut t);
        assert_eq!(extra, 0, "the charges start over");
    }
}

/// A trigger that never succeeds spends its charges and does nothing.
#[test]
fn a_trigger_without_a_chance_does_nothing() {
    let mut trigger = trigger(
        0,
        EMagicTriggerChargeType::TriggerTarget,
        EMagicTriggerExecutionTypes::ExecutionBasicAttack,
        Some(EXECUTED),
    );
    let skills = || vec![strike(STRIKE, 100, 0), strike(EXECUTED, 300, 0)];
    let mut always = with(skills(), trigger);
    assert!(strike_and_wait(&mut always).1 > 0, "the control");
    trigger.trigger_success_rate = 0;
    let mut never = with(skills(), trigger);
    assert_eq!(strike_and_wait(&mut never).1, 0);
    assert!(never.me().combat.charges.is_empty());
}

/// `Shatter` "Resets the opponent's skill charges": the charges of the player it hits go; a hit on a
/// monster neither counts nor clears.
// covers-skill: charge-trigger
#[test]
fn a_clearing_trigger_takes_the_charges_of_a_player() {
    let clear = trigger(
        2,
        EMagicTriggerChargeType::TriggerTargetPlayerOnly,
        EMagicTriggerExecutionTypes::ExecutionClearTarget,
        None,
    );
    let mut t = with(vec![strike(STRIKE, 100, 0)], clear);
    t.cast_monster(STRIKE);
    assert!(t.me().combat.charges.is_empty(), "a monster does not count");
    let enemy = t.enemy(9, 400.0);
    let now = t.now();
    let mut held = clear;
    held.base_id = MagicTriggerId(EXECUTED);
    held.required_charge_count = 6;
    let charges = &mut t.player_mut(enemy).unit.combat.charges;
    let _ = charges.charge(&held, now);
    assert!(!charges.is_empty(), "set-up");
    cast_at(&mut t, STRIKE, enemy);
    let unit = UnitRef::Player(enemy);
    assert!(!t.unit(unit).combat.charges.is_empty(), "one hit of two");
    assert!(!t.me().combat.charges.is_empty(), "counted");
    t.w.run(Duration::from_secs(2));
    cast_at(&mut t, STRIKE, enemy);
    assert!(t.unit(unit).combat.charges.is_empty(), "cleared");
    assert!(t.me().combat.charges.is_empty(), "and spent");
}

/// The stun of `Battle Rage` (30159199): "If you achieve to hit 2 times in 10s intervals within 25s, stuns the
/// target for 2s." Its trigger row of build 2026-12-04: `BaseType` 1, `NeedChargeCount` 2, `ChargeCooldown`
/// 10, `ChargeType` 2 (the target), `TriggerSuccessRate` 10000, `ExecuteType` 4 (a buff or debuff),
/// `ExecuteMagicNum` 30159198 (`Battle Rage 2`: `BuffType` 47, `Duration` 3; the row counts over the
/// text's 2 s, K241 (2)), `ChargeLifeTime` 25. [`STRIKE`] stands in for the hit of `Battle Rage`.
// covers-skill: charge-trigger
#[test]
fn battle_rage_stuns_the_target_after_two_hits_ten_seconds_apart() {
    const STUN: i32 = 30_159_198;
    let rage = MagicTrigger {
        base_id: MagicTriggerId(STRIKE),
        base_type: EMagicTriggerBaseType::WarriorSkills,
        required_charge_count: 2,
        charge_cooldown: Duration::from_secs(10),
        resets_on_death: true,
        charge_type: EMagicTriggerChargeType::TriggerTarget,
        trigger_success_rate: 10_000,
        execution_type: EMagicTriggerExecutionTypes::ExecutionBuffDebuff,
        executed_magic: Some(MagicId(STUN)),
        charge_lifetime: Duration::from_secs(25),
    };
    let stun: Skill = (
        rows::base(
            STUN,
            PAGE,
            1,
            0,
            0,
            0.0,
            0.0,
            0.0,
            SkillMoral::MoralEnemy,
            (4, 0),
            100,
        ),
        vec![buff_row(STUN, 47, |r| r.duration_seconds = 3)],
    );
    let mut t = with(vec![strike(STRIKE, 100, 0), stun], rage);
    let monster = t.monster();
    let (first, _) = strike_and_wait(&mut t);
    assert!(first > 0, "vacuum guard: the first hit lands");
    assert!(!holds(&t, monster, 47), "one hit of two");
    t.w.run(Duration::from_secs(5));
    strike_and_wait(&mut t);
    assert!(!holds(&t, monster, 47), "inside the 10 s: not counted");
    t.w.run(Duration::from_secs(5));
    strike_and_wait(&mut t);
    assert!(holds(&t, monster, 47), "the second counted hit stuns");
    t.w.run(Duration::from_millis(3100));
    assert!(!holds(&t, monster, 47), "for the row's 3 s");
}

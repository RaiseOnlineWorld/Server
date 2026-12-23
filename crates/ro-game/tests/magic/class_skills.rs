//! The skills of the Warrior and Rogue against their descriptions (Phase 4 Task 38c, K224): what a
//! client may not cast, and whom a skill spares.

use std::time::Duration;

use ro_content::{
    MagicBase, MagicEffect, MagicId, MagicTrigger, MagicTriggerId, NpcStat, Stat, ValueStatus,
};
use ro_protocol::enums::{
    EMagicTriggerBaseType, EMagicTriggerChargeType, EMagicTriggerExecutionTypes, EMonsterRankTypes,
    SkillFailedType, SkillMoral,
};

use crate::harness::{CASTING, Cast, has_violation, result_of, targeted};
use crate::rows::{self, BLOODLUST};
use crate::world;

/// The skill that holds a trigger.
pub const HOLDER: i32 = 30_900_080;
/// The skill the trigger executes.
pub const EXECUTED: i32 = 30_900_081;

/// A trigger of [`HOLDER`] that fires after `count` hits, one per 2 s, within 15 s.
pub fn trigger(
    count: i32,
    charge_type: EMagicTriggerChargeType,
    execution_type: EMagicTriggerExecutionTypes,
    executed: Option<i32>,
) -> MagicTrigger {
    MagicTrigger {
        base_id: MagicTriggerId(HOLDER),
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

/// An instant weapon skill `id` of the caster that never misses: `hit` percent, no MP, no cooldown.
pub fn strike(id: i32, hit: i32) -> (MagicBase, Vec<MagicEffect>) {
    let base = rows::base(
        id,
        1125,
        1,
        0,
        0,
        0.0,
        0.0,
        0.0,
        SkillMoral::MoralEnemy,
        (1, 0),
        100,
        0,
    );
    (base, vec![rows::melee(id, 1, 100, hit, rows::all(hit))])
}

/// The monster of the tests with `npc_rank` `rank`.
fn ranked(monster_hp: i32, rank: EMonsterRankTypes) -> NpcStat {
    NpcStat {
        rank: Some(Stat {
            value: rank as i32,
            status: ValueStatus::Guessed,
        }),
        ..world::stat(monster_hp)
    }
}

/// `Onslaught` holds a trigger that casts `Onslaught 2`, `Fatal Arrow` one that casts a free second
/// `Fatal Arrow`: a client that names the second skill is refused, whatever points it holds.
#[test]
fn a_skill_only_a_trigger_executes_is_no_players() {
    const HP: i32 = 1_000_000;
    let skills = || vec![strike(HOLDER, 100), strike(EXECUTED, 400)];
    let request = |c: &Cast| targeted(CASTING, EXECUTED, c.w.monster_actor());
    let free = Cast::new(skills(), HP);
    assert_eq!(
        result_of(&free.judge(&request(&free))),
        Some(None),
        "the control: without the trigger it is a class skill"
    );
    let mut c = Cast::with_content(skills(), HP, |b| {
        b.magic_trigger(trigger(
            6,
            EMagicTriggerChargeType::TriggerTarget,
            EMagicTriggerExecutionTypes::ExecutionBasicAttack,
            Some(EXECUTED),
        ))
    });
    let cast = request(&c);
    let effects = c.judge(&cast);
    assert_eq!(
        result_of(&effects),
        Some(Some(SkillFailedType::UnknowFailed))
    );
    assert!(has_violation(&effects), "the client never sends it");
    c.send(cast);
    assert_eq!(c.monster_hp(), HP);
}

/// `Bloodlust`: "Drain 10% HP from an enemy. Doesn't work on bosses." It takes 10 % of the current HP
/// and gives it to the caster; a boss is refused before the MP and the cooldown.
#[test]
fn bloodlust_drains_a_tenth_and_spares_a_boss() {
    const HP: i32 = 20_000;
    let mut c = Cast::new(vec![rows::bloodlust()], HP);
    c.player_mut().unit.health = 1000;
    let monster = c.w.monster_actor();
    c.send(targeted(CASTING, BLOODLUST, monster));
    assert_eq!(c.monster_hp(), HP - HP / 10);
    assert_eq!(c.unit().health, 1000 + HP / 10);

    for rank in [
        EMonsterRankTypes::BossMonster,
        EMonsterRankTypes::DisablePercentDamage,
    ] {
        let mut c = Cast::with_content(vec![rows::bloodlust()], HP, |b| {
            b.npc_stat(ranked(HP, rank))
        });
        let request = targeted(CASTING, BLOODLUST, c.w.monster_actor());
        let effects = c.judge(&request);
        assert_eq!(
            result_of(&effects),
            Some(Some(SkillFailedType::UnknowFailed)),
            "{rank:?}"
        );
        assert!(!has_violation(&effects), "an honest mistake");
        c.send(request);
        assert_eq!((c.monster_hp(), c.unit().mana), (HP, 3336), "{rank:?}");
        assert!(c.unit().combat.cooldowns.is_empty());
    }
}

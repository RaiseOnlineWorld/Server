//! Two never-captured records of Phase 9 (K383, G7) for the viewer of a zone TCP login joined over UDP
//! (harness `common/remote.rs`):
//!
//! - s2c 0x25/0x03 `magic_type3_stun_time_damage_actor` (G-P3-87): one landing that gives a player a damage
//!   over time and a stun of the same skill is told to that player with the one record that raises both
//!   events (`docs/phase-4/re-combat.md`, the client's stun), in place of 0x25/0x01 and 0x25/0x02; its
//!   observers still get the 0x02 (guessed).
//! - s2c 0x81/0x01 `magic_trigger_update_base` (G-P3-85): a death drops the charges of each held trigger and
//!   tells each as the trigger's reset, the client's `OnUpdateMagicTrigger(base, 0)` (RE8-12; guessed).
//! - s2c 0x81/0x04 `magic_trigger_execute` (P11-061, BATCH23-P): a trigger that fires and works tells its owner
//!   its execution type, its base and the name of the unit it fired on, after the reset (guessed).

use std::time::Duration;

use glam::Vec3;
use ro_content::{MagicId, MagicTrigger, MagicTriggerId};
use ro_game::buff::{AppliedAmounts, Buff, BuffType};
use ro_game::combat::{DamageOutcome, HitBand};
use ro_game::effect::Effect;
use ro_game::magic::trigger::ChargeOutcome;
use ro_game::magic::{OverTimeKind, OverTimeSlot};
use ro_game::unit::UnitRef;
use ro_protocol::TcpMessage;
use ro_protocol::enums::{
    EMagicTriggerBaseType, EMagicTriggerChargeType, EMagicTriggerExecutionTypes,
};
use ro_protocol::tcp::MagicTriggerExecute;
use ro_protocol::text::AnsiString;
use ro_util::Clock;

use crate::remote::{Harness, VIEWER};
use crate::skills;
use crate::wire::{viewer, viewer_with};

/// A trigger base of the build (`Keen Strike`'s row in `tests/magic/records.rs`).
const BASE: i32 = 30_154_864;

/// Advances the clock by one 50 ms tick and runs it.
fn step(h: &mut Harness) {
    h.clock.advance(Duration::from_millis(50));
    h.tick();
}

/// The first monster of the harness.
fn monster(h: &Harness) -> UnitRef {
    let key = h
        .instance
        .npcs()
        .iter()
        .map(|(key, _)| key)
        .next()
        .expect("the monster");
    UnitRef::Npc(key)
}

/// The damage over time and the stun one landing of the monster's [`skills::STUN_47`] gives `to`, in the
/// order of a landing (the damage rows, then the hidden stun, `magic::riders`).
fn dot_and_stun(h: &Harness, to: UnitRef) -> Vec<Effect> {
    let now = h.clock.now();
    let owner = monster(h);
    let magic = MagicId(skills::STUN_47);
    let slot = OverTimeSlot {
        magic,
        owner,
        kind: OverTimeKind::Damage,
        per_tick: 1,
        ticks_left: 10,
        next_at: now + Duration::from_secs(2),
        every: Duration::from_secs(2),
    };
    let buff = Buff {
        magic,
        kind: BuffType::STUN,
        ends_at: now + Duration::from_secs(3),
        caster: owner,
        applied: AppliedAmounts::default(),
        debuff: true,
        speed_percent: 100,
    };
    vec![
        Effect::ApplyDot { to, slot },
        Effect::ApplyBuff { to, buff },
    ]
}

/// The 0x25 records among `msgs`, by sub-opcode, with the actor (0 for the self record) and the skill.
fn type3(msgs: &[TcpMessage]) -> Vec<(&'static str, u64, i32)> {
    msgs.iter()
        .filter_map(|m| match m {
            TcpMessage::MagicType3TimeDamageSelf(r) => Some(("0x25/0x01", 0, r.skill_id)),
            TcpMessage::MagicType3StunActor(r) => Some(("0x25/0x02", r.actor_id, r.skill_id)),
            TcpMessage::MagicType3StunTimeDamageActor(r) => {
                Some(("0x25/0x03", r.actor_id, r.skill_id))
            }
            _ => None,
        })
        .collect()
}

/// The stunned player hears one 0x25/0x03 for the landing, its observer the 0x02 of the stun alone; a
/// stun without a damage over time stays a 0x02 (the control).
// covers: tcp:0x25:magic_type3_stun_time_damage_actor
#[tokio::test]
async fn a_stun_with_a_damage_over_time_is_one_record_for_the_stunned_player() {
    let mut h = viewer().await;
    let (other, _) = h.subject(VIEWER + Vec3::X * 200.0);
    h.update();
    let _ = h.tcp.drain().await;
    let me = UnitRef::Player(h.viewer);
    let my_actor = h.instance.player(h.viewer).unwrap().player.actor_id.get();
    let mut effects = dot_and_stun(&h, me);
    h.instance.apply(&mut effects);
    step(&mut h);
    let msgs = h.tcp.drain().await;
    assert_eq!(
        type3(&msgs),
        [("0x25/0x03", my_actor, skills::STUN_47)],
        "{msgs:?}"
    );
    // The observer of a player that takes the same landing.
    let them = UnitRef::Player(other);
    let their_actor = h.instance.player(other).unwrap().player.actor_id.get();
    let mut effects = dot_and_stun(&h, them);
    h.instance.apply(&mut effects);
    step(&mut h);
    let msgs = h.tcp.drain().await;
    assert_eq!(
        type3(&msgs),
        [("0x25/0x02", their_actor, skills::STUN_47)],
        "the observer: {msgs:?}"
    );
    // The control: the stun alone, once the first one is over.
    h.clock.advance(Duration::from_secs(4));
    h.tick();
    let _ = h.tcp.drain().await;
    let mut stun_only = dot_and_stun(&h, me);
    stun_only.remove(0);
    h.instance.apply(&mut stun_only);
    step(&mut h);
    let msgs = h.tcp.drain().await;
    assert_eq!(
        type3(&msgs),
        [("0x25/0x02", my_actor, skills::STUN_47)],
        "a stun alone: {msgs:?}"
    );
}

/// A death drops the held charges of the viewer's trigger and tells the reset with 0x81/0x01, never as a
/// charge count.
// covers: tcp:0x81:magic_trigger_update_base
#[tokio::test]
async fn a_death_tells_each_held_trigger_its_reset() {
    let mut h = viewer().await;
    let trigger = MagicTrigger {
        base_id: MagicTriggerId(BASE),
        base_type: EMagicTriggerBaseType::WarriorSkills,
        required_charge_count: 3,
        charge_cooldown: Duration::from_secs(2),
        resets_on_death: true,
        charge_type: EMagicTriggerChargeType::TriggerTarget,
        trigger_success_rate: 10_000,
        execution_type: EMagicTriggerExecutionTypes::ExecutionBuffDebuff,
        executed_magic: None,
        charge_lifetime: Duration::from_secs(15),
    };
    let now = h.clock.now();
    let me = UnitRef::Player(h.viewer);
    let player = h.instance.player_mut(h.viewer).unwrap();
    assert_eq!(
        player.unit.combat.charges.charge(&trigger, now),
        ChargeOutcome::Charged(1),
        "vacuum guard: one charge held"
    );
    let health = player.unit.health;
    let from = monster(&h);
    h.instance.apply(&mut vec![Effect::Damage {
        from,
        to: me,
        amount: health,
        kind: ro_game::combat::DamageKind::Basic,
        magic: None,
    }]);
    step(&mut h);
    let msgs = h.tcp.drain().await;
    let player = &h.instance.player(h.viewer).unwrap().player;
    assert!(
        matches!(player.unit.life, ro_game::unit::Life::Dead { .. }),
        "vacuum guard: dead"
    );
    assert!(player.unit.combat.charges.is_empty(), "the charges went");
    let resets: Vec<i32> = msgs
        .iter()
        .filter_map(|m| match m {
            TcpMessage::MagicTriggerUpdateBase(r) => Some(r.trigger_base_num),
            _ => None,
        })
        .collect();
    assert_eq!(resets, [BASE], "{msgs:?}");
    assert!(
        !msgs
            .iter()
            .any(|m| matches!(m, TcpMessage::MagicTriggerUpdateCharge(_))),
        "no charge count: {msgs:?}"
    );
}

/// The trigger [`BASE`] that fires on its first counted hit, with `execution_type` and the chance `rate` (of
/// 10,000).
fn firing_trigger(execution_type: EMagicTriggerExecutionTypes, rate: i32) -> MagicTrigger {
    MagicTrigger {
        base_id: MagicTriggerId(BASE),
        base_type: EMagicTriggerBaseType::WarriorSkills,
        required_charge_count: 1,
        charge_cooldown: Duration::ZERO,
        resets_on_death: true,
        charge_type: EMagicTriggerChargeType::TriggerTarget,
        trigger_success_rate: rate,
        execution_type,
        executed_magic: None,
        charge_lifetime: Duration::from_secs(15),
    }
}

/// The records of the viewer after its hit of [`BASE`] lands on the monster.
async fn records_of_a_hit(h: &mut Harness) -> Vec<TcpMessage> {
    let _ = h.tcp.drain().await;
    let outcome = DamageOutcome {
        damage: 50,
        band: Some(HitBand::Success),
        refusal: None,
        drains: ro_game::combat::elemental::Drains::default(),
        side: ro_game::combat::damage::SideEffects::default(),
        mage_magic: false,
    };
    let target = monster(h);
    h.instance.apply(&mut vec![Effect::SkillHit {
        attacker: UnitRef::Player(h.viewer),
        target,
        magic: MagicId(BASE),
        outcome,
        arrow: false,
    }]);
    step(h);
    h.tcp.drain().await
}

/// P11-061 (RE dc1bf1758): a trigger that fires and works tells its owner with 0x81/0x04 the row's
/// `EMagicTriggerExecutionTypes`, its base and the name of the unit the hit met, after the reset of its
/// charges (0x81/0x01); one that fires without working (its chance missed) tells the reset alone.
// covers: tcp:0x81:magic_trigger_execute
#[tokio::test]
async fn a_fired_trigger_tells_its_owner_the_execution_after_the_reset() {
    let execution = EMagicTriggerExecutionTypes::ExecutionClearTarget;
    let mut h = viewer_with(|b| b.magic_trigger(firing_trigger(execution, 10_000))).await;
    let msgs = records_of_a_hit(&mut h).await;
    let reset = msgs.iter().position(
        |m| matches!(m, TcpMessage::MagicTriggerUpdateBase(r) if r.trigger_base_num == BASE),
    );
    assert!(reset.is_some(), "vacuum guard: the trigger fired: {msgs:?}");
    let executed: Vec<(usize, &MagicTriggerExecute)> = msgs
        .iter()
        .enumerate()
        .filter_map(|(i, m)| match m {
            TcpMessage::MagicTriggerExecute(r) => Some((i, r)),
            _ => None,
        })
        .collect();
    let want = MagicTriggerExecute {
        trigger_exec_type: execution,
        base_trigger_num: BASE,
        target_name: AnsiString::from_ascii(crate::world::MONSTER_NAME).unwrap(),
    };
    assert_eq!(
        executed
            .iter()
            .map(|(_, r)| (*r).clone())
            .collect::<Vec<_>>(),
        [want],
        "{msgs:?}"
    );
    assert!(executed[0].0 > reset.unwrap(), "after the reset: {msgs:?}");

    // Its chance missed: the charges go, nothing is executed.
    let mut h = viewer_with(|b| b.magic_trigger(firing_trigger(execution, 0))).await;
    let msgs = records_of_a_hit(&mut h).await;
    assert!(
        msgs.iter().any(
            |m| matches!(m, TcpMessage::MagicTriggerUpdateBase(r) if r.trigger_base_num == BASE)
        ),
        "vacuum guard: the trigger fired: {msgs:?}"
    );
    assert!(
        !msgs
            .iter()
            .any(|m| matches!(m, TcpMessage::MagicTriggerExecute(_))),
        "{msgs:?}"
    );
}

//! Type 7: taunt and sleep (`magst` §3.7): the taunt is a forced target through the AI's hook; the
//! sleep is a lock entry of the buff model that the AI reads at the top of its pass, ended by a hit;
//! players are never affected.

use std::time::Duration;

use ro_game::buff::BuffType;
use ro_game::combat::hp_change::DamageKind;
use ro_game::effect::Effect;
use ro_game::unit::UnitRef;
use ro_protocol::enums::ReplicationType;

use crate::harness::{CASTING, Types, aggressive, fighter, result_of, targeted};
use crate::rows;

// covers-skill: taunt
#[test]
fn taunt_forces_the_monster_target() {
    let mut t = Types::new(vec![rows::taunt()], Some(fighter()));
    t.as_class_of(1056);
    let other = t.friend(8, 400.0);
    let npc = t.w.npc;
    // The other player strikes: the monster takes it as its target.
    let now = t.now();
    t.w.instance
        .on_npc_struck(npc, UnitRef::Player(other), 50, now);
    t.w.run(Duration::from_millis(600));
    assert_eq!(t.w.monster().ai.target(), Some(UnitRef::Player(other)));

    // The taunt: the monster attacks the caster.
    t.cast_monster(rows::TAUNT);
    t.w.run(Duration::from_millis(600));
    assert_eq!(
        t.w.monster().ai.target(),
        Some(UnitRef::Player(t.p)),
        "the taunter is the target"
    );
    // The other player's strikes do not take the monster back while the taunt holds (9 s).
    for _ in 0..5 {
        let now = t.now();
        t.w.instance
            .on_npc_struck(npc, UnitRef::Player(other), 500, now);
        t.w.run(Duration::from_millis(600));
        assert_eq!(t.w.monster().ai.target(), Some(UnitRef::Player(t.p)));
    }
    assert!(
        t.w.monster().unit.buffs.is_empty(),
        "a taunt is no buff entry"
    );
}

// covers-skill: sleep
#[test]
fn sleeping_monster_makes_no_decision_and_wakes_when_hit() {
    let mut t = Types::new(vec![rows::sleeping_potion()], Some(aggressive()));
    // The caster stands beyond the monster's aggro (500 cm) and within the potion's 25 m.
    let home = t.w.monster().unit.position;
    t.player_mut(t.p).unit.position = home + glam::Vec3::X * 2000.0;
    t.give(0, rows::SLEEPING_POTION_USE, 2);
    t.cast_monster(rows::SLEEPING_POTION);
    let sleep = t.w.monster().unit.buffs.get(BuffType::SLEEP).copied();
    assert!(sleep.is_some(), "the monster sleeps");
    assert_eq!(
        sleep.unwrap().ends_at,
        t.now() + Duration::from_secs(60),
        "for the row's 60 s"
    );

    // Asleep: the caster walks into its aggro radius; no decision, the think clock is not consumed.
    t.player_mut(t.p).unit.position = home + glam::Vec3::X * 300.0;
    let clock = t.w.monster().memory.next_think_at;
    t.w.run(Duration::from_secs(3));
    assert_eq!(t.w.monster().ai.target(), None, "no target while asleep");
    assert_eq!(t.w.monster().memory.next_think_at, clock, "the clock waits");

    // A hit wakes it, and it fights back.
    let me = UnitRef::Player(t.p);
    t.w.apply(vec![Effect::Damage {
        from: me,
        to: t.monster(),
        amount: 10,
        kind: DamageKind::Basic,
        magic: None,
    }]);
    assert!(
        t.w.monster().unit.buffs.get(BuffType::SLEEP).is_none(),
        "woken by the hit"
    );
    t.w.run(Duration::from_millis(600));
    assert_eq!(t.w.monster().ai.target(), Some(me));

    // Players are never affected: the potion at an enemy player refuses and leaves no entry.
    let enemy = t.enemy(9, 600.0);
    let actor = t.player(enemy).actor_id.get();
    let cast = targeted(
        CASTING,
        rows::SLEEPING_POTION,
        actor,
        ReplicationType::PlayerRep,
    );
    assert!(matches!(result_of(&t.judge(&cast)), Some(Some(_))));
    t.send(cast);
    assert!(t.player(enemy).unit.buffs.get(BuffType::SLEEP).is_none());
}

/// The user's official play and the potions' own text ("Doesn't work on bosses"): a boss of the official action
/// point list (a dungeon's boss, Thalgor) does not sleep either, whatever its rank says; the potion is refused
/// and leaves no entry.
#[test]
fn a_listed_boss_does_not_sleep() {
    let mut t = Types::new(vec![rows::sleeping_potion()], Some(aggressive()));
    let home = t.w.monster().unit.position;
    t.player_mut(t.p).unit.position = home + glam::Vec3::X * 2000.0;
    t.give(0, rows::SLEEPING_POTION_USE, 2);
    let npc = t.w.npc;
    t.w.instance.npc_mut(npc).unwrap().listed_boss =
        Some(ro_game::progression::action_points::ListedBoss::Thalgor);
    t.cast_monster(rows::SLEEPING_POTION);
    assert!(
        t.w.monster().unit.buffs.get(BuffType::SLEEP).is_none(),
        "a listed boss stays awake"
    );
    // Vacuum guard: the same monster without the mark sleeps.
    t.w.instance.npc_mut(npc).unwrap().listed_boss = None;
    t.cast_monster(rows::SLEEPING_POTION);
    assert!(t.w.monster().unit.buffs.get(BuffType::SLEEP).is_some());
}

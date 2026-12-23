//! The reaction to a hit (Rise: the Idle configuration's `Damage` trigger), the struck interrupt,
//! keep or switch and the damage ledger (the Family assist: `kinds.rs`).

use super::*;
use rand::{RngExt, SeedableRng};
use ro_game::ai::{AiSettings, SWITCH_ROLL_MAX, TargetChoice, TargetFacts, keep_or_switch};
use ro_game::effect::Effect;

#[test]
fn passive_monster_only_fights_back() {
    let (mut w, npc, home) = one(passive());
    let p = w.add_player(1, east(home, 300.0));
    for _ in 0..40 {
        w.step();
        assert_eq!(
            w.target(npc),
            None,
            "a passive monster takes nobody by sight"
        );
    }
    w.strike(npc, p, 25);
    assert!(w.run_until(TICK, |w| engaged_with(&w.npc(npc).ai, p)));
}

#[test]
fn passive_monster_with_a_flee_reaction_runs_instead_of_fighting() {
    // Chicken 55006 reads Damage → Flee.
    let profile = AiProfile {
        on_damage: DamageReaction::Flee,
        ..passive()
    };
    let (mut w, npc, home) = one(profile);
    let p = w.add_player(1, east(home, 300.0));
    w.run(secs(1));
    w.npc_mut(npc).unit.health = 100;
    w.strike(npc, p, 25);
    w.step();
    match w.npc(npc).ai {
        AiState::Flee { from, to } => {
            assert_eq!(from, UnitRef::Player(p));
            // flee_distance (1000 cm) straight away from the attacker, at its height.
            assert_eq!(to, east(home, -1000.0));
        }
        other => panic!("{other:?}"),
    }
    // It runs the leg, never fights back, then walks home and rests.
    let rested = w.run_until(secs(8), |w| {
        let npc = w.npc(npc);
        assert_eq!(
            npc.ai.target(),
            None,
            "a fleeing monster does not fight back"
        );
        matches!(npc.ai, AiState::Idle { .. })
    });
    assert!(rested, "{:?}", w.npc(npc).ai);
    assert_eq!(w.npc(npc).unit.position, home);
    // Only a give-up heals; a flee leg and its return do not (review m-3).
    assert_eq!(w.npc(npc).unit.health, 100);
}

#[test]
fn fleeing_monster_covers_its_flee_distance_at_its_flee_speed() {
    let profile = AiProfile {
        on_damage: DamageReaction::Flee,
        ..passive()
    };
    let (mut w, npc, home) = one(profile);
    let p = w.add_player(1, east(home, 300.0));
    w.strike(npc, p, 25);
    w.step();
    assert!(matches!(w.npc(npc).ai, AiState::Flee { .. }));
    // The first step follows the state change by one tick; then 600 cm/s × 50 ms per tick.
    w.step();
    let start = w.npc(npc).unit.position;
    w.step();
    let after = w.npc(npc).unit.position;
    let rounding = 2.0 * home.abs().max_element() * f32::EPSILON;
    assert!((horizontal(start, after) - 30.0).abs() <= rounding);
    assert!(after.x < start.x, "away from the attacker");
    // The leg ends 1000 cm from home.
    assert!(w.run_until(secs(4), |w| matches!(w.npc(npc).ai, AiState::Return { .. })));
    assert!((horizontal(w.npc(npc).unit.position, home) - 1000.0).abs() <= 1.0 + rounding);
}

/// A slow takes its percent from every step of a monster (its movement slot, as a player's), and the
/// steps are whole again when it ends.
#[test]
fn a_slowed_monster_walks_at_its_percent() {
    let profile = AiProfile {
        on_damage: DamageReaction::Flee,
        ..passive()
    };
    let (mut w, npc, home) = one(profile);
    let p = w.add_player(1, east(home, 300.0));
    w.strike(npc, p, 25);
    w.step();
    w.step();
    let step = |w: &mut World| {
        let from = w.npc(npc).unit.position;
        w.step();
        horizontal(from, w.npc(npc).unit.position)
    };
    let rounding = 2.0 * home.abs().max_element() * f32::EPSILON;
    let near = |cm: f32, want: f32| (cm - want).abs() <= rounding;
    let free = step(&mut w);
    assert!(near(free, 30.0), "vacuum guard: 600 cm/s: {free}");
    let slow = ro_game::buff::Buff {
        magic: ro_content::MagicId(1),
        kind: ro_game::buff::BuffType::SLOW,
        ends_at: w.clock.now() + Duration::from_millis(200),
        caster: UnitRef::Player(p),
        applied: ro_game::buff::AppliedAmounts::default(),
        debuff: true,
        speed_percent: 50,
    };
    w.instance
        .apply(&mut vec![ro_game::effect::Effect::ApplyBuff {
            to: UnitRef::Npc(npc),
            buff: slow,
        }]);
    let slowed = step(&mut w);
    assert!(near(slowed, 15.0), "50 %: {slowed}");
    w.run(Duration::from_millis(300));
    let after = step(&mut w);
    assert!(near(after, 30.0), "after the slow: {after}");
}

#[test]
fn struck_monster_reacts_on_its_next_think() {
    let (mut w, npc, home) = one(passive());
    let p = w.add_player(1, east(home, 300.0));
    w.run(secs(1));
    // Wait for a think: the next one is then a full interval away.
    let before = w.npc(npc).memory.next_think_at;
    assert!(w.run_until(SCAN + TICK, |w| w.npc(npc).memory.next_think_at != before));
    let thought = w.npc(npc).memory.next_think_at.unwrap();
    assert!(
        thought >= w.clock.now() + SCAN - TICK,
        "a regular think is ~300 ms away"
    );
    let now = w.clock.now();
    w.strike(npc, p, 25);
    assert_eq!(w.npc(npc).memory.next_think_at, Some(now));
    assert!(w.npc(npc).ledger.contains(UnitRef::Player(p)));
    // The very next tick, long before the regular think.
    w.step();
    assert!(engaged_with(&w.npc(npc).ai, p), "{:?}", w.npc(npc).ai);
}

#[test]
fn keep_or_switch_follows_its_arms_with_a_seed() {
    let w = one(beast()).0;
    let arms = AiSettings::from_mechanics(&w.instance.view().content().mechanics).arms;
    assert_eq!(
        (arms.harder_hit, arms.farther_striker, arms.lower_defence),
        (50, 80, 95)
    );
    // The current target hit harder and has the lower defence, the striker is nearer: the first
    // and third arms keep, the second and the rest switch.
    let current = TargetFacts {
        last_hit: 40,
        distance_cm: 450.0,
        defence: 10,
    };
    let striker = TargetFacts {
        last_hit: 30,
        distance_cm: 300.0,
        defence: 20,
    };
    let by_arm = |roll: u8| {
        if roll < 50 || (80..95).contains(&roll) {
            TargetChoice::Keep
        } else {
            TargetChoice::Switch
        }
    };
    for roll in 0..=SWITCH_ROLL_MAX {
        assert_eq!(
            keep_or_switch(&current, &striker, roll, &arms),
            by_arm(roll),
            "roll {roll}"
        );
    }
    // With a pinned seed the rolls, and so the choices, repeat.
    let draw = |seed| {
        let mut rng = rand::rngs::StdRng::seed_from_u64(seed);
        (0..50)
            .map(|_| {
                keep_or_switch(
                    &current,
                    &striker,
                    rng.random_range(0..=SWITCH_ROLL_MAX),
                    &arms,
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(draw(7), draw(7));

    // In the instance: the NPC's own stream draws the roll; over a few seeds both choices occur.
    let mut seen = (0, 0);
    for seed in 1..=16 {
        let mut w = World::new(
            content(vec![point(0, MONSTER, 1, 0.0)], vec![(MONSTER, beast())]),
            seed,
        );
        w.tick_at(FIRST_DELAY);
        let npc = w.the_npc();
        let home = w.npc(npc).unit.position;
        let a = w.add_player(1, east(home, 450.0));
        let b = w.add_player(2, east(home, -600.0));
        assert!(w.run_until(SCAN + TICK, |w| engaged_with(&w.npc(npc).ai, a)));
        w.strike(npc, a, 40);
        w.step();
        w.move_player(b, east(home, -300.0));
        let defence = w.instance.player(a).unwrap().player.combat.defense;
        w.instance.player_mut(b).unwrap().combat.defense = defence + 10;
        let roll = w
            .npc(npc)
            .memory
            .rng
            .clone()
            .random_range(0..=SWITCH_ROLL_MAX);
        let current = TargetFacts {
            last_hit: 40,
            distance_cm: 450.0,
            defence,
        };
        let striker = TargetFacts {
            last_hit: 30,
            distance_cm: 300.0,
            defence: defence + 10,
        };
        let expected = keep_or_switch(&current, &striker, roll, &arms);
        w.strike(npc, b, 30);
        w.step();
        let target = w.target(npc);
        match expected {
            TargetChoice::Keep => {
                assert_eq!(target, Some(UnitRef::Player(a)), "seed {seed} roll {roll}");
                seen.0 += 1;
            }
            TargetChoice::Switch => {
                assert_eq!(target, Some(UnitRef::Player(b)), "seed {seed} roll {roll}");
                seen.1 += 1;
            }
        }
    }
    assert!(seen.0 > 0 && seen.1 > 0, "both choices occur: {seen:?}");
}

/// Whether a striker `b_distance_cm` west of a monster that attacks player `a` takes its attention
/// within 20 strikes: `b` hits harder and has the lower defence, so two of the three arms and the
/// rest of the roll would switch.
fn switches_to_a_striker_at(b_distance_cm: f32) -> bool {
    let (mut w, npc, home) = one(beast());
    let a = w.add_player(1, east(home, 450.0));
    assert!(w.run_until(SCAN + TICK, |w| engaged_with(&w.npc(npc).ai, a)));
    w.strike(npc, a, 10);
    w.step();
    let b = w.add_player(2, east(home, -b_distance_cm));
    w.instance.player_mut(b).unwrap().combat.defense = -100;
    for _ in 0..20 {
        w.strike(npc, b, 500);
        w.step();
        if engaged_with(&w.npc(npc).ai, b) {
            return true;
        }
        assert!(engaged_with(&w.npc(npc).ai, a), "{:?}", w.npc(npc).ai);
        w.run(SCAN);
    }
    false
}

#[test]
fn striker_outside_the_consideration_radius_is_ignored() {
    // targets_consideration_radius 3500: a striker at 4000 never takes the target.
    assert!(!switches_to_a_striker_at(4000.0));
    // Inside it the same strikes do (the control).
    assert!(switches_to_a_striker_at(3000.0));
}

#[test]
fn ledger_keeps_sums_and_survives_the_death() {
    let (mut w, npc, home) = one(passive());
    let a = w.add_player(1, east(home, 300.0));
    let b = w.add_player(2, east(home, -300.0));
    let t0 = w.clock.now();
    w.strike(npc, a, 100);
    w.step();
    w.strike(npc, b, 30);
    w.step();
    let t2 = w.clock.now();
    w.strike(npc, a, 50);
    // A miss and a heal add nothing: only damage enters.
    w.strike(npc, b, 0);
    w.strike(npc, a, -20);
    let ledger = &w.npc(npc).ledger;
    let (ua, ub) = (UnitRef::Player(a), UnitRef::Player(b));
    assert_eq!(ledger.attackers().collect::<Vec<_>>(), vec![ua, ub]);
    let ea = ledger.entry(ua).unwrap();
    assert_eq!((ea.sum, ea.first_hit_at), (150, t0));
    assert_eq!((ea.last_hit.amount, ea.last_hit.at), (50, t2));
    assert_eq!(ledger.entry(ub).unwrap().sum, 30);
    assert_eq!(ledger.last_hit_of(ub).map(|h| h.amount), Some(30));
    assert_eq!(ledger.total(), 180);
    let kept = ledger.clone();
    // The death leaves it (the kill credit reads it); the respawn clears it.
    w.instance.apply(&mut vec![Effect::Kill {
        unit: UnitRef::Npc(npc),
        killer: Some(ua),
    }]);
    assert!(!w.npc(npc).is_alive());
    assert_eq!(w.npc(npc).ledger, kept);
    assert_eq!(w.npc(npc).ai, AiState::Dead);
    assert!(w.run_until(secs(30), |w| w.npc(npc).is_alive()));
    assert!(w.npc(npc).ledger.is_empty());
    assert_eq!(w.npc(npc).ledger.total(), 0);
}

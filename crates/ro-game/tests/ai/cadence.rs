//! The action cadence (one clock for a swing and a cast; the stat row's interval; the pack stagger),
//! a skill's range and the seeded repeatability (the skills themselves: `skills.rs`).

use super::*;
use ro_content::CastRange;
use ro_game::ai::skill_range_cm;
use ro_game::effect::Effect;

#[test]
fn attack_waits_for_the_attack_interval() {
    let (mut w, npc, home) = one(beast());
    let p = w.add_player(1, east(home, 300.0));
    let mut swings: Vec<Duration> = Vec::new();
    let mut dues: Vec<(Duration, Instant)> = Vec::new();
    for _ in 0..(8_000 / 50) {
        // The swing of the coming tick, as compute proposes it (Task 24 resolves it).
        let attacks = w
            .peek()
            .iter()
            .filter(|e| matches!(e, Effect::NpcAttack { npc: n, target } if *n == npc && *target == UnitRef::Player(p)))
            .count();
        w.step();
        if attacks > 0 {
            assert_eq!(attacks, 1);
            swings.push(w.elapsed());
        }
        if let AiState::Attack { next_swing_at, .. } = w.npc(npc).ai
            && dues.last().is_none_or(|(_, due)| *due != next_swing_at)
        {
            dues.push((w.elapsed(), next_swing_at));
        }
    }
    assert!(swings.len() >= 4, "swings at {swings:?}");
    // Every swing at or after its due time, the next due one interval (1500 ms) after it.
    for pair in dues.windows(2) {
        let ((_, due), (changed_at, next)) = (pair[0], pair[1]);
        assert_eq!(next - due, ms(u64::from(ATTACK_DELAY_MS)));
        assert!(w.start + changed_at >= due, "a swing never comes early");
    }
    // One swing per change of the clock after the first due.
    assert_eq!(swings.len(), dues.len() - 1, "{swings:?} {dues:?}");
}

#[test]
fn first_swings_of_a_pack_are_staggered() {
    let mut w = World::spawned(content(
        vec![point(0, MONSTER, 6, 0.0)],
        vec![(MONSTER, beast())],
    ));
    let keys = w.keys();
    assert_eq!(keys.len(), 6);
    let _p = w.add_player(1, east(position(0), 300.0));
    // All six think in the same tick.
    let at = w.clock.now() + TICK;
    for k in &keys {
        w.npc_mut(*k).memory.next_think_at = Some(at);
    }
    w.step();
    let mut offsets: Vec<Duration> = keys
        .iter()
        .map(|k| match w.npc(*k).ai {
            AiState::Attack { next_swing_at, .. } => next_swing_at - at,
            other => panic!("{other:?}"),
        })
        .collect();
    assert!(offsets.iter().all(|o| *o < SCAN), "{offsets:?}");
    offsets.sort_unstable();
    offsets.dedup();
    assert!(
        offsets.len() >= 3,
        "a pack does not strike in one pass: {offsets:?}"
    );
}

#[test]
fn a_skills_range_is_its_own_or_the_reach() {
    let reach = beast().melee_distance_cm;
    assert_eq!(skill_range_cm(CastRange::Metres(12.0), reach), 1200.0);
    assert_eq!(skill_range_cm(CastRange::SelfOrWeapon, reach), reach);
    assert_eq!(skill_range_cm(CastRange::Any, reach), f32::INFINITY);
}

/// A state with its times taken from `start`, so two worlds (whose manual clocks start at different
/// instants) compare: the state's kind, target, point and time.
type Shape = (
    &'static str,
    Option<UnitRef>,
    Option<Vec3>,
    Option<Duration>,
);

fn shape(state: AiState, start: Instant) -> Shape {
    match state {
        AiState::Idle { since } => ("idle", None, None, Some(since - start)),
        AiState::Wander { to } => ("wander", None, Some(to), None),
        AiState::Chase { target, since } => ("chase", Some(target), None, Some(since - start)),
        AiState::Attack {
            target,
            next_swing_at,
        } => ("attack", Some(target), None, Some(next_swing_at - start)),
        AiState::Flee { from, to } => ("flee", Some(from), Some(to), None),
        AiState::Return { to } => ("return", None, Some(to), None),
        AiState::Dead => ("dead", None, None, None),
    }
}

/// The states and positions of a scripted fight with wandering monsters, RNG seed `seed`.
fn script(seed: u64) -> Vec<(Shape, Vec3)> {
    let wanderer = AiProfile {
        aggro: None,
        wander: ro_content::Wander {
            kind: EnumIdleType::RandomLocation,
            radius_cm: 1500.0,
            delay: RawAiDelay(1.0),
        },
        ..beast()
    };
    // Radius 0: every seed places the bodies alike, so only the AI's draws can differ.
    let mut w = World::new(
        content(vec![point(0, MONSTER, 4, 0.0)], vec![(MONSTER, wanderer)]),
        seed,
    );
    w.tick_at(FIRST_DELAY);
    let a = w.add_player(1, east(position(0), 2000.0));
    let b = w.add_player(2, east(position(0), -2000.0));
    let keys = w.keys();
    w.run(secs(3));
    w.strike(keys[0], a, 40);
    w.run(secs(1));
    w.strike(keys[0], b, 30);
    w.run(secs(4));
    keys.iter()
        .map(|k| (shape(w.npc(*k).ai, w.start), w.npc(*k).unit.position))
        .collect()
}

#[test]
fn decisions_repeat_with_a_seed() {
    let first = script(9);
    assert_eq!(first.len(), 4);
    assert_eq!(first, script(9));
    assert_ne!(first, script(10), "another seed draws other wander points");
}

/// Task 26 review m-10: a monster whose own swing killed its target drops it: the target is dead
/// (`Life::Dead`), and the monster neither keeps it nor swings at it again.
#[test]
fn a_monster_drops_the_target_its_own_swing_killed() {
    let (mut w, npc, home) = one(beast());
    let p = w.add_player(1, east(home, 300.0));
    w.instance.player_mut(p).unwrap().unit.health = 1;
    let died = w.run_until(Duration::from_secs(10), |w| {
        w.instance.player(p).unwrap().player.is_dead()
    });
    assert!(died, "the monster's swing kills the 1-HP player");
    let mut swings_at_the_dead = 0;
    for _ in 0..(5_000 / 50) {
        swings_at_the_dead += w
            .peek()
            .iter()
            .filter(
                |e| matches!(e, Effect::NpcAttack { target, .. } if *target == UnitRef::Player(p)),
            )
            .count();
        w.step();
    }
    assert_eq!(swings_at_the_dead, 0);
    assert_ne!(w.target(npc), Some(UnitRef::Player(p)));
}

/// Task 35 (K162, content 0036): a spawned monster with a player in reach swings within its
/// approved attack delay plus one tick, and the next swing is due one attack delay after the first:
/// the three observed delays (Mountain Harpie and the guessed rest 1240 ms, Stalker 1170 ms,
/// Bandit Mage 1520 ms; `ro-content::phase3_npc_magic` checks the stored rows).
#[test]
fn a_monster_swings_within_its_approved_attack_delay() {
    for delay_ms in [1240_u32, 1170, 1520] {
        let builder = crate::common::content_builder(crate::common::dorion())
            .spawn_point(point(0, MONSTER, 1, 0.0))
            .npc_stat(NpcStat {
                attack_delay: Some(Stat {
                    value: RawAttackDelay(delay_ms as f32),
                    status: ValueStatus::Observed,
                }),
                ..stat(MONSTER)
            })
            .ai_profile(MONSTER, beast());
        let mut w = World::spawned(builder);
        let npc = w.the_npc();
        let p = w.add_player(1, east(position(0), 300.0));
        let delay = ms(u64::from(delay_ms));
        // Engaged: the player stands inside the aggro and melee distances.
        assert!(w.run_until(SCAN + TICK, |w| engaged_with(&w.npc(npc).ai, p)));
        let engaged = w.elapsed();
        let mut swings: Vec<Duration> = Vec::new();
        let mut dues: Vec<Instant> = Vec::new();
        while w.elapsed() < engaged + delay * 3 {
            let attacks = w
                .peek()
                .iter()
                .filter(|e| matches!(e, Effect::NpcAttack { npc: n, target } if *n == npc && *target == UnitRef::Player(p)))
                .count();
            w.step();
            if attacks > 0 {
                assert_eq!(attacks, 1, "{delay_ms}");
                swings.push(w.elapsed());
            }
            if let AiState::Attack { next_swing_at, .. } = w.npc(npc).ai
                && dues.last() != Some(&next_swing_at)
            {
                dues.push(next_swing_at);
            }
        }
        // One attack within the attack delay plus one tick of the engagement.
        let first = *swings
            .first()
            .unwrap_or_else(|| panic!("{delay_ms}: no swing"));
        assert!(
            first <= engaged + delay + TICK,
            "{delay_ms}: first swing at {first:?}"
        );
        // The next swing is due one attack delay after the one before.
        assert!(dues.len() >= 3, "{delay_ms}: {dues:?}");
        for pair in dues.windows(2) {
            assert_eq!(pair[1] - pair[0], delay, "{delay_ms}");
        }
        assert!(swings.len() >= 2, "{delay_ms}: {swings:?}");
    }
}

/// Task 35 (review m-2): a training dummy never attacks. Its client AI row has no aggro and answers
/// damage with `SleepNpc` (`DamageReaction::None`; `ro-game::npc_spawn_real` checks the real
/// rows), so even struck every second, with the player beside it and its approved stat row
/// (damage 4, attack delay 1240 ms, K161, K162), it takes no target and never swings.
#[test]
fn a_struck_training_dummy_never_swings() {
    let dummy = AiProfile {
        aggro: None,
        on_damage: DamageReaction::None,
        ..beast()
    };
    let builder = crate::common::content_builder(crate::common::dorion())
        .spawn_point(point(0, MONSTER, 1, 0.0))
        .npc_stat(NpcStat {
            damage: Some(Stat {
                value: 4,
                status: ValueStatus::Guessed,
            }),
            attack_delay: Some(Stat {
                value: RawAttackDelay(1240.0),
                status: ValueStatus::Guessed,
            }),
            ..stat(MONSTER)
        })
        .ai_profile(
            MONSTER,
            AiProfile {
                row_name: MONSTER.0.to_string(),
                ..dummy
            },
        );
    let mut w = World::spawned(builder);
    let npc = w.the_npc();
    let p = w.add_player(1, east(position(0), 100.0));
    for tick in 0..(10_000 / 50) {
        if tick % 20 == 0 {
            w.strike(npc, p, 1);
        }
        let swings = w
            .peek()
            .iter()
            .filter(|e| matches!(e, Effect::NpcAttack { npc: n, .. } if *n == npc))
            .count();
        assert_eq!(swings, 0, "tick {tick}");
        w.step();
        assert_eq!(w.target(npc), None, "tick {tick}");
    }
}

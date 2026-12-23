//! Give-up and leash (Rise: the AttackMelee beyond-distance trigger and `idle_maximum_slot_distance`
//! from the spawn point; `AiLeashCm` only for a profile with neither), the return and its heal, the
//! ranged switch, and the movement of a chase.

use super::*;
use ro_game::ai::{AiSettings, GiveUpReason, Limits};

/// The settings of the builder's seeded mechanic keys.
fn settings() -> AiSettings {
    let content = content(Vec::new(), Vec::new()).build().unwrap();
    AiSettings::from_mechanics(&content.mechanics)
}

/// The body of point `n`.
fn at_slot(w: &World, n: u16) -> NpcKey {
    let slot = format!("Slot{n}");
    let keys: Vec<_> = w
        .keys()
        .into_iter()
        .filter(|k| w.npc(*k).spawn.point.slot_object_name == slot)
        .collect();
    assert_eq!(keys.len(), 1, "one body at {slot}");
    keys[0]
}

/// The rounding of an `f32` position at `at`'s magnitude (two units in the last place).
fn rounding(at: Vec3) -> f32 {
    2.0 * at.abs().max_element() * f32::EPSILON
}

#[test]
fn target_beyond_the_give_up_distance_ends_the_chase() {
    let (mut w, npc, home) = one(beast());
    let p = w.add_player(1, east(home, 300.0));
    assert!(w.run_until(SCAN + TICK, |w| engaged_with(&w.npc(npc).ai, p)));
    // It steps away to 4000: chased.
    w.move_player(p, east(home, 4000.0));
    assert!(w.run_until(SCAN + TICK, |w| matches!(
        w.npc(npc).ai,
        AiState::Chase { .. }
    )));
    w.run(ms(500));
    let at = w.npc(npc).unit.position;
    assert!(at.x > home.x, "the chase moved it toward the player");
    // 4900 from the monster: still inside the AttackMelee give-up (5000), still chased.
    w.move_player(p, east(at, 4900.0));
    w.run(SCAN + TICK);
    assert!(engaged_with(&w.npc(npc).ai, p), "{:?}", w.npc(npc).ai);
    // Beyond 5000 from the monster: given up on the next think; it returns.
    let at = w.npc(npc).unit.position;
    w.move_player(p, east(at, 5100.0));
    assert!(w.run_until(SCAN + TICK, |w| w.target(npc).is_none()));
    assert!(
        matches!(w.npc(npc).ai, AiState::Return { to } if to == home),
        "{:?}",
        w.npc(npc).ai
    );
}

#[test]
fn aggro_beyond_the_give_up_distance_takes_then_gives_up() {
    // Cyclops 11020, Dread Cyclops 11023, Flame Rock 11027: aggro 10000 > give-up 5000 (the three
    // rows of the build). The rule as it stands: taken at 7000, given up on the next think.
    let profile = AiProfile {
        aggro: beast().aggro.map(|a| ro_content::AggroTrigger {
            distance_cm: 10_000.0,
            ..a
        }),
        ..beast()
    };
    assert!(profile.aggro_exceeds_give_up());
    let (mut w, npc, home) = one(profile);
    let p = w.add_player(1, east(home, 7000.0));
    assert!(w.run_until(SCAN + TICK, |w| engaged_with(&w.npc(npc).ai, p)));
    assert!(matches!(w.npc(npc).ai, AiState::Chase { .. }));
    assert!(w.run_until(SCAN + TICK, |w| w.target(npc).is_none()));
    assert!(
        matches!(w.npc(npc).ai, AiState::Return { .. }),
        "{:?}",
        w.npc(npc).ai
    );
    // It returns home without taking the player on the way.
    assert!(w.run_until(secs(2), |w| {
        assert_eq!(w.target(npc), None);
        matches!(w.npc(npc).ai, AiState::Idle { .. })
    }));
    assert_eq!(w.npc(npc).unit.position, home);
}

#[test]
fn monster_beyond_its_slot_distance_returns_home() {
    let profile = AiProfile {
        give_up: Some(GiveUp {
            distance_cm: 20_000.0,
            to: EnumBehaviorType::Idle,
        }),
        leash_cm: Some(3000),
        ..beast()
    };
    let (mut w, npc, home) = one(profile);
    let away = east(home, 3100.0);
    w.place_npc(npc, away);
    let p = w.add_player(1, east(away, 300.0));
    assert!(w.run_until(SCAN + TICK, |w| engaged_with(&w.npc(npc).ai, p)));
    // Beyond its slot distance from the spawn point: it returns on the next think.
    assert!(w.run_until(SCAN + TICK, |w| w.target(npc).is_none()));
    assert!(
        matches!(w.npc(npc).ai, AiState::Return { .. }),
        "{:?}",
        w.npc(npc).ai
    );
    let home_again = w.run_until(secs(6), |w| matches!(w.npc(npc).ai, AiState::Idle { .. }));
    assert!(home_again, "{:?}", w.npc(npc).ai);
    assert_eq!(w.npc(npc).unit.position, home);
}

#[test]
fn returning_monster_does_not_take_a_player_by_sight() {
    let profile = AiProfile {
        give_up: Some(GiveUp {
            distance_cm: 20_000.0,
            to: EnumBehaviorType::Idle,
        }),
        leash_cm: Some(3000),
        ..beast()
    };
    let (mut w, npc, home) = one(profile);
    let away = east(home, 3100.0);
    w.place_npc(npc, away);
    let p = w.add_player(1, east(away, 300.0));
    assert!(w.run_until(SCAN + TICK, |w| engaged_with(&w.npc(npc).ai, p)));
    assert!(w.run_until(SCAN + TICK, |w| matches!(
        w.npc(npc).ai,
        AiState::Return { .. }
    )));
    while matches!(w.npc(npc).ai, AiState::Return { .. }) {
        let at = w.npc(npc).unit.position;
        w.move_player(p, at + Vec3::new(0.0, 300.0, 0.0));
        w.step();
        assert_eq!(w.target(npc), None, "no take by sight on the way home");
    }
    assert_eq!(w.npc(npc).unit.position, home);
}

#[test]
fn leash_is_measured_from_the_spawn_point() {
    let profile = AiProfile {
        give_up: Some(GiveUp {
            distance_cm: 50_000.0,
            to: EnumBehaviorType::Idle,
        }),
        leash_cm: Some(3000),
        ..beast()
    };
    let mut w = World::spawned(content(
        vec![point(0, MONSTER, 1, 2000.0), point(1, MONSTER, 1, 2000.0)],
        vec![(MONSTER, profile)],
    ));
    let (keeps, leaves) = (at_slot(&w, 0), at_slot(&w, 1));
    let anchor = |w: &World, k: NpcKey| w.npc(k).memory.anchor;
    let home = |w: &World, k: NpcKey| w.npc(k).memory.home;
    for (k, n) in [(keeps, 0), (leaves, 1)] {
        assert_eq!(
            anchor(&w, k),
            position(n),
            "the anchor is the spawn point's position"
        );
        assert_eq!(
            home(&w, k),
            w.npc(k).unit.position,
            "home is the drawn placement"
        );
        assert!(
            horizontal(anchor(&w, k), home(&w, k)) > 100.0,
            "the placement must lie away from the point for the test to tell them apart"
        );
    }
    // `keeps`: 2900 from the point, beyond 3000 from its placement.
    let (a, h) = (anchor(&w, keeps), home(&w, keeps));
    let keep_at = a + (a - h).truncate().normalize().extend(0.0) * 2900.0;
    // `leaves`: 2900 from its placement, beyond 3000 from the point.
    let (a, h) = (anchor(&w, leaves), home(&w, leaves));
    let leave_at = h + (h - a).truncate().normalize().extend(0.0) * 2900.0;
    assert!(horizontal(keep_at, home(&w, keeps)) > 3000.0);
    assert!(horizontal(leave_at, anchor(&w, leaves)) > 3000.0);
    w.place_npc(keeps, keep_at);
    w.place_npc(leaves, leave_at);
    let pk = w.add_player(1, east(keep_at, 300.0));
    let pl = w.add_player(2, east(leave_at, 300.0));
    let mut leaves_took = false;
    for _ in 0..20 {
        w.step();
        leaves_took |= engaged_with(&w.npc(leaves).ai, pl);
    }
    assert!(leaves_took, "it took the player before the leash broke");
    assert!(engaged_with(&w.npc(keeps).ai, pk), "{:?}", w.npc(keeps).ai);
    assert_eq!(w.target(leaves), None);
    // It walks back to its placement, not to the point.
    assert!(w.run_until(secs(8), |w| matches!(
        w.npc(leaves).ai,
        AiState::Idle { .. }
    )));
    assert_eq!(w.npc(leaves).unit.position, home(&w, leaves));
}

#[test]
fn leash_fallback_applies_only_without_a_slot_distance() {
    let s = settings();
    assert_eq!(s.leash_fallback_cm, 8000.0);
    let neither = AiProfile {
        give_up: None,
        leash_cm: None,
        ..beast()
    };
    let give_up_only = AiProfile {
        leash_cm: None,
        ..beast()
    };
    let slot_only = AiProfile {
        give_up: None,
        ..beast()
    };
    // Cunning Harpie 11026: no AttackMelee give-up (its only element is an empty slot), a leash of
    // 11000 and an AttackRanged give-up of 4800.
    let harpie = AiProfile {
        give_up: None,
        ranged_give_up: Some(GiveUp {
            distance_cm: 4800.0,
            to: EnumBehaviorType::Idle,
        }),
        leash_cm: Some(11_000),
        ..beast()
    };
    assert_eq!(Limits::of(&neither, &s).leash_cm, Some(8000.0));
    assert_eq!(Limits::of(&give_up_only, &s).leash_cm, None);
    assert_eq!(Limits::of(&slot_only, &s).leash_cm, Some(7000.0));
    assert_eq!(Limits::of(&beast(), &s).leash_cm, Some(7000.0));
    let h = Limits::of(&harpie, &s);
    assert_eq!((h.melee_give_up_cm, h.leash_cm), (None, Some(11_000.0)));
    // An AttackRanged give-up without a ranged switch is unreachable (the monster never fights in
    // ranged mode): it is no give-up, so without a slot distance the fallback applies (review m-1).
    let ranged_only = AiProfile {
        leash_cm: None,
        ..harpie.clone()
    };
    let r = Limits::of(&ranged_only, &s);
    assert_eq!((r.ranged_give_up_cm, r.leash_cm), (None, Some(8000.0)));
    let switch = GiveUp {
        distance_cm: 900.0,
        to: EnumBehaviorType::AttackRanged,
    };
    let reachable = AiProfile {
        give_up: Some(switch),
        ranged_switch: Some(switch),
        ..ranged_only
    };
    let r = Limits::of(&reachable, &s);
    assert_eq!((r.ranged_give_up_cm, r.leash_cm), (Some(4800.0), None));
    // The order: the give-up distance first, then the leash.
    let b = Limits::of(&beast(), &s);
    assert_eq!(
        b.give_up(false, 5001.0, 7001.0),
        Some(GiveUpReason::TargetBeyond)
    );
    assert_eq!(b.give_up(false, 4999.0, 7001.0), Some(GiveUpReason::Leash));
    assert_eq!(b.give_up(false, 4999.0, 6999.0), None);

    // In the instance: the fallback leash of 8000 breaks a chase 8100 from the spawn point, not one
    // at 7900; a profile with a give-up distance but no slot distance has no leash at all.
    let mut w = World::spawned(content(
        vec![
            point(0, MONSTER, 1, 0.0),
            point(1, MONSTER, 1, 0.0),
            point(2, OTHER, 1, 0.0),
        ],
        vec![(MONSTER, neither), (OTHER, give_up_only)],
    ));
    let (beyond, inside, unleashed) = (at_slot(&w, 0), at_slot(&w, 1), at_slot(&w, 2));
    for (k, n, d) in [
        (beyond, 0, 8100.0),
        (inside, 1, 7900.0),
        (unleashed, 2, 30_000.0),
    ] {
        assert_eq!(w.npc(k).memory.anchor, position(n));
        let at = east(position(n), d);
        w.place_npc(k, at);
        let _ = w.add_player(10 + i64::from(n), east(at, 300.0));
    }
    let mut beyond_took = false;
    for _ in 0..20 {
        w.step();
        beyond_took |= w.target(beyond).is_some();
    }
    assert!(beyond_took);
    assert_eq!(w.target(beyond), None, "8100 > the fallback 8000: given up");
    assert!(w.target(inside).is_some(), "7900 < 8000: kept");
    assert!(
        w.target(unleashed).is_some(),
        "a give-up distance and no slot distance: no leash"
    );
}

#[test]
fn returning_monster_heals_to_full() {
    let (mut w, npc, home) = one(beast());
    let p = w.add_player(1, east(home, 300.0));
    assert!(w.run_until(SCAN + TICK, |w| engaged_with(&w.npc(npc).ai, p)));
    w.npc_mut(npc).unit.health = 100;
    // Lure it away from home, then outrun it.
    w.move_player(p, east(home, 3000.0));
    w.run(secs(2));
    let at = w.npc(npc).unit.position;
    assert!(horizontal(at, home) > 1000.0);
    w.move_player(p, east(at, 5100.0));
    assert!(w.run_until(SCAN + TICK, |w| matches!(
        w.npc(npc).ai,
        AiState::Return { .. }
    )));
    // Wounded all the way back; full at home (our guess, registered).
    let back = w.run_until(secs(6), |w| {
        let npc = w.npc(npc);
        if matches!(npc.ai, AiState::Return { .. }) {
            assert_eq!(npc.unit.health, 100);
        }
        matches!(npc.ai, AiState::Idle { .. })
    });
    assert!(back);
    assert_eq!(w.npc(npc).unit.position, home);
    assert_eq!(w.npc(npc).unit.health, MAX_HEALTH);
}

/// K171 (2), final review A I-2: the strikes a monster takes on its way home after a give-up are in
/// the ledger until it rests; the heal at home clears them with the pending strike, so they earn
/// neither the loot nor the experience of a later kill.
#[test]
fn strikes_on_the_way_home_are_cleared_by_the_heal() {
    let (mut w, npc, home) = one(beast());
    let p = w.add_player(1, east(home, 300.0));
    assert!(w.run_until(SCAN + TICK, |w| engaged_with(&w.npc(npc).ai, p)));
    w.move_player(p, east(home, 3000.0));
    w.run(secs(2));
    let at = w.npc(npc).unit.position;
    w.move_player(p, east(at, 5100.0));
    assert!(w.run_until(SCAN + TICK, |w| matches!(
        w.npc(npc).ai,
        AiState::Return { .. }
    )));
    w.strike(npc, p, 40);
    w.step();
    assert!(
        matches!(w.npc(npc).ai, AiState::Return { .. }),
        "vacuum guard: struck on the way home"
    );
    assert_eq!(w.npc(npc).ledger.total(), 40, "vacuum guard: recorded");
    assert!(w.run_until(secs(6), |w| matches!(w.npc(npc).ai, AiState::Idle { .. })));
    assert_eq!(w.npc(npc).unit.health, MAX_HEALTH, "vacuum guard: healed");
    assert!(w.npc(npc).ledger.is_empty());
    assert!(w.npc(npc).memory.strike.is_none());
}

#[test]
fn chasing_monster_advances_at_its_speed_each_tick() {
    let (mut w, npc, home) = one(beast());
    // A player 3000 east and 200 cm higher: chased at the AttackMelee speed, 700 cm/s.
    let target = east(home, 3000.0) + Vec3::new(0.0, 0.0, 200.0);
    let p = w.add_player(1, target);
    w.strike(npc, p, 1);
    w.step();
    assert!(
        matches!(w.npc(npc).ai, AiState::Chase { .. }),
        "{:?}",
        w.npc(npc).ai
    );
    w.step();
    let a = w.npc(npc).unit.position;
    w.step();
    let b = w.npc(npc).unit.position;
    let r = rounding(home);
    assert!((horizontal(a, b) - 35.0).abs() <= r, "{a} → {b}");
    // It faces the way it moves (east: yaw 0) with its velocity, and its height blends toward the
    // target's in proportion to the way covered.
    let npc_ref = w.npc(npc);
    assert!(npc_ref.unit.yaw_deg.abs() <= r);
    let v = npc_ref.unit.motion.velocity.unwrap();
    let speed_rounding = 2.0 * r / TICK.as_secs_f32();
    assert!(
        (v.truncate().length() - 700.0).abs() <= speed_rounding,
        "{v}"
    );
    assert!(b.z > a.z && b.z < target.z);
    // It stops at its melee distance (500) and attacks.
    assert!(w.run_until(secs(6), |w| matches!(w.npc(npc).ai, AiState::Attack { .. })));
    let at = w.npc(npc).unit.position;
    assert!(horizontal(at, target) <= 500.0);
    assert_eq!(w.npc(npc).unit.motion.velocity, None, "an attacker stands");
}

#[test]
fn monster_with_a_ranged_switch_fights_from_its_ranged_distance() {
    // The 10 rows with an AttackMelee give-up of 8000 → Idle and 900 → AttackRanged: the 900
    // switch is the nearer trigger; the AttackRanged configuration then gives up beyond 8000.
    let switch = GiveUp {
        distance_cm: 900.0,
        to: EnumBehaviorType::AttackRanged,
    };
    let profile = AiProfile {
        give_up: Some(switch),
        ranged_switch: Some(switch),
        ranged_give_up: Some(GiveUp {
            distance_cm: 8000.0,
            to: EnumBehaviorType::Idle,
        }),
        ranged_distance_cm: 1000.0,
        ..beast()
    };
    let (mut w, npc, home) = one(profile);
    let p = w.add_player(1, east(home, 300.0));
    assert!(w.run_until(SCAN + TICK, |w| matches!(
        w.npc(npc).ai,
        AiState::Attack { .. }
    )));
    assert!(!w.npc(npc).memory.ranged);
    // At 950 (beyond the switch, inside the ranged distance): it attacks from where it stands.
    w.move_player(p, east(home, 950.0));
    w.run(SCAN + TICK);
    assert!(w.npc(npc).memory.ranged);
    assert!(
        matches!(w.npc(npc).ai, AiState::Attack { .. }),
        "{:?}",
        w.npc(npc).ai
    );
    assert_eq!(w.npc(npc).unit.position, home);
    // At 6000: chased at the AttackRanged speed, not given up (the melee trigger is a switch).
    w.move_player(p, east(home, 6000.0));
    w.run(SCAN + TICK);
    assert!(engaged_with(&w.npc(npc).ai, p), "{:?}", w.npc(npc).ai);
    // Beyond the AttackRanged give-up of 8000: it gives up.
    let at = w.npc(npc).unit.position;
    w.move_player(p, east(at, 8100.0));
    assert!(w.run_until(SCAN + TICK, |w| w.target(npc).is_none()));
}

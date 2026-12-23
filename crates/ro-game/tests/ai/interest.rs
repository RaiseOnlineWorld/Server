//! The AI with interest management on, as development and production run it (review I-3): the
//! scans read the players from the interest grid (`ai::scan`'s grid branch: the query radius, the
//! filter to players, a player filed and refiled as it joins and moves).

use super::*;
use metrics_exporter_prometheus::PrometheusBuilder;

/// One Stationary body of `profile` at point 0 in a world with interest management.
fn one_with_interest(profile: AiProfile) -> (World, NpcKey, Vec3) {
    let mut w = World::with_interest(
        content(vec![point(0, MONSTER, 1, 0.0)], vec![(MONSTER, profile)]),
        21,
    );
    w.tick_at(FIRST_DELAY);
    let npc = w.the_npc();
    let home = w.npc(npc).unit.position;
    assert!(w.instance.view().interest_grid().is_some());
    (w, npc, home)
}

#[test]
fn aggressive_monster_takes_a_player_from_the_interest_grid() {
    let (mut w, npc, home) = one_with_interest(beast());
    // Home (x = -200000) is the lower edge of grid cell -25 (cells of 8000 cm); 1000 cm west is
    // cell -26, outside the 500 cm trigger.
    let p = w.add_player(1, east(home, -1000.0));
    w.run(secs(1));
    assert_eq!(w.target(npc), None, "1000 cm: outside the 500 cm trigger");
    // The move refiles the player from cell -26 into cell -25; the next think takes it.
    w.move_player(p, east(home, 400.0));
    assert!(w.run_until(SCAN + TICK, |w| engaged_with(&w.npc(npc).ai, p)));
    // Beyond the give-up distance (5000 cm): given up.
    w.move_player(p, east(home, 5100.0));
    assert!(w.run_until(SCAN + TICK, |w| w.target(npc).is_none()));
}

#[test]
fn activity_gate_reads_the_interest_grid() {
    let recorder = PrometheusBuilder::new().build_recorder();
    let handle = recorder.handle();
    metrics::with_local_recorder(&recorder, || {
        let scans = || sample(&handle.render(), "ro_ai_scans_total", &[]).unwrap();
        let (mut w, _npc, home) = one_with_interest(beast());
        // The gate radius: give-up 5000 + margin 4800 = 9800 cm.
        let p = w.add_player(1, east(home, 9810.0));
        w.run(secs(1));
        let outside = scans();
        w.run(secs(1));
        assert_eq!(scans(), outside, "10 cm outside the gate radius: no scan");
        // 10 cm inside it, in the next grid cell (-24; the query covers every cell the radius
        // overlaps).
        w.move_player(p, east(home, 9790.0));
        w.run(secs(1));
        assert!(scans() > outside, "inside the gate radius: the scan runs");
    });
}

#[test]
fn monster_retakes_an_attacker_from_its_ledger_with_interest_on() {
    // A passive monster whose target died takes again a living attacker of its ledger inside its
    // consideration radius (3500), with the players filed in the grid.
    let (mut w, npc, home) = one_with_interest(passive());
    let a = w.add_player(1, east(home, 300.0));
    let b = w.add_player(2, east(home, -2000.0));
    w.strike(npc, b, 10);
    w.step();
    assert!(engaged_with(&w.npc(npc).ai, b));
    w.strike(npc, a, 10);
    w.run(SCAN);
    w.move_player(b, east(home, -2500.0));
    let now = w.clock.now();
    let target = w.target(npc).unwrap();
    let UnitRef::Player(current) = target else {
        panic!("{target:?}");
    };
    w.instance.player_mut(current).unwrap().unit.life = ro_game::unit::Life::Dead { since: now };
    let other = if current == a { b } else { a };
    assert!(w.run_until(SCAN + TICK, |w| engaged_with(&w.npc(npc).ai, other)));
}

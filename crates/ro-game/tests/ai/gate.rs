//! The activity gate (D-6), the random phase of the first thinks (also after a pass without
//! players) and the fixed-buffer pass.

use std::collections::BTreeMap;

use super::*;
use metrics_exporter_prometheus::PrometheusBuilder;

#[test]
fn monster_far_from_every_player_does_not_scan_but_still_returns() {
    let recorder = PrometheusBuilder::new().build_recorder();
    let handle = recorder.handle();
    metrics::with_local_recorder(&recorder, || {
        let id = "instance_id=\"1\"";
        let scans = || sample(&handle.render(), "ro_ai_scans_total", &[id]).unwrap();
        let active = || sample(&handle.render(), "ro_ai_active_npcs", &[id]).unwrap();
        let (mut w, npc, home) = one(beast());
        let p = w.add_player(1, east(home, 300.0));
        assert!(w.run_until(SCAN + TICK, |w| engaged_with(&w.npc(npc).ai, p)));
        // Lure it away from home.
        w.move_player(p, east(home, 3000.0));
        w.run(secs(2));
        let at = w.npc(npc).unit.position;
        assert!(horizontal(at, home) > 1000.0);
        // The player leaves far beyond the gate radius (give-up 5000 + margin 4800 = 9800): the
        // monster gives up and still walks home, though no player is near.
        w.move_player(p, east(home, 30_000.0));
        assert!(w.run_until(SCAN + TICK, |w| matches!(
            w.npc(npc).ai,
            AiState::Return { .. }
        )));
        assert_eq!(active(), 1.0, "a returning monster is active");
        assert!(w.run_until(secs(6), |w| matches!(w.npc(npc).ai, AiState::Idle { .. })));
        assert_eq!(
            w.npc(npc).unit.position,
            home,
            "it returned without a player near"
        );
        // At rest with no player near: no scan, not active.
        let before = scans();
        w.run(secs(2));
        assert_eq!(scans(), before, "the gate is closed: no acquire scan");
        assert_eq!(active(), 0.0);
        // A player inside the gate radius but outside the 500 cm trigger: the scan runs (and finds
        // nobody).
        w.move_player(p, east(home, 9000.0));
        w.run(secs(1));
        assert!(scans() > before, "the gate is open: the acquire scan runs");
        assert_eq!(active(), 1.0);
        assert_eq!(w.target(npc), None);
    });
}

#[test]
fn instance_without_players_skips_the_ai() {
    let recorder = PrometheusBuilder::new().build_recorder();
    let handle = recorder.handle();
    metrics::with_local_recorder(&recorder, || {
        let (mut w, npc, _home) = one(beast());
        w.run(secs(2));
        let rendered = handle.render();
        assert_eq!(
            sample(&rendered, "ro_ai_thinks_total", &[]),
            Some(0.0),
            "{rendered}"
        );
        assert_eq!(w.npc(npc).memory.next_think_at, None, "never thought");
    });
}

#[test]
fn first_thinks_after_spawn_are_spread_over_ticks() {
    let mut w = World::new(
        content(vec![point(0, MONSTER, 40, 0.0)], vec![(MONSTER, beast())]),
        21,
    );
    // A player far away, so the AI runs; nobody is near enough to matter.
    let _far = w.add_player(1, east(position(0), 50_000.0));
    w.tick_at(FIRST_DELAY);
    let born = w.clock.now();
    let keys = w.keys();
    assert_eq!(keys.len(), 40);
    let mut first: BTreeMap<NpcKey, Duration> = BTreeMap::new();
    for _ in 0..8 {
        w.step();
        for k in &keys {
            if w.npc(*k).memory.next_think_at.is_some() {
                first.entry(*k).or_insert(w.clock.now() - born);
            }
        }
    }
    assert_eq!(
        first.len(),
        40,
        "every body thought within the first interval"
    );
    assert!(first.values().all(|d| *d <= SCAN + TICK), "{first:?}");
    let mut per_tick: BTreeMap<Duration, usize> = BTreeMap::new();
    for d in first.values() {
        *per_tick.entry(*d).or_default() += 1;
    }
    assert!(
        per_tick.len() >= 5,
        "spread over the ticks of one interval: {per_tick:?}"
    );
    assert!(per_tick.values().all(|n| *n <= 20), "{per_tick:?}");
}

#[test]
fn first_thinks_after_players_return_are_spread_over_ticks() {
    // The default deployment: an instance boots empty, its bodies spawn at +15 s, and the first
    // player logs in later. The pass was skipped all that time (D-6); the bodies must not all think
    // in the tick the player arrives, nor stay aligned, and the wanderers must not all set off at
    // once (HDKO's boot trap, `npcst` §2).
    let recorder = PrometheusBuilder::new().build_recorder();
    let handle = recorder.handle();
    metrics::with_local_recorder(&recorder, || {
        let thinks = || sample(&handle.render(), "ro_ai_thinks_total", &[]).unwrap();
        let wanderer = AiProfile {
            aggro: None,
            wander: ro_content::Wander {
                kind: EnumIdleType::RandomLocation,
                radius_cm: 1500.0,
                delay: RawAiDelay(5.0),
            },
            ..beast()
        };
        let mut w = World::new(
            content(
                vec![point(0, MONSTER, 40, 0.0), point(1, OTHER, 30, 0.0)],
                vec![(MONSTER, beast()), (OTHER, wanderer)],
            ),
            21,
        );
        w.tick_at(FIRST_DELAY);
        assert_eq!(w.keys().len(), 70);
        // A minute with no player: no AI pass at all.
        w.tick_at(secs(75));
        assert_eq!(thinks(), 0.0);
        let _p = w.add_player(1, east(position(0), 200_000.0));
        // The thinks of the first interval after the arrival, tick by tick.
        let mut per_tick = Vec::new();
        let mut before = thinks();
        for _ in 0..7 {
            w.step();
            let now = thinks();
            per_tick.push(now - before);
            before = now;
        }
        let total: f64 = per_tick.iter().sum();
        assert!(total >= 70.0, "every body thought once: {per_tick:?}");
        assert!(
            per_tick.iter().filter(|n| **n > 0.0).count() >= 5,
            "spread over the ticks of one interval: {per_tick:?}"
        );
        assert!(per_tick.iter().all(|n| *n <= 35.0), "{per_tick:?}");
        // The wanderers set off over one pause (5 s), not in one tick.
        let wanderers: Vec<NpcKey> = w
            .keys()
            .into_iter()
            .filter(|k| w.npc(*k).template == OTHER)
            .collect();
        let mut started: BTreeMap<NpcKey, Duration> = BTreeMap::new();
        for _ in 0..(6_000 / 50) {
            w.step();
            for k in &wanderers {
                if matches!(w.npc(*k).ai, AiState::Wander { .. }) {
                    started.entry(*k).or_insert(w.elapsed());
                }
            }
        }
        assert_eq!(started.len(), 30, "every wanderer set off within a pause");
        let mut per_start: BTreeMap<Duration, usize> = BTreeMap::new();
        for at in started.values() {
            *per_start.entry(*at).or_default() += 1;
        }
        assert!(per_start.len() >= 10, "{per_start:?}");
        assert!(per_start.values().all(|n| *n <= 5), "{per_start:?}");
    });
}

#[test]
fn idle_pass_proposes_one_effect_per_think_into_a_fixed_buffer() {
    // 50 Stationary idle monsters with a player inside their gate radius (every think scans), the
    // AI pass run into a buffer of fixed capacity: the pass never grows it, every think of an idle
    // body proposes one effect (its state), and the bodies stand. The heap itself is measured by the
    // `ai_alloc` binary (`dhat`).
    let mut w = World::spawned(content(
        vec![point(0, MONSTER, 50, 0.0)],
        vec![(MONSTER, beast())],
    ));
    let _p = w.add_player(1, east(position(0), 6000.0));
    w.run(secs(2));
    let keys = w.keys();
    assert_eq!(keys.len(), 50);
    let mut out: Vec<ro_game::effect::Effect> = Vec::with_capacity(64);
    let capacity = out.capacity();
    let mut thinks = 0;
    for _ in 0..40 {
        out.clear();
        let now = w.clock.now() + TICK;
        let stats = ro_game::ai::tick(&w.instance.view(), now, &mut out);
        assert_eq!(out.capacity(), capacity, "the pass did not grow its buffer");
        assert_eq!(out.len(), usize::try_from(stats.thinks).unwrap());
        assert_eq!(stats.scans, stats.thinks, "every idle think scanned");
        thinks += stats.thinks;
        w.step();
    }
    assert!(
        thinks >= 50 * 5,
        "each body thought about every 300 ms: {thinks}"
    );
    for k in &keys {
        assert!(matches!(w.npc(*k).ai, AiState::Idle { .. }));
        assert_eq!(w.npc(*k).unit.position, position(0));
    }
}

#[test]
fn think_phase_is_kept_across_a_skipped_tick() {
    // A body thinks on its own grid, first think + k × 300 ms, however late a tick comes: a think
    // seen 20 ms after its due time is followed by one 280 ms later, not 300 ms (review n-1).
    // Bodies spawned in the same tick stay apart, also when a tick is skipped.
    let mut w = World::spawned(content(
        vec![point(0, MONSTER, 6, 0.0)],
        vec![(MONSTER, beast())],
    ));
    let _far = w.add_player(1, east(position(0), 200_000.0));
    let keys = w.keys();
    // The first think of each body sets its grid.
    assert!(w.run_until(SCAN + TICK, |w| {
        keys.iter()
            .all(|k| w.npc(*k).memory.next_think_at.is_some())
    }));
    let grid: Vec<Instant> = keys
        .iter()
        .map(|k| w.npc(*k).memory.next_think_at.unwrap())
        .collect();
    let mut late = 0;
    let mut thinks = 0;
    for round in 0..60 {
        // Every fifth tick comes 100 ms after the last (a skipped tick).
        let step = if round % 5 == 4 { TICK * 2 } else { TICK };
        let before: Vec<Option<Instant>> = keys
            .iter()
            .map(|k| w.npc(*k).memory.next_think_at)
            .collect();
        let at = w.elapsed() + step;
        w.tick_at(at);
        let now = w.clock.now();
        for (i, k) in keys.iter().enumerate() {
            let next = w.npc(*k).memory.next_think_at.unwrap();
            if Some(next) != before[i] {
                thinks += 1;
                // It thought at `now`, past its due time: count how late.
                late += usize::from(before[i].is_some_and(|due| now > due));
                let offset = (next - grid[i]).as_nanos();
                assert_eq!(
                    offset % SCAN.as_nanos(),
                    0,
                    "body {i} left its grid at round {round}"
                );
            }
        }
    }
    assert!(thinks >= 6 * 8, "{thinks}");
    assert!(
        late > 0,
        "some thinks came late, so `now + interval` would have drifted"
    );
}

#[test]
fn wanderer_with_a_pause_shorter_than_a_think_still_wanders() {
    // A pause of 0.1 s against a think interval of 0.3 s: every due wander is noticed up to one
    // think late. Measured from the pause alone, it would count as missed and be re-drawn at every
    // think, and the body would never wander again (review n-2).
    let wanderer = AiProfile {
        aggro: None,
        wander: ro_content::Wander {
            kind: EnumIdleType::RandomLocation,
            radius_cm: 300.0,
            delay: RawAiDelay(0.1),
        },
        ..beast()
    };
    let (mut w, npc, _home) = one(wanderer);
    let _far = w.add_player(1, east(position(0), 200_000.0));
    let mut starts = 0;
    let mut wandering = false;
    for _ in 0..(10_000 / 50) {
        w.step();
        let now_wandering = matches!(w.npc(npc).ai, AiState::Wander { .. });
        starts += usize::from(now_wandering && !wandering);
        wandering = now_wandering;
    }
    assert!(starts >= 4, "it set off {starts} times in 10 s");
}

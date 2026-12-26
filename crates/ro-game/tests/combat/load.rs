//! Phase 7 Task 33 (acceptance): the tick time with 50 rooms and with 500 players in one instance (the castle war's
//! crowd). Each test prints its numbers (to stderr: `--no-capture` shows them) and holds the spec's criterion (§1,
//! K13): the p99 of an instance's tick stays below the tick period. The castle war itself is not built (Task 23a), so its crowd is 500 players who hit each
//! other in one place; a room is an instance of 10 such players.
//!
//! The work of one tick is measured as the apply of its hits plus the tick itself, on the test's thread, in the
//! test build (not optimised): a stricter run than the server's.

use std::time::{Duration, Instant};

use ro_game::combat::DamageKind;
use ro_game::effect::Effect;
use ro_game::unit::{PlayerId, UnitRef};

use crate::world::{MAX_HEALTH, TICK, World, content};

/// Ticks measured per instance.
const TICKS: usize = 200;
/// Every player sits within this many centimetres east of the monster: one crowd.
const SPREAD_CM: f32 = 3_000.0;

/// An instance with `players` players, each hitting the next one for 1 every tick.
fn crowd(players: usize, seed: u64) -> (World, Vec<PlayerId>) {
    let mut w = World::new(content(MAX_HEALTH), seed);
    let count = i64::try_from(players).unwrap();
    let ids = (0..count)
        .map(|c| {
            let east = SPREAD_CM * (c as f32) / (count as f32);
            w.add_player(c + 1, east)
        })
        .collect();
    (w, ids)
}

/// One tick of `w`: the hits of its players, applied, then the tick. Returns the time it took.
fn hit_and_tick(w: &mut World, ids: &[PlayerId]) -> Duration {
    let hits: Vec<Effect> = ids
        .iter()
        .zip(ids.iter().cycle().skip(1))
        .map(|(from, to)| Effect::Damage {
            from: UnitRef::Player(*from),
            to: UnitRef::Player(*to),
            amount: 1,
            kind: DamageKind::Basic,
            magic: None,
        })
        .collect();
    let began = Instant::now();
    w.apply(hits);
    w.step();
    began.elapsed()
}

/// p50, p99 and the longest of `times`.
fn spread(mut times: Vec<Duration>) -> (Duration, Duration, Duration) {
    times.sort();
    let at = |percent: usize| times[(times.len() * percent / 100).min(times.len() - 1)];
    (at(50), at(99), times[times.len() - 1])
}

#[test]
fn five_hundred_players_in_one_instance_tick_within_the_period() {
    let (mut w, ids) = crowd(500, 7);
    assert_eq!(w.instance.players().count(), 500, "vacuum guard");
    let times: Vec<Duration> = (0..TICKS).map(|_| hit_and_tick(&mut w, &ids)).collect();
    let (p50, p99, max) = spread(times);
    eprintln!(
        "500 players, {TICKS} ticks: p50 {p50:?}, p99 {p99:?}, max {max:?} (period {TICK:?})"
    );
    assert!(p99 < TICK, "p99 {p99:?} reaches the tick period {TICK:?}");
}

#[test]
fn fifty_rooms_tick_within_the_period() {
    const ROOMS: u64 = 50;
    const PLAYERS: usize = 10;
    let mut rooms: Vec<(World, Vec<PlayerId>)> = (0..ROOMS).map(|n| crowd(PLAYERS, n)).collect();
    let mut times = Vec::with_capacity(TICKS * rooms.len());
    let mut rounds = Vec::with_capacity(TICKS);
    for _ in 0..TICKS {
        let mut round = Duration::ZERO;
        for (w, ids) in &mut rooms {
            let took = hit_and_tick(w, ids);
            round += took;
            times.push(took);
        }
        rounds.push(round);
    }
    assert_eq!(times.len(), TICKS * 50, "vacuum guard");
    let (p50, p99, max) = spread(times);
    let (round_p50, round_p99, round_max) = spread(rounds);
    eprintln!(
        "50 rooms of {PLAYERS}, {TICKS} ticks each: a room's tick p50 {p50:?}, p99 {p99:?}, max {max:?}; \
         the 50 on one thread p50 {round_p50:?}, p99 {round_p99:?}, max {round_max:?} (period {TICK:?})"
    );
    assert!(
        p99 < TICK,
        "a room's p99 {p99:?} reaches the tick period {TICK:?}"
    );
}

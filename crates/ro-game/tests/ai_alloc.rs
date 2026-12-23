//! The monster AI's pass costs no heap allocation for idle bodies (plan Phase 3 Task 21, D-6,
//! R-RUST-7; review I-2): the heap is counted with `dhat`, whose allocator this binary installs
//! (the global allocator covers the whole binary, so the test has a binary of its own). Only the
//! AI pass (`ro_game::ai::tick`) is measured, never the rest of the tick.
//!
//! `dhat` counts the blocks of every thread of the process. libtest's main thread files the test it
//! has just spawned in its own tables (the running-test map, the timeout queue, its first channel
//! wait) while the test's thread already runs, so the first instants of a test can see blocks that
//! are not the test's. The test therefore waits until the process is quiet before it measures
//! anything (`wait_until_quiet`); every count after that stays strict.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;

#[path = "common/mod.rs"]
mod common;

#[path = "ai/world.rs"]
mod world;

use world::*;

/// What a series of AI passes did: the heap blocks they allocated, the thinks and the acquire scans
/// they ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Passes {
    blocks: u64,
    thinks: u32,
    scans: u32,
}

/// Runs `ticks` AI passes into `out` (one tick of the world after each, outside the measurement).
fn passes(w: &mut World, out: &mut Vec<ro_game::effect::Effect>, ticks: u32) -> Passes {
    let mut counted = Passes::default();
    for _ in 0..ticks {
        out.clear();
        let now = w.clock.now() + TICK;
        let before = dhat::HeapStats::get().total_blocks;
        let stats = ro_game::ai::tick(&w.instance.view(), now, out);
        let after = dhat::HeapStats::get().total_blocks;
        counted.blocks += after - before;
        counted.thinks += stats.thinks;
        counted.scans += stats.scans;
        w.step();
    }
    counted
}

/// How long a probe window waits for a block from another thread.
const QUIET_WINDOW: Duration = Duration::from_millis(10);

/// The longest the process may take to fall quiet.
const QUIET_LIMIT: Duration = Duration::from_secs(5);

/// Waits until no thread of the process allocates any more: two probes one [`QUIET_WINDOW`] apart
/// see the same block count, three windows in a row (at most [`QUIET_LIMIT`]).
fn wait_until_quiet() {
    let started = std::time::Instant::now();
    let mut quiet_windows = 0;
    while quiet_windows < 3 {
        let before = dhat::HeapStats::get().total_blocks;
        std::thread::sleep(QUIET_WINDOW);
        let after = dhat::HeapStats::get().total_blocks;
        quiet_windows = if after == before {
            quiet_windows + 1
        } else {
            0
        };
        assert!(
            started.elapsed() < QUIET_LIMIT,
            "another thread keeps allocating: the counts below would not be the AI pass's"
        );
    }
}

#[test]
fn idle_npcs_cost_no_allocation_per_tick() {
    let _profiler = dhat::Profiler::builder().testing().build();
    wait_until_quiet();
    // The probe itself allocates nothing.
    let a = dhat::HeapStats::get().total_blocks;
    let b = dhat::HeapStats::get().total_blocks;
    assert_eq!(b - a, 0, "HeapStats::get allocates");

    let mut w = World::spawned(content(
        vec![point(0, MONSTER, 50, 0.0)],
        vec![(MONSTER, beast())],
    ));
    assert_eq!(w.keys().len(), 50);
    // The pass's buffer is the instance's, reused every tick; here one sized once.
    let mut out = Vec::with_capacity(256);

    // Monsters present, no player: the pass is skipped.
    let run = passes(&mut w, &mut out, 40);
    assert_eq!(run, Passes::default());

    // A player far outside every activity range (200 km): every body thinks, none scans.
    let p = w.add_player(1, east(position(0), 200_000.0));
    w.run(secs(1));
    let run = passes(&mut w, &mut out, 40);
    assert!(
        run.thinks >= 50 * 5,
        "each body thought about every 300 ms: {run:?}"
    );
    assert_eq!(run.scans, 0, "{run:?}");
    assert_eq!(run.blocks, 0, "idle thinks allocated: {run:?}");

    // A player inside their activity range but outside their 500 cm trigger: every think scans.
    w.move_player(p, east(position(0), 6000.0));
    w.run(secs(1));
    let run = passes(&mut w, &mut out, 40);
    assert!(run.scans >= 50 * 5, "every think scanned: {run:?}");
    assert_eq!(run.blocks, 0, "scanning thinks allocated: {run:?}");
    for k in w.keys() {
        assert!(matches!(w.npc(k).ai, AiState::Idle { .. }));
    }

    // The same with interest management on, as development and production run it: the scans
    // read the players from the interest grid (`InterestGrid::candidates`).
    let mut w = World::with_interest(
        content(vec![point(0, MONSTER, 50, 0.0)], vec![(MONSTER, beast())]),
        21,
    );
    w.tick_at(FIRST_DELAY);
    assert!(w.instance.view().interest_grid().is_some());
    let _p = w.add_player(1, east(position(0), 6000.0));
    w.run(secs(1));
    let run = passes(&mut w, &mut out, 40);
    assert!(run.scans >= 50 * 5, "every think scanned the grid: {run:?}");
    assert_eq!(run.blocks, 0, "grid scans allocated: {run:?}");
}

//! The pre-registered parity tests of Phase 3 that wait for a registered sample (plan Task 34;
//! K134, K141, K161, K167; R-TEST-2/3/5): P-DMG (§8.3), P-HIT (§8.4), P-EXP per kill (§8.5),
//! P-REG (§8.6), P-DROP (§8.7), P-GOLD (§8.8) and the §8.11 guard. They form the `parity` category
//! (controller's ruling on Task 34): `ci.ps1 -Scope parity` (`ci.sh --scope parity`) runs them at
//! the phase acceptance (Task 42), never `all`, `affected` or `full` (the default nextest profile
//! leaves this binary out). They are not ignored and never skip: whenever the category runs, a test
//! whose sample is short fails at its vacuum guard, after checking every sample that exists. Each
//! test's documentation names what it waits for; `docs/phase-3/parity.md` lists them.
//!
//! Run by hand: `cargo nextest run --profile parity`. `RO_TEST_DB_URL` is mandatory (the stored
//! rows; missing: red, never skipped).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::print_stdout,
    reason = "test code; each test prints its statistics for parity.md"
)]

#[path = "common/mod.rs"]
mod common;
#[path = "support/dealt.rs"]
mod dealt;
#[path = "support/drop.rs"]
mod drop;
#[path = "common/item_rows.rs"]
mod item_rows;
#[path = "support/model.rs"]
mod model;
#[path = "support/ports.rs"]
mod ports;
#[path = "support/profiles.rs"]
mod profiles;
#[path = "support/recorded.rs"]
mod recorded;
#[path = "support/registered.rs"]
mod registered;
#[path = "magic/rows.rs"]
#[allow(
    dead_code,
    reason = "the parity tests use one skill of the shared rows"
)]
mod rows;
#[path = "support/samples.rs"]
mod samples;
#[path = "support/stats.rs"]
mod stats;

#[path = "parity/damage.rs"]
mod damage;
#[path = "parity/loot.rs"]
mod loot;
#[path = "parity/progression.rs"]
mod progression;

use registered::{EXISTING_BOUNDS, HELD_OUT, K1, N1, N2, N3, R1};

/// The §8.11 vacuum guard: every registered sample is compared.
///
/// Waits for every sample the other tests of this binary wait for.
#[test]
fn parity_compares_at_least_the_registered_samples() {
    let (n1, n2) = recorded::tested_group_counts();
    let (r1_hp, r1_mp) = recorded::sitting_tick_counts();
    let counts = [
        ("N1 R hits", n1, N1),
        ("N2 S1 hits", n2, N2),
        ("N3 hits taken", recorded::hits_taken_count(), N3),
        ("K1 kills", recorded::m1_kill_count(), K1),
        ("R1 HP ticks", r1_hp, R1),
        ("R1 MP ticks", r1_mp, R1),
        ("held-out kills", recorded::held_out_count(), HELD_OUT),
        (
            "existing lower bounds",
            recorded::existing_bound_count(),
            EXISTING_BOUNDS,
        ),
    ];
    let short: Vec<String> = counts
        .iter()
        .filter(|(_, got, need)| got < need)
        .map(|(what, got, need)| format!("{what}: {got} < {need}"))
        .collect();
    for (what, got, need) in &counts {
        println!("§8.11 {what}: {got} of {need}");
    }
    assert!(short.is_empty(), "vacuum (§8.11): {}", short.join("; "));
}

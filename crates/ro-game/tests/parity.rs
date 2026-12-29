//! The pre-registered parity tests of Phase 3 that run on today's recordings (plan Task 34; K33,
//! K134, K141, K142, K161, K167; spec §18.3; R-TEST-3/4/5): P-LB (§8.9) and the death check of
//! P-EXP (§8.5), with the unit tests of the statistics, the draw enumeration and P-DROP's model.
//! The tests that wait for a registered sample are the `parity` category
//! (`tests/parity_acceptance.rs`, run at the phase acceptance through `ci.ps1 -Scope parity`). The
//! results and the readings are in `docs/phase-3/parity.md`.
//!
//! **The model is the port** (K141, formula amendment F16): every test runs the production code on
//! the session's inputs (`support/ports.rs`); only what has no client body is fitted, and the fitted
//! values are the stored `npc_stat` rows of Task 35 (K161), read from a migrated test database
//! (`support/profiles.rs`). A disagreement is a finding about the port, its inputs or a compiled
//! tunable, never a wider threshold (R-TEST-4).
//!
//! `RO_TEST_DB_URL` is mandatory (db category: the stored rows; missing: red, never skipped).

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

#[path = "parity/death.rs"]
mod death;
#[path = "parity/deterministic_damage.rs"]
mod deterministic_damage;
#[path = "parity/lower_bounds.rs"]
mod lower_bounds;
#[path = "parity/unit_drop.rs"]
mod unit_drop;
#[path = "parity/unit_model.rs"]
mod unit_model;
#[path = "parity/unit_profiles.rs"]
mod unit_profiles;
#[path = "parity/unit_samples.rs"]
mod unit_samples;
#[path = "parity/unit_stats.rs"]
mod unit_stats;

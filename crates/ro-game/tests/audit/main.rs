//! The skill audit (`ro_game::audit`, Phase 4 Task 38a, K224) against the engine. The audit asks the
//! functions a cast uses; the facts no pure function can tell are bound here to a running instance: a
//! test fails when the engine starts to do something the audit still calls inert, and the other way.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

#[path = "../common/mod.rs"]
mod common;
#[path = "../magic/harness.rs"]
#[allow(dead_code)]
mod harness;
#[path = "../common/item_rows.rs"]
mod item_rows;
#[path = "../magic/rows.rs"]
#[allow(dead_code)]
mod rows;
#[path = "../combat/world.rs"]
#[allow(dead_code)]
mod world;

mod behaviour;
mod parts;

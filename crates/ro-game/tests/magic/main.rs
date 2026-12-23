//! The magic engine (plan Phase 3 Tasks 25, 25b; K141): the ports of the client's skill legs, release
//! costs and reach against the specifications' worked examples (`docs/phase-3/formulas-skill-damage.md` =
//! `fsd`, `formulas-attack-defence.md` = `fad`), and the cast flow through a hand-ticked instance at
//! 20 Hz with an injected clock and a seeded RNG (R-ARCH-8). No database, no fixture.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "test code"
)]

#[path = "../common/mod.rs"]
mod common;
#[path = "../common/item_rows.rs"]
mod item_rows;
#[path = "../common/remote.rs"]
mod remote;
#[path = "../common/ue_client.rs"]
mod ue_client;
#[path = "../combat/world.rs"]
#[allow(dead_code)]
mod world;
#[path = "../common/zone_join.rs"]
mod zone_join;

mod active;
mod areas;
mod arrows;
mod bolts;
mod class_skills;
mod debuffs;
mod effects;
mod flow;
mod gates;
mod harness;
mod heals_over_time;
mod item_use;
mod judge;
mod legs;
mod monster_turns;
mod monsters;
mod packs;
mod ports;
mod potions;
mod quiver;
mod records;
mod release_guards;
mod repair;
mod rest;
mod right_click;
mod rows;
mod stun;
mod type1_apply;
mod wire;

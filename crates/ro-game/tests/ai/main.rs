//! The monster AI (plan Phase 3 Task 21): aggression, the reaction to a hit (fight back, flee),
//! give-up and leash, the return with its heal, the struck interrupt, keep or switch, the damage
//! ledger, the attack and skill cadence, the pack stagger, the Family assist, the activity gate, the
//! think clock's random phase and the seeded repeatability; the guard towers (Phase 11 BATCH21-M).
//!
//! In-memory content built with each test's AI profiles and stat rows (the real snapshot's
//! `npc_stat` holds only the town NPC seeds until Task 35), a hand-ticked instance at 20 Hz with an
//! injected clock and a seeded RNG (R-ARCH-8); no database, no fixture. Tests that are not about the
//! aggro delay spawn Stationary monsters: a wander step would silently decide which pass notices a
//! player (`npcst` §2 "Traps").

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "../common/mod.rs"]
mod common;
#[path = "../common/item_rows.rs"]
mod item_rows;
// One copy of the skill rows for `skills` and `real_turns` (a file is loaded as a module once).
#[path = "../magic/rows.rs"]
#[allow(dead_code)]
mod rows;

mod aggro;
mod cadence;
mod gate;
mod give_up;
mod ground;
mod interest;
mod kinds;
mod nav;
mod pawn_attack;
mod reaction;
mod real_turns;
mod rules;
mod skills;
mod swing_skills;
mod towers;
mod world;

pub use world::*;

//! Buffs, debuffs and saved buffs (plan Phase 3 Task 28; K96, K138, K141): the buff set and its
//! exact amounts, the column choice, the inputs the ported bodies read, the speed fold and the freeze
//! slot (`model`); the type-4 landing, the expiry, the stats and the speed check through a
//! hand-ticked instance at 20 Hz with an injected clock and a seeded RNG (`flow`); the records on the
//! wire against the captures and the observers (`wire`). No database, no fixture but the golden
//! frames of `tests/golden/2026-12-04/tcp-frames.jsonl`.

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
#[path = "../magic/harness.rs"]
#[allow(dead_code)]
mod harness;
#[path = "../common/item_rows.rs"]
mod item_rows;
#[path = "../common/remote.rs"]
mod remote;
#[path = "../magic/rows.rs"]
#[allow(dead_code)]
mod rows;
#[path = "../common/ue_client.rs"]
mod ue_client;
#[path = "../combat/world.rs"]
#[allow(dead_code)]
mod world;
#[path = "../common/zone_join.rs"]
mod zone_join;

mod combat_buffs;
mod consumables;
mod flow;
mod kinds;
mod model;
mod skills;
mod speed_overlap;
mod stun_race;
mod type3_and_trigger_wire;
mod wire;

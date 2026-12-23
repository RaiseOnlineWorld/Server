//! HP and MP regeneration and sitting (plan Phase 3 Task 29; K33, K141): the port of the client's
//! `HPTimeChange` and its low-HP triggers against the worked examples of
//! `docs/phase-3/formulas-progression-loot.md` (`fpl`) §4.5 and the captured anchors (`port`); the
//! posture request, its writer, the speed model and what stands a sitter up (`posture`, with Task
//! 25's cast harness `../magic/harness.rs`); the ticks through a hand-ticked
//! instance at 20 Hz with an injected clock and a seeded RNG, against the official sitting of
//! 2026-12-12 (`flow`); the records on the wire, the owner's and the observers' (`wire`). No
//! database, no fixture.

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

mod flow;
mod port;
mod posture;
mod stance;
mod wire;

use ro_game::regen::RegenSettings;

/// The settings of the seeded mechanic rows (content `0034`; snow war off).
pub fn settings() -> RegenSettings {
    RegenSettings::new(&common::content().mechanics, false)
}

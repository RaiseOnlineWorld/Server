//! Experience, levels and points (plan Phase 3 Task 27; K33, K139, K141, K142): the ports of the
//! client's point and level bodies against the specification's vectors
//! (`docs/phase-3/formulas-progression-loot.md` = `fpl` §1.2, §1.4, §3), the kept gates of a kill's
//! experience, the official session's amounts (4692 per Mountain Harpie, 11956 per Cunning Harpie,
//! nothing from a Poisonous Rock; `official-session-mining.md` §8), the level-up loop and the level
//! cap setting (K139), the death loss (K142), the point requests, and the records through the
//! simulated engine client (`common/remote.rs`). No database, no fixture; the level rows are the
//! client's `LEVEL_UP` values (`content.level_exp`, verified K68).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

#[path = "../common/mod.rs"]
mod common;
#[path = "../common/remote.rs"]
mod remote;
#[path = "../common/ue_client.rs"]
mod ue_client;
#[path = "../common/zone_join.rs"]
mod zone_join;

mod flow;
mod harness;
mod invariant;
mod levels;
mod load;
mod options;
mod party;
mod payment;
mod ports;
mod skill_points;
mod wire;

pub use levels::{AWAKE_1, LEVEL_UP, max_exp, with_levels};

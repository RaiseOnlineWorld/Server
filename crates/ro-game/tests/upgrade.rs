//! Item upgrade (Phase 4 Task 11b; K27, K40, K141, K188, K193): the anvil, the accessories, relics and
//! Nyra, and the list of what an item needs, driven through the instance's tick with the simulated
//! engine client (`common/remote.rs`). The player is the harness's viewer, joined over UDP. The
//! persistence handle has no writer: a test reads the queued jobs and answers them itself, so it sees
//! what the client is told before and after a commit.
//!
//! **The dice.** The instance's generator is [`Dice`]: a test says which roll the next attempt draws
//! (the seed of the attempt's stream is searched for it), so an outcome is chosen, never hoped for.
//!
//! The only captured record is `ShowAnvilFx` (`wire::the_anvil_effect_is_the_captured_one`).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

#[path = "upgrade/accessory.rs"]
mod accessory;
#[path = "upgrade/announce.rs"]
mod announce;
#[path = "upgrade/anvil.rs"]
mod anvil;
#[path = "upgrade/arcstone.rs"]
mod arcstone;
#[path = "upgrade/broken_pool.rs"]
mod broken_pool;
mod common;
#[path = "upgrade/content.rs"]
mod content;
#[path = "upgrade/fixture.rs"]
mod fixture;
#[path = "upgrade/marks.rs"]
mod marks;
#[path = "upgrade/parity.rs"]
mod parity;
#[path = "upgrade/reach.rs"]
mod reach;
#[path = "upgrade/recovery.rs"]
mod recovery;
#[path = "upgrade/refusals.rs"]
mod refusals;
#[path = "common/remote.rs"]
mod remote;
#[path = "upgrade/rewindable.rs"]
mod rewindable;
#[path = "upgrade/settle.rs"]
mod settle;
#[path = "common/ue_client.rs"]
mod ue_client;
#[path = "common/never_sent.rs"]
mod unsent;
#[path = "support/upgrade_parity.rs"]
mod upgrade_parity;
#[path = "upgrade/wire.rs"]
mod wire;
#[path = "common/zone_join.rs"]
mod zone_join;

//! The magic types 5, 6, 7, 8, 9 and 18 without mounts and pets (plan Phase 3 Task 31; K138, K141):
//! cure and resurrection, the refused transformation, taunt and sleep, the teleport skills, stealth
//! and detection, placed actors, emotes and dashes, and the rows this server refuses (party warps,
//! mounts and pets), through a hand-ticked instance at 20 Hz with an injected clock and a seeded RNG
//! (R-ARCH-8) and the rows of build 2026-12-04 (`data/builds/2026-12-04/dump_ram_MAGIC*.jsonl`).
//! No database, no fixture.
//!
//! The records of a stealth (s2c 0x09 `state_tag` 7, the replicated `m_bInvisibilityType`, s2c 0x10)
//! are in `stealth_wire` (Phase 4 Task 23). `ClinetRegenePlayerWait` and a skill actor's spawn stop
//! on R-PROTO-1; the records a cast writes (s2c 0x19, 0x20) are Task 25's and tested there.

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

mod actors;
mod class_buffs;
mod class_passives;
mod class_triggers;
mod confuse;
mod control;
mod cure;
mod harness;
mod mage_priest;
mod party;
mod punished;
mod refusals;
mod reload;
mod rows;
mod skill_actors;
mod stealth;
mod stealth_wire;
mod swallowed;
mod teleport_area;
mod teleports;
mod warp;

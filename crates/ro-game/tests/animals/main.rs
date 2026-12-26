//! Mounts and pets (plan Phase 4 Task 13; `docs/phase-4/re-mount-pet.md`): the registration of a
//! mount or pet item into the animals container (`ServerPlayerAnimalExchange`), its refusals, the
//! summon and the end of a mount and a pet through their skill, the mounted speed the movement check
//! judges with, the ends the server decides (death, teleport, expiry), the pet's loot reach, and the
//! records through the simulated engine client. A hand-ticked instance at 20 Hz with an injected
//! clock (R-ARCH-8) and the rows of build 2026-12-04 (`data/builds/2026-12-04`); no database, no
//! fixture.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

#[path = "../common/mod.rs"]
mod common;
#[path = "../magic_types/harness.rs"]
#[allow(
    dead_code,
    reason = "the magic tests' harness: this binary uses part of it"
)]
mod harness;
#[path = "../common/item_rows.rs"]
mod item_rows;
#[path = "../common/remote.rs"]
mod remote;
#[path = "../magic_types/rows.rs"]
#[allow(
    dead_code,
    reason = "the magic tests' rows: this binary uses part of them"
)]
mod rows;
#[path = "../common/ue_client.rs"]
mod ue_client;
#[path = "../combat/world.rs"]
#[allow(
    dead_code,
    reason = "the combat tests' world: this binary uses part of it"
)]
mod world;
#[path = "../common/zone_join.rs"]
mod zone_join;

mod mounted;
mod punished;
mod register;
mod ride;
mod setup;
mod shop;
mod wire;

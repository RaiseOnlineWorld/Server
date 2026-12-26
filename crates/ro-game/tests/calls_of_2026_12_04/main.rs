//! Calls that client 17.0.0 (build 2026-12-17) no longer has, tested with the code of client build 2026-12-04
//! (K272 (2), docs/tools/switch-build.md section 5): the walk style (`ServerChangeLocamatif`,
//! `MultiChangeLocamatif`) and the client's deletion log (`AddDeleteItemLogCPP`). The layers of 2026-12-17 and
//! 2026-12-23 give them no index, so a client of those builds cannot send them and the code generated for them
//! cannot write them. The binary belongs to the category `build-2026-12-04` (`-Scope build-2026-12-04`).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

#[path = "../common/mod.rs"]
mod common;
#[path = "../progression/harness.rs"]
#[allow(dead_code)]
mod harness;
#[path = "../progression/levels.rs"]
#[allow(dead_code)]
mod levels;
#[path = "../common/remote.rs"]
mod remote;
#[path = "../common/ue_client.rs"]
mod ue_client;
#[path = "../common/zone_join.rs"]
mod zone_join;

mod deletion_log;
mod walk_style;

pub use levels::with_levels;

//! Load inside the process (Phase 8 Task 8, `docs/tools/ro-bench.md`): the real instance with
//! hundreds of simulated players that enter as clients do, and what each part of its tick costs.
//!
//! No socket is opened and nobody logs in from outside: this is no client. The players' packets are
//! made and read in the same process, between two ticks, and only the tick is timed.

pub mod action;
pub mod character;
pub mod client;
pub mod clock;
pub mod compare;
pub mod content;
pub mod memory;
pub mod player;
pub mod report;
pub mod run;
pub mod save_storm;
pub mod scenario;
pub mod tally;
pub mod text;
pub mod zone;

pub use run::{Options, run};

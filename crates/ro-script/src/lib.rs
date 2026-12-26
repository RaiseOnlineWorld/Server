//! The Luau host (K16, K214 (1), spec section 12): it loads the quest scripts and answers the
//! instance through `ro_game::quest::script::QuestScripts`.
//!
//! What keeps a script from hurting the tick:
//! - **Nothing to reach:** the VM has no file, network, clock, random or module function
//!   ([`library`]), and a script only collects requests (R-ARCH-11).
//! - **Work:** Luau calls an interrupt at every call and every loop turn; it stops the script after a
//!   fixed number of these steps ([`limits`]), at the same place on every machine. The injected clock is
//!   only a wide backstop. Scripts have no `pcall` and no coroutines, so nothing in Lua can catch the
//!   stop, and a stop is remembered on the Rust side all the same.
//! - **Memory:** one call may add a small amount, so no single library call (which the interrupt cannot
//!   cut) finds much to work on; the ones that could still be slow are bounded or absent.
//! - **No state left over:** every call runs its file afresh from bytecode, so not even a file-level
//!   `local` survives; globals are read-only. A VM therefore holds no script at all: the bytecode is
//!   shared by every instance.
//!
//! [`loader`] reads and checks the files once, off the tick; the result is shared by all instances.
//! [`desk`] keeps the set in use and loads it again while the server runs. [`quest`] is the host of one
//! instance, [`event`] the same for the events, in a VM of its own. [`api`] is the one table of the
//! functions a quest script may call.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod api;
pub mod desk;
pub mod error;
pub mod event;
pub mod index;
mod library;
pub mod limits;
pub mod loader;
pub mod quest;
mod report;
mod stage;
mod vm;

pub use desk::{ScriptDesk, ScriptReport};
pub use error::{Place, ScriptError};
pub use event::{EventReport, EventScriptDesk};
pub use index::QuestIndex;
pub use limits::ScriptLimits;
pub use loader::{ScriptSet, ScriptSources};
pub use quest::LuaScripts;

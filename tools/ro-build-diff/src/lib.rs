//! What a new version of the official client changes for our server (K36, `docs/tools/build-diff.md`).
//!
//! [`run`] compares two client builds in three places and gives one [`Report`], sorted by danger:
//!
//! - [`catalog`]: our protocol catalog with the layer of each build (`ro_codegen::diff`);
//! - [`content`]: the client data of the two snapshots (`ro_import::diff`);
//! - [`client_types`]: the client's own list of calls, replicated fields, structs and enums, from two
//!   UE5CEDumper dumps. It finds what our catalog does not know yet.
//!
//! [`usage`] then looks up in the repository which mapping, migration and code names what changed. What
//! could not be compared is part of the report ([`report::NotChecked`]). Nothing is written except the
//! report; no database is used.

pub mod catalog;
pub mod client_types;
pub mod content;
pub mod finding;
pub mod report;
mod run;
pub mod usage;

pub use report::{NotChecked, Report};
pub use run::{Options, run};

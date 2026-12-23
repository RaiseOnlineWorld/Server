//! Extraction of the client's game database tables (and other table-shaped containers) from minidumps
//! of the RiseOnline client. See `docs/data/ram-tables.md` for the procedure, including a new client
//! build.

pub mod anchor;
pub mod build;
mod columns;
pub mod compare;
pub mod containers;
pub mod decode;
pub mod error;
pub mod extract;
pub mod inventory;
pub mod locate;
pub mod minidump;
pub mod output;
pub mod pages;
pub mod reflect;
pub mod schema;
pub mod schema_pages;
mod sources;
pub mod sqlite_page;
pub mod ue;
pub mod value;

pub use error::{Error, Result};

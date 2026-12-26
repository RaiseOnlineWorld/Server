//! Snapshots of client data and their import into the `content` schema.
//!
//! - [`snapshot`]: `data/builds/<build>/` and its manifest
//! - [`check`]: checking the mapping files without a database (`check-mappings`)
//! - [`mapping`]: the mapping files (`docs/data/mapping/_format.md`)
//! - [`extract`]: the registry and contract of the extractors
//! - [`source`]: reading the rows of a table from the snapshot
//! - [`registry`]: registry tables and the steps that maintain them
//! - [`run_import`]: synchronizing the tables with the snapshot
//! - [`diff`]: what changed in the client data between two snapshots (`diff`, K36)
//! - [`drops`]: the drop copy into the operator tables and the report `drop_coverage` (K61, K79)
//! - [`level_spawner`]: the seed of the 14h spawn and event tables from the level export (K64, K78)
//! - [`local_values`]: event values the operator keeps outside the repository (K220 (4))
//! - [`seed`]: the development row set of the game-server tables (K116)
//! - [`game_server_rows`]: the game-server rows of a TOML file (`game-server-rows`, K116)

pub mod check;
mod db;
pub mod diff;
pub mod drops;
mod error;
pub mod extract;
pub mod game_server_rows;
pub mod ident;
mod import;
mod json;
pub mod level_spawner;
pub mod local_values;
pub mod mapping;
mod paths;
mod prepare;
pub mod quest_decisions;
pub mod registry;
mod report;
pub mod seed;
pub mod snapshot;
pub mod source;
#[cfg(feature = "test-support")]
pub mod test_support;
pub mod value;

pub use db::meta::IMPORT_LOCK_KEY;
pub use error::{CoverageProblem, ImportError, SchemaProblem};
pub use import::{ImportReport, RegistryReport, TableImport, run_import};
pub use prepare::ImportOptions;
pub use report::{
    LaterTable, NullColumn, OrphanSettings, ParityReport, PendingReference, RangeOutliers,
    ReferenceViolations, TableParity, run_report,
};

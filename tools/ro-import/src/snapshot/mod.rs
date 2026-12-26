//! Build snapshots: `data/builds/<build>/` with the source files and their `manifest.toml`.
//!
//! Only the manifest is committed. [`take_snapshot`] fills the directory from the external data
//! pipeline, [`Snapshot`] opens it for the import and checks it against the manifest.

mod dumps;
mod facts;
mod from_gamedb;
mod gamedb;
mod guard;
mod list;
mod manifest;
mod open;
mod read;
mod scan;
mod take;

pub use crate::paths::MANIFEST_FILE;
pub use from_gamedb::{
    FROM_GAMEDB_TOOL, FromGameDbOptions, FromGameDbSummary, ram_tables_from_gamedb,
};
pub use guard::snapshot_file_allowed;
pub(crate) use list::SCHEMA_TARGET;
pub use list::{
    GAMEDB_ORIGIN, GAMEDB_PREFIX, PROTOTYPE_ORIGIN, RAMTABLES_ORIGIN, RAMTABLES_PREFIX,
    SCHEMA_SOURCE, UEXPORT_ORIGIN, UEXPORT_PLANNED, default_uexport_dir,
};
pub use manifest::{FileEntry, Manifest};
pub use open::Snapshot;
pub(crate) use read::{ManifestLines, read_whole};
pub use scan::{Finding, FindingKind};
pub use take::{SnapshotOptions, SnapshotSummary, take_snapshot};

use std::path::{Path, PathBuf};

/// Why a snapshot could not be taken. The snapshot directory is unchanged then.
#[derive(Debug, thiserror::Error)]
pub enum SnapshotError {
    /// The path leads to captures with live credentials (R-SEC-1).
    #[error("{}: refused, {reason}", .path.display())]
    Forbidden { path: PathBuf, reason: &'static str },
    /// The list has files of an origin for which no root directory was given.
    #[error("no source root for `{0}`; pass --from {0}=<directory>")]
    MissingRoot(String),
    /// A root directory was given for an origin that is not in the list.
    #[error("the file list has no origin `{0}`")]
    UnknownOrigin(String),
    /// A root directory was given for a known origin that has no file in the list.
    #[error("origin `{0}` has no files in the list; do not pass --from for it")]
    NoFilesYet(String),
    /// The `ramtables` root is neither a dump directory nor a directory of them.
    #[error("{}: no ro-ramtables dump (a directory with inventory.json) found", .0.display())]
    NoDump(PathBuf),
    /// A `ramtables` dump is of another build, or its inventory cannot be read.
    #[error("ro-ramtables dump `{dump}`: build {found}, the snapshot is of build {expected}")]
    DumpBuild {
        dump: String,
        found: String,
        expected: String,
    },
    /// A listed file differs between two dumps of the build, or one of them lacks it.
    #[error("ro-ramtables dump `{dump}` differs from the taken dump in `{file}` (or lacks it)")]
    DumpsDiffer { file: String, dump: String },
    /// `ro-ramtables` wrote a listed table as `<TABLE>.check_failed.jsonl`.
    #[error("the gamedb root is no ro-gamedb export of build {expected}: it has {found}")]
    GameDbExport { found: String, expected: String },

    #[error(
        "table {table}: the database file (gamedb) and the RAM dump (ramtables) differ: {detail}"
    )]
    OriginsDiffer { table: String, detail: String },

    #[error(
        "the gamedb export and the ramtables dump share no table, so they could not be compared"
    )]
    OriginsShareNoTable,

    /// A table cannot be written from the database export in the form of the RAM dump (K340).
    #[error("table {table}: cannot be written in the form of the RAM dump: {detail}")]
    RamForm { table: String, detail: String },

    #[error("{0}: the ro-ramtables check of this table failed; fix the extraction first")]
    CheckFailed(String),
    /// A file of a dump that matches a listed pattern but is not a table (a side file).
    #[error("{0}: matches the list but is not a ro-ramtables table file")]
    NotATable(String),
    /// Two listed files would be stored under one name.
    #[error("two source files would both become `{0}`")]
    SameTarget(String),
    /// A listed file is missing.
    #[error("no file matches {0}")]
    NoMatch(String),
    /// A source file contains credentials. Kinds and counts only, never values.
    #[error("credentials in the source files, nothing was copied:\n{}", findings(.0))]
    Credentials(Vec<Finding>),
    /// The snapshot exists already.
    #[error("{} already holds a snapshot; pass --overwrite to replace it", .0.display())]
    AlreadyExists(PathBuf),
    /// The source files are not the ones of the committed manifest.
    #[error("the source files differ from the committed manifest; pass --overwrite to accept them:\n{}", .0.join("\n"))]
    DiffersFromManifest(Vec<String>),
    /// A source file changed while it was copied.
    #[error("{0} changed while the snapshot was taken")]
    SourceChanged(String),
    /// A JSONL file has a blank line.
    #[error("{file}: line {line} is blank")]
    BlankLine { file: String, line: usize },
    #[error("manifest: {0}")]
    Manifest(String),
    #[error("{}: {error}", .path.display())]
    Io {
        path: PathBuf,
        error: std::io::Error,
    },
}

impl SnapshotError {
    pub(crate) fn io(path: &Path, error: std::io::Error) -> Self {
        Self::Io {
            path: path.to_owned(),
            error,
        }
    }
}

fn findings(findings: &[Finding]) -> String {
    findings
        .iter()
        .map(|f| format!("  {f}"))
        .collect::<Vec<_>>()
        .join("\n")
}

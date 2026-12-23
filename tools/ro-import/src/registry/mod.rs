//! Registry tables (`_format.md` section 1, kind `registry`) and the steps that maintain them.
//!
//! A registry assigns our own integer ids to Rise identifiers (K50: `content.quest_map`). Its rows are
//! written only by its step, a hard-coded function of this tool. The import runs the step of every
//! registry that an `id_map` column of a selected table names, in its own transaction, before any table
//! is synchronized; it never synchronizes a registry table and never deletes from it. An `id_map` column
//! then stores the id of the registry row whose lookup column equals the source string exactly.

use std::collections::BTreeMap;
use std::fmt;
use std::future::Future;
use std::path::Path;
use std::pin::Pin;

use ro_util::ClientBuild;
use sqlx::PgConnection;

use crate::error::ImportError;
use crate::extract::ExtractorRegistry;
use crate::snapshot::{FileEntry, Snapshot};

mod quest_map;

/// The future a step returns.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// The function of a step.
pub type StepFn = for<'a> fn(StepContext<'a>) -> BoxFuture<'a, Result<(), ImportError>>;

/// What a step works with.
pub struct StepContext<'a> {
    /// Within the step's own transaction, committed after the step succeeds.
    pub conn: &'a mut PgConnection,
    /// The snapshot being imported.
    pub snapshot: &'a Snapshot,
    /// The snapshot files of [`RegistryStep::inputs`], in the byte order of their paths. They were
    /// checked against the manifest when the import was prepared, before anything was written; the
    /// snapshot readers of this crate check the bytes again while reading.
    pub files: &'a [FileEntry],
    /// The extractors, for steps that read their input through one.
    pub extractors: &'a ExtractorRegistry,
    pub build: &'a ClientBuild,
    /// The repository. Committed files the step reads besides the snapshot (for example
    /// `data/quest-map/<build>.toml`) are not in the manifest: the step checks them itself.
    pub repository_root: &'a Path,
    /// The tables the import writes itself (kind `imported` or `registry`, with schema), whether or not
    /// this run selects them. Their references to a registry never block a change of it.
    pub synced_tables: &'a [String],
    /// Lines the step reports; `ro-import import` prints them (`ImportReport::registries`).
    pub report: &'a mut Vec<String>,
}

/// A registry table and its step.
#[derive(Clone, Copy)]
pub struct RegistryStep {
    /// With its schema, e.g. `content.quest_map`.
    pub table: &'static str,
    /// The integer id an `id_map` column stores.
    pub id_column: &'static str,
    /// The text column an `id_map` source string is matched against, exactly.
    pub lookup_column: &'static str,
    /// Snapshot file patterns the step reads (`_format.md` section 3 `file` syntax). Each must match a
    /// file of the manifest; they are verified with the source files of the tables.
    pub inputs: &'static [&'static str],
    pub run: StepFn,
}

impl fmt::Debug for RegistryStep {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RegistryStep")
            .field("table", &self.table)
            .field("id_column", &self.id_column)
            .field("lookup_column", &self.lookup_column)
            .field("inputs", &self.inputs)
            .finish_non_exhaustive()
    }
}

/// The registry steps an import can run.
#[derive(Debug, Clone, Default)]
pub struct RegistrySteps {
    steps: BTreeMap<&'static str, RegistryStep>,
}

impl RegistrySteps {
    /// The steps of this tool.
    pub fn builtin() -> Self {
        Self::default().with(quest_map::STEP)
    }

    /// Adds a step. A second one for the same table replaces the first.
    #[must_use]
    pub fn with(mut self, step: RegistryStep) -> Self {
        self.steps.insert(step.table, step);
        self
    }

    /// The step of `table` (with its schema).
    pub fn get(&self, table: &str) -> Option<&RegistryStep> {
        self.steps.get(table)
    }
}

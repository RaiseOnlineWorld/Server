//! What an import and a report need before they talk to the database.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;

use ro_db::content_stamp::content_stamp;
use ro_util::ClientBuild;
use sha2::{Digest, Sha256};

use crate::error::{ImportError, io_error};
use crate::extract::{ExtractorRegistry, SharedPasses};
use crate::mapping::{Kind, Mapping, load_mappings};
use crate::registry::{RegistryStep, RegistrySteps};
use crate::snapshot::{FileEntry, MANIFEST_FILE, Snapshot};

/// What to import or compare.
#[derive(Debug, Clone)]
pub struct ImportOptions {
    /// Directory of all snapshots (`data/builds`).
    pub builds_dir: PathBuf,
    pub build: ClientBuild,
    /// Directory of the mapping files (`docs/data/mapping`).
    pub mapping_dir: PathBuf,
    /// Only this table, with or without its schema.
    pub only: Option<String>,
    pub registry: ExtractorRegistry,
    /// The steps of the registry tables that `id_map` columns name.
    pub registries: RegistrySteps,
    /// The repository, for committed files a registry step reads besides the snapshot.
    pub repository_root: PathBuf,
}

/// An imported table.
#[derive(Debug)]
pub(crate) struct SourceTableData {
    pub mapping: Arc<Mapping>,
}

/// Checked input.
#[derive(Debug)]
pub(crate) struct Prepared {
    /// The selected mappings of kind `imported`, by table name; never empty.
    pub tables: Vec<SourceTableData>,
    /// The stamp of the snapshot's manifest and the mapping files this run reads, recorded for every
    /// table it writes (`content.import_meta.source_sha256`). The server compares it with the stamp
    /// it was built with (`ro_db::stale_imports`, data review N-2).
    pub source_stamp: String,
    /// The mappings of all other kinds.
    pub others: Vec<Mapping>,
    pub snapshot: Arc<Snapshot>,
    pub registry: Arc<ExtractorRegistry>,
    /// The source blocks of `tables` for shared passes of an extractor over the same input files.
    /// One per run: an import and a report each prepare their own.
    pub shared: Arc<SharedPasses>,
    /// The steps of the registries that `id_map` columns of `tables` name, by table name.
    pub registries: Vec<PreparedStep>,
    pub repository_root: PathBuf,
    /// Every mapping of kind `imported` or `registry` in the mapping directory (also those `only`
    /// leaves out), with schema: the tables the import writes itself.
    pub synced_tables: Vec<String>,
    /// The mappings of kind `imported` whose sources come with a later build (`first_build`); empty with
    /// `only`. The build has no rows for them: a complete import empties them.
    pub later: Vec<Mapping>,
}

/// A registry step and its verified input files.
#[derive(Debug)]
pub(crate) struct PreparedStep {
    pub step: RegistryStep,
    /// The snapshot files of `step.inputs`, in the byte order of their paths.
    pub files: Vec<FileEntry>,
}

impl Prepared {
    /// The steps of the registries that `id_map` columns of `mappings` name.
    pub fn steps_for<'a>(
        &self,
        mappings: impl IntoIterator<Item = &'a Mapping>,
    ) -> Vec<&RegistryStep> {
        let named: BTreeSet<String> = mappings
            .into_iter()
            .flat_map(|m| m.columns.iter().filter_map(|c| c.id_map.as_ref()))
            .map(ToString::to_string)
            .collect();
        self.registries
            .iter()
            .map(|prepared| &prepared.step)
            .filter(|step| named.contains(step.table))
            .collect()
    }
}

/// Loads the mappings, opens the snapshot and verifies every file that will be read.
pub(crate) async fn prepare(options: &ImportOptions) -> Result<Prepared, ImportError> {
    let options = options.clone();
    tokio::task::spawn_blocking(move || prepare_blocking(&options))
        .await
        .map_err(|e| ImportError::Internal(format!("the preparation stopped: {e}")))?
}

fn prepare_blocking(options: &ImportOptions) -> Result<Prepared, ImportError> {
    let (mut imported, others): (Vec<Mapping>, Vec<Mapping>) =
        load_mappings(&options.mapping_dir, &options.registry)?
            .into_iter()
            .partition(|m| m.kind == Kind::Imported);
    if imported.is_empty() {
        return Err(ImportError::NoImportedMappings(options.mapping_dir.clone()));
    }
    let synced_tables: Vec<String> = imported
        .iter()
        .chain(others.iter().filter(|m| m.kind == Kind::Registry))
        .map(|m| m.target.to_string())
        .collect();
    // A table whose sources come with a later build keeps its rows (`first_build`).
    let named = |m: &Mapping, only: &str| m.target.to_string() == only || m.target.table() == only;
    if let Some(only) = &options.only
        && let Some(later) = imported
            .iter()
            .find(|m| named(m, only) && !m.in_build(&options.build))
    {
        return Err(ImportError::NotInBuild {
            table: later.target.to_string(),
            first_build: later
                .first_build
                .as_ref()
                .map(ToString::to_string)
                .unwrap_or_default(),
            build: options.build.to_string(),
        });
    }
    let (in_build, later): (Vec<Mapping>, Vec<Mapping>) = imported
        .into_iter()
        .partition(|m| m.in_build(&options.build));
    imported = in_build;
    let later = if options.only.is_some() {
        Vec::new()
    } else {
        later
    };
    if let Some(only) = &options.only {
        imported.retain(|m| named(m, only));
        if imported.is_empty() {
            return Err(ImportError::UnknownTable(only.clone()));
        }
    }

    let registries = registry_steps(&imported, &others, &options.registries)?;

    let build_dir = options.builds_dir.join(options.build.as_str());
    let snapshot = Snapshot::open(&build_dir, &options.build)?;
    let source_stamp = content_stamp(&build_dir.join(MANIFEST_FILE), &options.mapping_dir)
        .map_err(|e| io_error(&options.mapping_dir, e))?;
    let mut to_read: BTreeMap<String, FileEntry> = BTreeMap::new();
    let mut tables = Vec::with_capacity(imported.len());
    for mapping in imported {
        let mut files: BTreeMap<String, FileEntry> = BTreeMap::new();
        for source in &mapping.sources {
            for file in snapshot.resolve(&source.files)? {
                files.insert(file.path.clone(), file);
            }
        }
        tables.push(SourceTableData {
            mapping: Arc::new(mapping),
        });
        to_read.append(&mut files);
    }
    let registries = registries
        .into_iter()
        .map(|step| {
            let patterns: Vec<String> = step.inputs.iter().map(|p| (*p).to_owned()).collect();
            let files = snapshot.resolve(&patterns)?;
            for file in &files {
                to_read.insert(file.path.clone(), file.clone());
            }
            Ok(PreparedStep { step, files })
        })
        .collect::<Result<Vec<_>, ImportError>>()?;
    // Checked here so a changed file stops the run before the first table is written; the readers
    // check the bytes they import again, so a change after this point is found too.
    snapshot.verify(&to_read.into_values().collect::<Vec<_>>())?;

    let shared = Arc::new(SharedPasses::new(tables.iter().map(|t| &*t.mapping)));
    Ok(Prepared {
        later,
        tables,
        source_stamp,
        others,
        snapshot: Arc::new(snapshot),
        registry: Arc::new(options.registry.clone()),
        shared,
        registries,
        repository_root: options.repository_root.clone(),
        synced_tables,
    })
}

/// The steps of the registries that `id_map` columns name. Every one needs a step, and the step's
/// columns must be columns of the registry mapping, which `load_mappings` has found to exist.
fn registry_steps(
    imported: &[Mapping],
    others: &[Mapping],
    steps: &RegistrySteps,
) -> Result<Vec<RegistryStep>, ImportError> {
    let named: BTreeSet<String> = imported
        .iter()
        .flat_map(|m| m.columns.iter().filter_map(|c| c.id_map.as_ref()))
        .map(ToString::to_string)
        .collect();
    let mut found = Vec::with_capacity(named.len());
    for table in named {
        let fail = |problem: String| ImportError::Registry {
            table: table.clone(),
            problem,
        };
        let step = steps.get(&table).ok_or_else(|| {
            fail("no registry step is registered for it, so its ids cannot be looked up".to_owned())
        })?;
        let mapping = others
            .iter()
            .find(|m| m.kind == Kind::Registry && m.target.to_string() == table)
            .ok_or_else(|| fail("it has no mapping of kind `registry`".to_owned()))?;
        for column in [step.id_column, step.lookup_column] {
            if !mapping.columns.iter().any(|c| c.target == column) {
                return Err(fail(format!(
                    "its step names column `{column}`, which its mapping does not have"
                )));
            }
        }
        found.push(*step);
    }
    Ok(found)
}

/// sha256 over one line `<sha256>  <path>` per file, in the byte order of the paths.
pub(crate) fn combined_sha256<'a>(files: impl Iterator<Item = &'a FileEntry>) -> String {
    let mut hasher = Sha256::new();
    for file in files {
        hasher.update(format!("{}  {}\n", file.sha256, file.path));
    }
    hex::encode(hasher.finalize())
}

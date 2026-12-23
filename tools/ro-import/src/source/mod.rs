//! Reading the rows of a table from the snapshot: files or extractor, coverage, conversion, duplicates.
//!
//! Files are streamed. In memory stay only the keys of the rows, to find duplicates.

mod block;
mod duplicates;

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use block::BlockReader;
use duplicates::SeenKeys;

use crate::error::ImportError;
use crate::extract::{DroppedPath, ExtractorRegistry, Place, SharedPasses};
use crate::ident::TableName;
use crate::json::{self, Field};
use crate::mapping::{Mapping, SourceBlock};
use crate::snapshot::{FileEntry, ManifestLines, Snapshot};
use crate::value::Cell;

/// What was read for one table.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SourceFacts {
    /// Rows after dropping identical repetitions.
    pub rows: i64,
    /// Identical repetitions that were dropped (`duplicates = "collapse_identical"`).
    pub collapsed: i64,
    /// Input paths the extractors of the table do not import.
    pub dropped: Vec<DroppedPath>,
}

/// The lookups of the registries that `id_map` columns name: lookup value to id, per registry table.
#[derive(Debug, Clone, Default)]
pub struct IdMaps {
    maps: BTreeMap<String, Arc<HashMap<String, i64>>>,
}

impl IdMaps {
    /// Sets the lookup of `registry`. A value given twice keeps the last id.
    #[must_use]
    pub fn with(
        mut self,
        registry: &TableName,
        entries: impl IntoIterator<Item = (String, i64)>,
    ) -> Self {
        self.maps.insert(
            registry.to_string(),
            Arc::new(entries.into_iter().collect()),
        );
        self
    }

    /// The lookup of `registry`.
    pub(crate) fn get(&self, registry: &TableName) -> Option<&Arc<HashMap<String, i64>>> {
        self.maps.get(&registry.to_string())
    }
}

/// A row before it is mapped.
#[derive(Debug)]
pub(crate) struct SourceRow {
    pub place: Place,
    pub fields: Vec<(String, Field)>,
}

/// Receives the mapped rows: one cell per column of the mapping, in mapping order.
pub type CellSink<'a> = &'a mut dyn FnMut(Vec<Cell>) -> Result<(), ImportError>;

/// Reads all source blocks of `mapping` and passes the rows to `sink`.
///
/// Some errors (coverage, for example) are known only after the last row, so the receiver must be able
/// to undo everything it was given. The content of the files must have been checked with
/// [`Snapshot::verify`].
pub fn read_table(
    mapping: &Mapping,
    snapshot: &Snapshot,
    registry: &ExtractorRegistry,
    id_maps: &IdMaps,
    sink: CellSink<'_>,
) -> Result<SourceFacts, ImportError> {
    read(mapping, snapshot, registry, id_maps, None, sink)
}

/// Reads the rows of `mapping` like [`read_table`], as one table of a run whose source blocks
/// `shared` knows: an extractor may read the blocks of later tables that share its input files in
/// the same pass, and such a block gets what that pass read (`extract/shared.rs`). The rows, facts
/// and errors are those of [`read_table`].
pub fn read_table_shared(
    mapping: &Mapping,
    snapshot: &Snapshot,
    registry: &ExtractorRegistry,
    id_maps: &IdMaps,
    shared: &SharedPasses,
    sink: CellSink<'_>,
) -> Result<SourceFacts, ImportError> {
    read(mapping, snapshot, registry, id_maps, Some(shared), sink)
}

fn read(
    mapping: &Mapping,
    snapshot: &Snapshot,
    registry: &ExtractorRegistry,
    id_maps: &IdMaps,
    shared: Option<&SharedPasses>,
    sink: CellSink<'_>,
) -> Result<SourceFacts, ImportError> {
    let lookups = lookups(mapping, id_maps)?;
    let mut facts = SourceFacts::default();
    let mut seen = SeenKeys::new(mapping);
    for (index, source) in mapping.sources.iter().enumerate() {
        let files = snapshot.resolve(&source.files)?;
        let mut block = BlockReader::new(mapping, index, &lookups, &mut seen, sink);
        match &source.extractor {
            None => read_jsonl(snapshot, &files, &mut |row| block.row(row))?,
            Some(name) => {
                let dropped = extract(
                    name,
                    source,
                    snapshot,
                    &files,
                    registry,
                    shared,
                    &mut |row| block.row(row),
                )?;
                facts.dropped.extend(dropped);
            }
        }
        let counts = block.finish()?;
        facts.rows += counts.rows;
        facts.collapsed += counts.collapsed;
    }
    Ok(facts)
}

/// The lookup of every column, in column order: `Some` for an `id_map` column.
fn lookups(mapping: &Mapping, id_maps: &IdMaps) -> Result<Vec<Option<Lookup>>, ImportError> {
    mapping
        .columns
        .iter()
        .map(|column| {
            let Some(registry) = &column.id_map else {
                return Ok(None);
            };
            let map = id_maps.get(registry).ok_or_else(|| {
                ImportError::Internal(format!(
                    "{}: the lookup of {registry} for column `{}` was not loaded",
                    mapping.target, column.target
                ))
            })?;
            Ok(Some(Lookup {
                registry: registry.to_string(),
                ids: Arc::clone(map),
            }))
        })
        .collect()
}

/// The registry lookup of one `id_map` column.
#[derive(Debug)]
pub(crate) struct Lookup {
    /// With its schema, for messages.
    pub registry: String,
    pub ids: Arc<HashMap<String, i64>>,
}

fn extract(
    name: &str,
    source: &SourceBlock,
    snapshot: &Snapshot,
    files: &[FileEntry],
    registry: &ExtractorRegistry,
    shared: Option<&SharedPasses>,
    each: &mut dyn FnMut(SourceRow) -> Result<(), ImportError>,
) -> Result<Vec<DroppedPath>, ImportError> {
    let extractor = registry.get(name).ok_or_else(|| ImportError::Extractor {
        extractor: name.to_owned(),
        problem: "it is not registered".to_owned(),
    })?;
    match shared {
        None => extractor.extract(snapshot, files, &source.params, each),
        Some(shared) => {
            extractor.extract_shared(snapshot, files, &source.files, &source.params, shared, each)
        }
    }
}

fn read_jsonl(
    snapshot: &Snapshot,
    files: &[FileEntry],
    each: &mut dyn FnMut(SourceRow) -> Result<(), ImportError>,
) -> Result<(), ImportError> {
    for file in files {
        if file.rows.is_none() {
            return Err(ImportError::Manifest(format!(
                "`{}` is not a .jsonl file, so the source block needs an extractor",
                file.path
            )));
        }
        let name: Arc<str> = file.path.as_str().into();
        let mut lines = ManifestLines::open(snapshot, file)?;
        let mut text = Vec::new();
        for line in 1.. {
            if !lines.next_line(&mut text)? {
                break;
            }
            let fields = json::parse_object(&text).map_err(|e| ImportError::Row {
                file: file.path.clone(),
                line,
                location: None,
                path: e.path,
                msg: e.msg,
            })?;
            each(SourceRow {
                place: Place {
                    file: Arc::clone(&name),
                    line,
                    path: None,
                },
                fields,
            })?;
        }
    }
    Ok(())
}

//! Mapping files: `docs/data/mapping/<table>.toml`, specified by `docs/data/mapping/_format.md`.
//!
//! [`parse_mapping`] turns the text of one file into a [`Mapping`] in which every static rule of the
//! format holds; [`load_mappings`] does it for a directory.

mod error;
mod model;
mod raw;
mod validate;
mod validate_column;
mod validate_range;
mod validate_reference;

use std::path::Path;

pub use error::{MappingError, MappingProblem};
pub use model::{
    Column, Duplicates, Ignored, Kind, Mapping, Param, Range, Reference, ReferenceCondition,
    ReferenceTarget, ReferenceValue, SourceBlock, SourceTable, Status, Unit, ValueSource,
};
pub use validate::parse_mapping;
pub(crate) use validate_reference::reference_targets;

use crate::error::{ImportError, io_error};
use crate::extract::ExtractorRegistry;
use crate::ident::TableName;

/// Every `id_map` must name a mapping of kind `registry` in the same directory (`_format.md` section 5).
fn id_maps_without_registry(mappings: &[Mapping]) -> Vec<MappingProblem> {
    let is_registry = |name: &TableName| {
        mappings
            .iter()
            .any(|m| m.kind == Kind::Registry && m.target == *name)
    };
    let mut problems = Vec::new();
    for mapping in mappings {
        for column in &mapping.columns {
            if let Some(registry) = column.id_map.as_ref().filter(|r| !is_registry(r)) {
                problems.push(MappingProblem {
                    file: format!("{}.toml", mapping.target.table()),
                    error: MappingError::IdMapNotRegistry {
                        column: column.target.clone(),
                        registry: registry.to_string(),
                    },
                });
            }
        }
    }
    problems
}

/// Loads every `*.toml` in `dir` whose name does not start with `_`, sorted by table name.
///
/// All problems of all files are reported together. A directory without mappings gives an empty list;
/// the caller decides what that means.
pub fn load_mappings(
    dir: &Path,
    registry: &ExtractorRegistry,
) -> Result<Vec<Mapping>, ImportError> {
    let (mappings, problems) = load_mappings_with_problems(dir, registry)?;
    if problems.is_empty() {
        Ok(mappings)
    } else {
        Err(ImportError::Mapping(problems))
    }
}

/// Like [`load_mappings`], but returns the mappings that are valid together with the problems of the
/// others, in the order of the file names. Only a file that cannot be read is an error.
pub(crate) fn load_mappings_with_problems(
    dir: &Path,
    registry: &ExtractorRegistry,
) -> Result<(Vec<Mapping>, Vec<MappingProblem>), ImportError> {
    let mut stems = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(|e| io_error(dir, e))? {
        let entry = entry.map_err(|e| io_error(dir, e))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if let Some(stem) = name.strip_suffix(".toml")
            && !stem.starts_with('_')
        {
            stems.push(stem.to_owned());
        }
    }
    stems.sort_unstable();

    let mut mappings = Vec::new();
    let mut problems = Vec::new();
    for stem in stems {
        let file = format!("{stem}.toml");
        let path = dir.join(&file);
        let text = std::fs::read_to_string(&path).map_err(|e| io_error(&path, e))?;
        match parse_mapping(&stem, &text, registry) {
            Ok(mapping) => mappings.push(mapping),
            Err(errors) => problems.extend(errors.into_iter().map(|error| MappingProblem {
                file: file.clone(),
                error,
            })),
        }
    }
    problems.extend(id_maps_without_registry(&mappings));
    Ok((mappings, problems))
}

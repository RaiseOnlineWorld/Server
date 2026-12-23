//! Mapping the rows of one source block to cells and checking its coverage (`_format.md` section 3).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::duplicates::SeenKeys;
use super::{CellSink, Lookup, SourceRow};
use crate::error::{CoverageProblem, ImportError};
use crate::extract::Place;
use crate::json::Field;
use crate::mapping::{Column, Mapping, SourceBlock, ValueSource};
use crate::value::{Cell, Scalar, convert, integer};

/// First character of the names that are no source keys.
const PSEUDO_PREFIX: char = '$';

/// How many rows a block had.
#[derive(Debug, Default)]
pub(super) struct Counts {
    pub rows: i64,
    pub collapsed: i64,
}

/// Maps the rows of one block.
///
/// A row that cannot be converted does not stop the reading at once: if the mapping does not cover the
/// source keys, that is the cause to report, and it is known only after the last row.
pub(super) struct BlockReader<'a> {
    mapping: &'a Mapping,
    source: &'a SourceBlock,
    /// Per column, in column order: the registry lookup of an `id_map` column.
    lookups: &'a [Option<Lookup>],
    /// 0-based.
    index: usize,
    seen_keys: &'a mut SeenKeys,
    sink: CellSink<'a>,
    mapped: BTreeSet<&'a str>,
    /// Ignored key to `may_differ`.
    ignored: HashMap<&'a str, bool>,
    /// Every source key and the first file that has it.
    found: BTreeMap<String, String>,
    /// Rows read, the value of `$line`.
    line: i64,
    counts: Counts,
    first_error: Option<ImportError>,
}

impl<'a> BlockReader<'a> {
    pub fn new(
        mapping: &'a Mapping,
        index: usize,
        lookups: &'a [Option<Lookup>],
        seen_keys: &'a mut SeenKeys,
        sink: &'a mut dyn FnMut(Vec<Cell>) -> Result<(), ImportError>,
    ) -> Self {
        // `read_table` iterates over the blocks, so the index exists.
        let source = &mapping.sources[index];
        Self {
            mapping,
            source,
            lookups,
            index,
            seen_keys,
            sink,
            mapped: mapping
                .columns
                .iter()
                .filter_map(|c| match &c.value {
                    ValueSource::Key { name, .. } => Some(name.as_str()),
                    _ => None,
                })
                .collect(),
            ignored: source
                .ignored
                .iter()
                .map(|i| (i.source.as_str(), i.may_differ))
                .collect(),
            found: BTreeMap::new(),
            line: 0,
            counts: Counts::default(),
            first_error: None,
        }
    }

    /// Takes one row. An error of the receiver is returned at once, an error of the row is kept.
    pub fn row(&mut self, row: SourceRow) -> Result<(), ImportError> {
        self.line += 1;
        for (key, _) in &row.fields {
            if !self.found.contains_key(key) {
                self.found.insert(key.clone(), row.place.file.to_string());
            }
        }
        if self.first_error.is_some() {
            return Ok(());
        }
        let mapped = self.cells(&row).and_then(|cells| {
            let ignored = &self.ignored;
            let counts = |key: &str| !ignored.get(key).copied().unwrap_or(false);
            self.seen_keys
                .insert(self.index, &row.place, &cells, &row.fields, counts)
                .map(|is_new| is_new.then_some(cells))
        });
        match mapped {
            Ok(Some(cells)) => {
                self.counts.rows += 1;
                (self.sink)(cells)?;
            }
            Ok(None) => self.counts.collapsed += 1,
            Err(error) => self.first_error = Some(error),
        }
        Ok(())
    }

    /// The checks after the last row.
    pub fn finish(self) -> Result<Counts, ImportError> {
        let problems = if self.line == 0 {
            vec![CoverageProblem::EmptySource]
        } else {
            self.coverage()
        };
        if !problems.is_empty() {
            return Err(ImportError::Coverage {
                table: self.mapping.target.to_string(),
                block: self.index + 1,
                problems,
            });
        }
        match self.first_error {
            Some(error) => Err(error),
            None => Ok(self.counts),
        }
    }

    fn coverage(&self) -> Vec<CoverageProblem> {
        let absent: BTreeSet<&str> = self.source.absent.iter().map(String::as_str).collect();
        let mut problems = Vec::new();
        for (key, file) in &self.found {
            let (file, name) = (file.clone(), key.as_str());
            let key = key.clone();
            if name.starts_with(PSEUDO_PREFIX) {
                problems.push(CoverageProblem::ReservedSourceKey { file, key });
            } else if absent.contains(name) {
                problems.push(CoverageProblem::AbsentKeyPresent { file, key });
            } else if !self.mapped.contains(name) && !self.ignored.contains_key(name) {
                problems.push(CoverageProblem::UnmappedSourceColumn { file, key });
            }
        }
        for key in &self.mapped {
            if !absent.contains(key) && !self.found.contains_key(*key) {
                problems.push(CoverageProblem::MissingSourceColumn {
                    key: (*key).to_owned(),
                });
            }
        }
        problems
    }

    fn cells(&self, row: &SourceRow) -> Result<Vec<Cell>, ImportError> {
        let fields: HashMap<&str, &Field> =
            row.fields.iter().map(|(k, v)| (k.as_str(), v)).collect();
        self.mapping
            .columns
            .iter()
            .zip(self.lookups)
            .map(|(column, lookup)| {
                self.cell(column, lookup.as_ref(), &fields)
                    .map_err(|(path, msg)| row_error(&row.place, path, msg))
            })
            .collect()
    }

    /// The value of one column, or the source key and the reason why there is none.
    fn cell(
        &self,
        column: &Column,
        lookup: Option<&Lookup>,
        fields: &HashMap<&str, &Field>,
    ) -> Result<Cell, (String, String)> {
        let (name, how) = match &column.value {
            ValueSource::Key { name, convert } => (name, *convert),
            ValueSource::Line => {
                return integer(&self.line.to_string(), column.ty)
                    .map_err(|msg| ("$line".to_owned(), msg));
            }
            ValueSource::Status => return Ok(Cell::Text(self.source.status.as_str().to_owned())),
            ValueSource::Const(cell) => return Ok(cell.clone()),
            ValueSource::AlwaysNull { .. } | ValueSource::NotImported { .. } => {
                return Ok(Cell::Null);
            }
        };
        let cell = match fields.get(name.as_str()) {
            None => Ok(Cell::Null),
            Some(Field::Scalar(Scalar::Null)) => Ok(Cell::Null),
            Some(Field::Scalar(scalar)) => match lookup {
                Some(lookup) => look_up(scalar, lookup, column),
                None => convert(scalar, column.ty, how),
            },
            Some(Field::Nested(_)) => Err("a list or object cannot be imported".to_owned()),
        };
        match cell {
            Ok(Cell::Null) if !column.nullable => Err((
                name.clone(),
                if fields.contains_key(name.as_str()) {
                    format!("null, but column `{}` is not nullable", column.target)
                } else {
                    format!("missing, but column `{}` is not nullable", column.target)
                },
            )),
            Ok(cell) => Ok(cell),
            Err(msg) => Err((name.clone(), msg)),
        }
    }
}

/// The id of the registry row whose lookup value equals the source string exactly.
fn look_up(scalar: &Scalar, lookup: &Lookup, column: &Column) -> Result<Cell, String> {
    let registry = &lookup.registry;
    let Scalar::Text(text) = scalar else {
        return Err(format!(
            "{registry} is looked up by a string, found {}",
            scalar.describe()
        ));
    };
    let id = lookup
        .ids
        .get(text)
        .ok_or_else(|| format!("{text:?} is not in {registry}"))?;
    integer(&id.to_string(), column.ty).map_err(|msg| format!("id {id} of {registry}: {msg}"))
}

fn row_error(place: &Place, path: String, msg: String) -> ImportError {
    ImportError::Row {
        file: place.file.to_string(),
        line: place.line,
        location: place.path.clone(),
        path,
        msg,
    }
}

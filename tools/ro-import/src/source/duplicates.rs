//! Finding repeated keys (`duplicates` in `_format.md` section 2).

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use sha2::{Digest, Sha256};

use crate::error::ImportError;
use crate::extract::Place;
use crate::json::Field;
use crate::mapping::{Duplicates, Mapping};
use crate::value::{Cell, Scalar};

/// The keys of all rows of a table.
pub(super) struct SeenKeys {
    table: String,
    /// Positions of the key columns in a mapped row, in key order.
    key_columns: Vec<usize>,
    duplicates: Duplicates,
    rows: HashMap<Vec<u8>, SeenRow>,
}

struct SeenRow {
    block: usize,
    place: Place,
    /// Digest of the source row; only needed to compare repetitions.
    content: Option<[u8; 32]>,
}

impl SeenKeys {
    pub fn new(mapping: &Mapping) -> Self {
        let position = |key: &String| mapping.columns.iter().position(|c| c.target == *key);
        Self {
            table: mapping.target.to_string(),
            key_columns: mapping.key.iter().filter_map(position).collect(),
            duplicates: mapping.duplicates,
            rows: HashMap::new(),
        }
    }

    /// `true` if the row is new, `false` if it repeats an identical row of the same block and is
    /// dropped. `counts` says which source keys take part in the comparison.
    pub fn insert(
        &mut self,
        block: usize,
        place: &Place,
        cells: &[Cell],
        fields: &[(String, Field)],
        counts: impl Fn(&str) -> bool,
    ) -> Result<bool, ImportError> {
        let key: Vec<&Cell> = self
            .key_columns
            .iter()
            .filter_map(|&i| cells.get(i))
            .collect();
        let content = (self.duplicates == Duplicates::CollapseIdentical)
            .then(|| content_digest(fields, counts));
        let first = match self.rows.entry(encode_key(&key)) {
            Entry::Vacant(entry) => {
                entry.insert(SeenRow {
                    block,
                    place: place.clone(),
                    content,
                });
                return Ok(true);
            }
            Entry::Occupied(entry) => entry.into_mut(),
        };
        let reason = if first.block != block {
            "the rows come from different source blocks"
        } else if content.is_none() {
            "duplicates = \"error\""
        } else if first.content != content {
            "the rows are not identical"
        } else {
            return Ok(false);
        };
        Err(ImportError::DuplicateKey {
            table: self.table.clone(),
            key: show_key(&key),
            first: show_place(&first.place),
            second: show_place(place),
            reason,
        })
    }
}

/// A key as it is shown: the value, or `(a, b)` for a composite key.
fn show_key(key: &[&Cell]) -> String {
    match key {
        [single] => single.to_string(),
        _ => {
            let parts: Vec<String> = key.iter().map(ToString::to_string).collect();
            format!("({})", parts.join(", "))
        }
    }
}

fn show_place(place: &Place) -> String {
    let path = place.path.as_deref().map(|p| format!(" ({p})"));
    format!(
        "{}, line {}{}",
        place.file,
        place.line,
        path.unwrap_or_default()
    )
}

fn append(bytes: &mut Vec<u8>, part: &[u8]) {
    bytes.extend_from_slice(&part.len().to_le_bytes());
    bytes.extend_from_slice(part);
}

/// Equal exactly when PostgreSQL considers the keys equal. Every column has one type, so the text of a
/// value identifies it, except that -0 equals 0.
fn encode_key(key: &[&Cell]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for cell in key {
        let is_zero = match cell {
            Cell::Real(v) => *v == 0.0,
            Cell::Double(v) => *v == 0.0,
            _ => false,
        };
        if is_zero {
            append(&mut bytes, b"0");
        } else {
            append(&mut bytes, cell.to_string().as_bytes());
        }
    }
    bytes
}

/// Digest of the keys and values that count, whatever their order in the file. Numbers and nested
/// values are compared as they are written.
fn content_digest(fields: &[(String, Field)], counts: impl Fn(&str) -> bool) -> [u8; 32] {
    let mut sorted: Vec<&(String, Field)> = fields.iter().filter(|(key, _)| counts(key)).collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    let mut bytes = Vec::new();
    for (key, field) in sorted {
        append(&mut bytes, key.as_bytes());
        let (tag, text): (u8, &str) = match field {
            Field::Scalar(Scalar::Null) => (b'0', ""),
            Field::Scalar(Scalar::Bool(false)) => (b'f', ""),
            Field::Scalar(Scalar::Bool(true)) => (b't', ""),
            Field::Scalar(Scalar::Number(n)) => (b'n', n),
            Field::Scalar(Scalar::Text(t)) => (b's', t),
            Field::Nested(json) => (b'j', json),
        };
        bytes.push(tag);
        append(&mut bytes, text.as_bytes());
    }
    Sha256::digest(&bytes).into()
}

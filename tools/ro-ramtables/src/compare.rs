//! Comparison of two extractions (two dumps) or of one extracted table with an older JSONL file.
//! Rows are matched by key; columns are matched by name ignoring ASCII case; numbers are equal when they
//! are the same number, or when both are fractional and equal at 32-bit float width (the stored width of
//! every float column), so `0.1` and `0.10000000149011612` compare equal and nothing else is tolerated.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Serialize;
use serde_json::{Map, Value as Json};

use crate::error::{Error, Result};

/// Comparison of one table.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct TableDiff {
    /// Table or file name.
    pub name: String,
    /// The two files are byte-identical.
    pub identical_bytes: bool,
    /// Rows in A.
    pub rows_a: u64,
    /// Rows in B.
    pub rows_b: u64,
    /// Rows matched by key with every common column equal.
    pub equal_rows: u64,
    /// Keys only in A.
    pub only_a: u64,
    /// Keys only in B.
    pub only_b: u64,
    /// Matched rows that differ in at least one common column.
    pub differing_rows: u64,
    /// Per column: matched rows with a different value.
    pub differing_columns: BTreeMap<String, u64>,
    /// Columns only in A.
    pub columns_only_a: Vec<String>,
    /// Columns only in B.
    pub columns_only_b: Vec<String>,
    /// Columns whose names differ only in case (`a` / `b`).
    pub renamed_columns: Vec<(String, String)>,
    /// Keys that occur more than once in A or in B.
    pub duplicate_keys: u64,
    /// A few example keys of each kind of difference.
    pub examples: Vec<String>,
}

impl TableDiff {
    /// True if the tables hold the same rows and columns.
    pub fn same(&self) -> bool {
        self.identical_bytes
            || (self.only_a == 0
                && self.only_b == 0
                && self.differing_rows == 0
                && self.columns_only_a.is_empty()
                && self.columns_only_b.is_empty()
                && self.rows_a == self.rows_b)
    }
}

/// Reads a JSONL file as JSON objects.
pub fn read_jsonl(path: &Path) -> Result<Vec<Map<String, Json>>> {
    let text = std::fs::read_to_string(path).map_err(|source| Error::Io {
        path: path.to_owned(),
        source,
    })?;
    let mut rows = Vec::new();
    for (i, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        match serde_json::from_str::<Json>(line) {
            Ok(Json::Object(m)) => rows.push(m),
            Ok(_) => {
                return Err(Error::Build(format!(
                    "{}:{}: not a JSON object",
                    path.display(),
                    i + 1
                )));
            }
            Err(e) => return Err(Error::Build(format!("{}:{}: {e}", path.display(), i + 1))),
        }
    }
    Ok(rows)
}

fn numbers_equal(a: &serde_json::Number, b: &serde_json::Number) -> bool {
    if a == b {
        return true;
    }
    match (a.as_i64(), b.as_i64(), a.as_u64(), b.as_u64()) {
        (Some(x), Some(y), _, _) => x == y,
        (_, _, Some(x), Some(y)) => x == y,
        _ => match (a.as_f64(), b.as_f64()) {
            #[allow(
                clippy::cast_possible_truncation,
                reason = "comparison at the stored f32 width is the point"
            )]
            (Some(x), Some(y)) => {
                x == y || ((x.fract() != 0.0 || y.fract() != 0.0) && (x as f32) == (y as f32))
            }
            _ => false,
        },
    }
}

/// Value equality as described in the module documentation.
pub fn values_equal(a: &Json, b: &Json) -> bool {
    match (a, b) {
        (Json::Number(x), Json::Number(y)) => numbers_equal(x, y),
        (Json::Array(x), Json::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(p, q)| values_equal(p, q))
        }
        (Json::Object(x), Json::Object(y)) => {
            x.len() == y.len()
                && x.iter()
                    .all(|(k, v)| y.get(k).is_some_and(|w| values_equal(v, w)))
        }
        _ => a == b,
    }
}

/// Compares two row sets. `key` names columns of A; empty means "the whole row".
pub fn compare_rows(
    name: &str,
    a: &[Map<String, Json>],
    b: &[Map<String, Json>],
    key: &[String],
) -> TableDiff {
    let mut d = TableDiff {
        name: name.to_owned(),
        rows_a: a.len() as u64,
        rows_b: b.len() as u64,
        ..TableDiff::default()
    };
    let cols_a: BTreeSet<String> = a.iter().flat_map(|r| r.keys().cloned()).collect();
    let cols_b: BTreeSet<String> = b.iter().flat_map(|r| r.keys().cloned()).collect();
    // Column of B for each column of A.
    let mut map: BTreeMap<String, String> = BTreeMap::new();
    for ca in &cols_a {
        if let Some(cb) = cols_b
            .iter()
            .find(|cb| *cb == ca)
            .or_else(|| cols_b.iter().find(|cb| cb.eq_ignore_ascii_case(ca)))
        {
            if cb != ca {
                d.renamed_columns.push((ca.clone(), cb.clone()));
            }
            map.insert(ca.clone(), cb.clone());
        } else {
            d.columns_only_a.push(ca.clone());
        }
    }
    d.columns_only_b = cols_b
        .iter()
        .filter(|cb| !map.values().any(|m| m == *cb))
        .cloned()
        .collect();
    let key_a = |r: &Map<String, Json>| -> String {
        if key.is_empty() {
            return Json::Object(r.clone()).to_string();
        }
        key.iter()
            .map(|k| canon(r.get(k)))
            .collect::<Vec<_>>()
            .join("|")
    };
    let key_b = |r: &Map<String, Json>| -> String {
        if key.is_empty() {
            let remapped: Map<String, Json> = map
                .iter()
                .filter_map(|(ca, cb)| r.get(cb).map(|v| (ca.clone(), v.clone())))
                .collect();
            return Json::Object(remapped).to_string();
        }
        key.iter()
            .map(|k| canon(map.get(k).and_then(|cb| r.get(cb))))
            .collect::<Vec<_>>()
            .join("|")
    };
    let mut ia: BTreeMap<String, Vec<&Map<String, Json>>> = BTreeMap::new();
    for r in a {
        ia.entry(key_a(r)).or_default().push(r);
    }
    let mut ib: BTreeMap<String, Vec<&Map<String, Json>>> = BTreeMap::new();
    for r in b {
        ib.entry(key_b(r)).or_default().push(r);
    }
    d.duplicate_keys = (ia.values().filter(|v| v.len() > 1).count()
        + ib.values().filter(|v| v.len() > 1).count()) as u64;
    for (k, ra) in &ia {
        let Some(rb) = ib.get(k) else {
            d.only_a += ra.len() as u64;
            push_example(&mut d.examples, format!("only in A: {k}"));
            continue;
        };
        for (x, y) in ra.iter().zip(rb.iter()) {
            let mut differs = false;
            for (ca, cb) in &map {
                let (va, vb) = (x.get(ca), y.get(cb));
                let equal = match (va, vb) {
                    (Some(p), Some(q)) => values_equal(p, q),
                    (None, None) => true,
                    _ => false,
                };
                if !equal {
                    differs = true;
                    *d.differing_columns.entry(ca.clone()).or_default() += 1;
                }
            }
            if differs {
                d.differing_rows += 1;
                push_example(&mut d.examples, format!("differs: {k}"));
            } else {
                d.equal_rows += 1;
            }
        }
        d.only_a += ra.len().saturating_sub(rb.len()) as u64;
        d.only_b += rb.len().saturating_sub(ra.len()) as u64;
    }
    for (k, rb) in &ib {
        if !ia.contains_key(k) {
            d.only_b += rb.len() as u64;
            push_example(&mut d.examples, format!("only in B: {k}"));
        }
    }
    d
}

fn canon(v: Option<&Json>) -> String {
    match v {
        None => "<absent>".to_owned(),
        // Integral numbers compare by value whatever their JSON spelling.
        Some(Json::Number(n)) => n
            .as_i64()
            .map(|i| i.to_string())
            .or_else(|| n.as_u64().map(|u| u.to_string()))
            .unwrap_or_else(|| n.to_string()),
        Some(Json::String(s)) => s.clone(),
        Some(other) => other.to_string(),
    }
}

fn push_example(ex: &mut Vec<String>, s: String) {
    if ex.len() < 8 {
        ex.push(s);
    }
}

/// Compares two files. Byte-identical files are reported as such without parsing differences.
pub fn compare_files(name: &str, a: &Path, b: &Path, key: &[String]) -> Result<TableDiff> {
    let ba = std::fs::read(a).map_err(|source| Error::Io {
        path: a.to_owned(),
        source,
    })?;
    let bb = std::fs::read(b).map_err(|source| Error::Io {
        path: b.to_owned(),
        source,
    })?;
    let ra = read_jsonl(a)?;
    let rb = read_jsonl(b)?;
    let mut d = compare_rows(name, &ra, &rb, key);
    d.identical_bytes = ba == bb;
    Ok(d)
}

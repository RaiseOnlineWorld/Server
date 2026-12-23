//! Part 4: rows from the SQLite page cache. The client's SQLite keeps recently read pages of the game
//! database in page-cache slots; a slot is found by its page header, whose first two words point back
//! at the slot and at the slot plus the page size. Cached table pages are assigned to tables by walking
//! each table's b-tree from its root page (from the schema), otherwise by record shape (column count and
//! storage classes), otherwise by matching rows of the RAM extraction. Only rows of schema tables are
//! returned; pages that do not parse, `sqlite_master` pages (read by [`crate::schema_pages`]) and
//! unassigned pages are only counted.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Serialize;
use serde_json::{Map, Value as Json};

use crate::build::{BuildSpec, PagesSpec};
use crate::compare::{read_jsonl, values_equal};
use crate::error::{Error, Result};
use crate::minidump::Minidump;
use crate::schema::{Schema, Table};
use crate::sqlite_page::{Page, Stored, parse};
use crate::value::Value;

/// Status statement written with every page recovery.
pub const NOTE: &str = "Rows from SQLite pages that happened to be in the client's page cache: a partial, lower-status source. Values are as stored in the database file (64-bit integers and doubles, UTF-8 text, NULL kept); tables are covered only as far as their pages were cached.";
const SCAN_CHUNK: u64 = 16 * 1024 * 1024;
const ROWID_COLUMN: &str = "_rowid";
/// SQLite stores the database header in the first 100 bytes of page 1.
pub(crate) const PAGE1_HEADER: usize = 100;

/// Column that tells whether a recovered row equals a row of the RAM extraction on every common
/// column. Rows without such a match come mostly from reused cache slots whose bytes were partly
/// overwritten and must not be trusted where the table has a RAM counterpart.
pub const MATCHES_RAM_COLUMN: &str = "_matches_ram";

/// Rows recovered for one table.
#[derive(Debug, Clone)]
pub struct PageTable {
    /// Summary.
    pub entry: PageEntry,
    /// Rows equal to a RAM row, sorted by rowid: `_rowid`, then the schema columns the record holds.
    pub rows: Vec<Value>,
    /// Rows without an equal RAM row (mostly damaged residue of reused cache slots); kept apart.
    pub unmatched: Vec<Value>,
}

/// Summary of one table's recovered rows.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct PageEntry {
    /// Schema table.
    pub name: String,
    /// Page numbers the rows come from.
    pub pages: Vec<u32>,
    /// Rows written.
    pub rows: u64,
    /// How the pages were assigned: `root_page`, `btree`, `shape`, `ram_match`.
    pub assigned_by: Vec<String>,
    /// Rows equal to a row of the RAM extraction on every common column.
    pub rows_equal_to_ram: u64,
    /// Rows with no equal RAM row (filtered by the loader, or different).
    pub rows_not_in_ram: u64,
    /// Columns present in the recovered rows that the RAM extraction lacks.
    pub columns_not_in_ram: Vec<String>,
    /// Records with fewer values than the schema has columns (written before later columns were added;
    /// SQLite reads the missing columns as their DEFAULT).
    pub short_records: u64,
    /// Cells whose payload continues on overflow pages (not recovered).
    pub overflow_cells: u64,
    /// Rowids seen with different contents in different cached copies.
    pub conflicting_rowids: u64,
    /// The table's whole b-tree is cached (root page and every page it leads to), so the rows are the
    /// complete table as stored in the database file.
    pub complete: bool,
}

/// The result of a page-cache scan.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Recovery {
    /// Page-cache slots found.
    pub slots: u64,
    /// Distinct cached pages.
    pub distinct_pages: u64,
    /// Pages that are not table b-tree pages (or are damaged).
    pub unparsed_pages: u64,
    /// `sqlite_master` pages (skipped).
    pub schema_pages: u64,
    /// Table pages that could not be assigned to one table.
    pub unassigned_pages: u64,
    /// Tables with recovered rows.
    #[serde(skip)]
    pub tables: Vec<PageTable>,
    /// Summaries, in table order.
    pub entries: Vec<PageEntry>,
}

/// A cached page: page number and bytes.
pub(crate) type RawPage = (u32, Vec<u8>);

struct Cached {
    pgno: u32,
    page: Page,
}

/// Finds page-cache slots and returns `(pgno, page bytes)`, distinct by content.
pub(crate) fn scan(dump: &Minidump, p: &PagesSpec) -> Result<(u64, Vec<RawPage>)> {
    let mut slots = 0u64;
    let mut seen: BTreeSet<(u32, Vec<u8>)> = BTreeSet::new();
    let tail = p.pgno_offset + 8;
    let ranges: Vec<(u64, u64)> = dump.ranges().collect();
    for (start, size) in ranges {
        let mut at = start;
        while at < start + size {
            let n = SCAN_CHUNK.min(start + size - at);
            let extra = tail.min(start + size - at - n);
            let buf = dump.read(at, n + extra)?;
            let words = usize::try_from(n / 8).unwrap_or(0);
            for w in 0..words {
                let i = w * 8;
                let (Some(a), Some(b)) = (word(&buf, i), word(&buf, i + 8)) else {
                    break;
                };
                let q = at + i as u64;
                if a.checked_add(p.page_size) != Some(b) || q.checked_sub(a) != Some(p.slot_header)
                {
                    continue;
                }
                let Some(pgno) = buf
                    .get(i.saturating_add(usize::try_from(p.pgno_offset).unwrap_or(usize::MAX))..)
                    .and_then(|s| s.get(..4))
                else {
                    continue;
                };
                let pgno = u32::from_le_bytes([pgno[0], pgno[1], pgno[2], pgno[3]]);
                slots += 1;
                if let Ok(page) = dump.read(a, p.page_size) {
                    seen.insert((pgno, page));
                }
            }
            at += n;
        }
    }
    Ok((slots, seen.into_iter().collect()))
}

fn word(b: &[u8], i: usize) -> Option<u64> {
    b.get(i..i + 8)
        .and_then(|s| <[u8; 8]>::try_from(s).ok())
        .map(u64::from_le_bytes)
}

fn is_schema_page(pgno: u32, page: &Page) -> bool {
    if pgno == 1 {
        return true;
    }
    match page {
        Page::Leaf { records, .. } => records.iter().any(|(_, v)| {
            v.len() == 5 && matches!(v.first(), Some(Stored::Text(t)) if ["table", "index", "trigger", "view"].contains(&t.as_str()))
        }),
        Page::Interior { .. } => false,
    }
}

/// SQLite column affinity from the declared type.
fn affinity(decl: &str) -> char {
    if decl.contains("INT") {
        'i'
    } else if decl.contains("CHAR") || decl.contains("CLOB") || decl.contains("TEXT") {
        't'
    } else if decl.is_empty() || decl.contains("BLOB") {
        'b'
    } else if decl.contains("REAL") || decl.contains("FLOA") || decl.contains("DOUB") {
        'r'
    } else {
        'n'
    }
}

fn fits(table: &Table, records: &[(i64, Vec<Stored>)]) -> bool {
    !records.is_empty()
        && records.iter().all(|(_, vals)| {
            vals.len() <= table.columns.len()
                && vals.iter().zip(&table.columns).all(|(v, c)| {
                    matches!(
                        (affinity(&c.decl_type), v),
                        (_, Stored::Null)
                            | ('i', Stored::Int(_))
                            | ('t', Stored::Text(_))
                            | ('r', Stored::Int(_) | Stored::Real(_))
                            | ('n' | 'b', _)
                    )
                })
        })
}

fn row_of(table: &Table, rowid: i64, vals: &[Stored]) -> Option<Value> {
    let mut m = vec![(ROWID_COLUMN.to_owned(), Value::Int(rowid))];
    for (v, c) in vals.iter().zip(&table.columns) {
        let value = match v {
            Stored::Null if c.rowid_alias => Value::Int(rowid),
            other => other.to_value()?,
        };
        m.push((c.name.clone(), value));
    }
    Some(Value::Object(m))
}

fn as_json(v: &Value) -> Map<String, Json> {
    match serde_json::from_str::<Json>(&v.to_json()) {
        Ok(Json::Object(m)) => m,
        _ => Map::new(),
    }
}

fn matches_ram(row: &Map<String, Json>, ram: &[Map<String, Json>]) -> bool {
    ram.iter().any(|r| {
        let mut common = 0;
        let all =
            r.iter().all(
                |(k, v)| match row.iter().find(|(rk, _)| rk.eq_ignore_ascii_case(k)) {
                    Some((_, w)) => {
                        common += 1;
                        values_equal(v, w)
                    }
                    None => true,
                },
            );
        all && common > 0
    })
}

/// Scans the dump's page cache and recovers rows. `ram` is an extraction directory used to assign
/// ambiguous pages and to compare rows.
pub fn recover(
    dump: &Minidump,
    spec: &BuildSpec,
    schema: &Schema,
    ram: Option<&Path>,
) -> Result<Recovery> {
    let p = spec
        .pages
        .ok_or_else(|| Error::Build("the build file has no [pages] section".into()))?;
    let (slots, raw) = scan(dump, &p)?;
    let mut rec = Recovery {
        slots,
        distinct_pages: raw.len() as u64,
        ..Recovery::default()
    };
    let mut cached: Vec<Cached> = Vec::new();
    for (pgno, bytes) in raw {
        match parse(&bytes, if pgno == 1 { PAGE1_HEADER } else { 0 }) {
            Ok(page) if is_schema_page(pgno, &page) => rec.schema_pages += 1,
            Ok(page) => cached.push(Cached { pgno, page }),
            Err(_) => rec.unparsed_pages += 1,
        }
    }
    let ram_rows = |t: &str| -> Result<Vec<Map<String, Json>>> {
        match ram.map(|d| d.join(format!("{t}.jsonl"))) {
            Some(f) if f.is_file() => read_jsonl(&f),
            _ => Ok(Vec::new()),
        }
    };
    // Assignment: page index -> (table index, how).
    let mut assigned: BTreeMap<usize, (usize, &'static str)> = BTreeMap::new();
    let mut complete: BTreeSet<usize> = BTreeSet::new();
    for (ti, t) in schema.tables.iter().enumerate() {
        let Some(root) = t.root_page else { continue };
        let mut stack = vec![root];
        let mut visited = BTreeSet::new();
        let mut missing = 0usize;
        while let Some(pg) = stack.pop() {
            if !visited.insert(pg) {
                continue;
            }
            if !cached.iter().any(|c| c.pgno == pg) {
                missing += 1;
            }
            for (ci, c) in cached.iter().enumerate().filter(|(_, c)| c.pgno == pg) {
                match &c.page {
                    Page::Leaf { .. } => {
                        assigned.insert(ci, (ti, if pg == root { "root_page" } else { "btree" }));
                    }
                    Page::Interior { children } => stack.extend(children.iter().copied()),
                }
            }
        }
        if missing == 0 {
            complete.insert(ti);
        }
    }
    let mut ram_cache: BTreeMap<usize, Vec<Map<String, Json>>> = BTreeMap::new();
    for (ci, c) in cached.iter().enumerate() {
        let Page::Leaf { records, .. } = &c.page else {
            continue;
        };
        if assigned.contains_key(&ci) {
            continue;
        }
        let candidates: Vec<usize> = schema
            .tables
            .iter()
            .enumerate()
            .filter(|(_, t)| fits(t, records))
            .map(|(i, _)| i)
            .collect();
        if let [only] = candidates.as_slice() {
            assigned.insert(ci, (*only, "shape"));
            continue;
        }
        let mut best: Vec<(usize, usize)> = Vec::new();
        for ti in candidates {
            let Some(t) = schema.tables.get(ti) else {
                continue;
            };
            if let std::collections::btree_map::Entry::Vacant(slot) = ram_cache.entry(ti) {
                slot.insert(ram_rows(&t.name)?);
            }
            let rr = ram_cache.get(&ti).map_or(&[][..], Vec::as_slice);
            let hits = records
                .iter()
                .filter_map(|(id, v)| row_of(t, *id, v))
                .filter(|r| matches_ram(&as_json(r), rr))
                .count();
            if hits > 0 {
                best.push((hits, ti));
            }
        }
        best.sort_unstable_by(|a, b| b.cmp(a));
        match best.as_slice() {
            [(h, ti)] => {
                let _ = h;
                assigned.insert(ci, (*ti, "ram_match"));
            }
            [(h1, ti), (h2, _), ..] if h1 > h2 => {
                assigned.insert(ci, (*ti, "ram_match"));
            }
            _ => rec.unassigned_pages += 1,
        }
    }
    for (ti, t) in schema.tables.iter().enumerate() {
        let pages: Vec<(usize, &'static str)> = assigned
            .iter()
            .filter(|(_, (x, _))| *x == ti)
            .map(|(ci, (_, how))| (*ci, *how))
            .collect();
        if pages.is_empty() {
            continue;
        }
        let mut entry = PageEntry {
            name: t.name.clone(),
            complete: complete.contains(&ti),
            ..PageEntry::default()
        };
        let mut rows: Vec<Value> = Vec::new();
        for (ci, how) in &pages {
            let Some(Cached {
                pgno,
                page:
                    Page::Leaf {
                        records,
                        overflow_cells,
                    },
            }) = cached.get(*ci)
            else {
                continue;
            };
            entry.pages.push(*pgno);
            entry.overflow_cells += *overflow_cells as u64;
            if !entry.assigned_by.iter().any(|h| h == how) {
                entry.assigned_by.push((*how).to_owned());
            }
            for (id, vals) in records {
                if vals.len() < t.columns.len() {
                    entry.short_records += 1;
                }
                if let Some(r) = row_of(t, *id, vals) {
                    rows.push(r);
                }
            }
        }
        entry.pages.sort_unstable();
        entry.pages.dedup();
        entry.assigned_by.sort();
        rows.sort_by(|a, b| {
            a.get(ROWID_COLUMN)
                .unwrap_or(&Value::Null)
                .sort_cmp(b.get(ROWID_COLUMN).unwrap_or(&Value::Null))
                .then_with(|| a.to_json().cmp(&b.to_json()))
        });
        rows.dedup();
        entry.conflicting_rowids = rows
            .windows(2)
            .filter(|w| matches!(w, [a, b] if a.get(ROWID_COLUMN) == b.get(ROWID_COLUMN)))
            .count() as u64;
        let rr = match ram_cache.remove(&ti) {
            Some(r) => r,
            None => ram_rows(&t.name)?,
        };
        let ram_cols: BTreeSet<String> = rr
            .iter()
            .flat_map(|r| r.keys().map(|k| k.to_ascii_lowercase()))
            .collect();
        let mut extra: BTreeSet<String> = BTreeSet::new();
        for r in &mut rows {
            let j = as_json(r);
            let hit = matches_ram(&j, &rr);
            if hit {
                entry.rows_equal_to_ram += 1;
            } else {
                entry.rows_not_in_ram += 1;
            }
            if let Value::Object(m) = r {
                m.push((MATCHES_RAM_COLUMN.to_owned(), Value::Bool(hit)));
                for (k, _) in m.iter().skip(1) {
                    if k != MATCHES_RAM_COLUMN && !ram_cols.contains(&k.to_ascii_lowercase()) {
                        extra.insert(k.clone());
                    }
                }
            }
        }
        entry.columns_not_in_ram = t
            .columns
            .iter()
            .filter(|c| extra.contains(&c.name))
            .map(|c| c.name.clone())
            .collect();
        entry.rows = rows.len() as u64;
        rec.entries.push(entry.clone());
        let (matched, unmatched): (Vec<Value>, Vec<Value>) = rows
            .into_iter()
            .partition(|r| r.get(MATCHES_RAM_COLUMN) == Some(&Value::Bool(true)));
        rec.tables.push(PageTable {
            entry,
            rows: matched,
            unmatched,
        });
    }
    Ok(rec)
}

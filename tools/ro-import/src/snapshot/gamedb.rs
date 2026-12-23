//! The root of the `gamedb` origin (`tools/ro-gamedb export`, K265) and the cross-check against the
//! `ramtables` dump.
//!
//! The root is one export directory: its `inventory.json` must come from `ro-gamedb` and name the snapshot's
//! build. When both origins are given, every table that both hold is compared, and any difference stops the
//! snapshot before a file is copied: the client's database file and the tables the client holds in RAM are two
//! readings of the same data (`docs/tools/ro-gamedb.md` section 5).
//!
//! The comparison, per table:
//! - over the columns both sides have (the RAM extraction lacks a few columns of some tables);
//! - as multisets of rows (the RAM tables are in hash-map order, the file in rowid order);
//! - values are equal when they are the same integer or text, or the same 32-bit float (the client holds
//!   reals as `float`); NULL and the empty text equal 0 (the client's loader reads a NULL or empty cell as 0);
//! - a table in [`LATER_ROW_WINS`] keeps, of the file's rows with the same key, only the last (the loader
//!   overwrites the earlier one in its map).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::Path;

use ro_util::ClientBuild;
use serde::Deserialize;
use serde_json::Value;

use super::SnapshotError;
use super::take::allowed;

const INVENTORY: &str = "inventory.json";
/// The `tool` of an inventory written by `tools/ro-gamedb`.
pub(super) const GAMEDB_TOOL: &str = "ro-gamedb";

/// Tables of the database file that hold a key more than once, and the key: the client keeps the later row.
/// ITEMBASE of build 2026-12-17: Num 179127000, 508160000 and 810723000 twice (game-db comparison of
/// 2026-12-23).
pub(super) const LATER_ROW_WINS: &[(&str, &str)] = &[("ITEMBASE", "Num")];

#[derive(Deserialize)]
struct Inventory {
    tool: String,
    build: String,
    tables: Vec<InventoryTable>,
}

#[derive(Deserialize)]
struct InventoryTable {
    name: String,
    file: String,
}

/// The tables of the export at `root` (canonical), after checking that it is one of the snapshot's build.
pub(super) fn export_tables(
    root: &Path,
    build: &ClientBuild,
) -> Result<Vec<(String, String)>, SnapshotError> {
    let path = root.join(INVENTORY);
    let unreadable = |found: String| SnapshotError::GameDbExport {
        found,
        expected: build.to_string(),
    };
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(unreadable("no inventory.json".to_owned()));
        }
        Err(e) => return Err(SnapshotError::io(&path, e)),
    };
    let inventory: Inventory = serde_json::from_str(&text)
        .map_err(|e| unreadable(format!("an unreadable inventory.json ({e})")))?;
    if inventory.tool != GAMEDB_TOOL {
        return Err(unreadable(format!(
            "an inventory.json of `{}`",
            inventory.tool
        )));
    }
    if inventory.build != build.as_str() {
        return Err(unreadable(format!("build {}", inventory.build)));
    }
    Ok(inventory
        .tables
        .into_iter()
        .map(|t| (t.name, t.file))
        .collect())
}

/// A value as the comparison sees it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Cell {
    Number(i128),
    Float(u32),
    Text(String),
}

/// The largest float that still converts to an integer exactly in `Cell::Number`.
const INTEGRAL_LIMIT: f32 = 1.0e30;

fn cell(value: Option<&Value>) -> Cell {
    match value {
        None | Some(Value::Null) => Cell::Number(0),
        Some(Value::Bool(b)) => Cell::Number(i128::from(*b)),
        Some(Value::String(s)) if s.is_empty() => Cell::Number(0),
        Some(Value::String(s)) => Cell::Text(s.clone()),
        Some(Value::Number(n)) => {
            if let Some(i) = n.as_i64() {
                Cell::Number(i128::from(i))
            } else if let Some(u) = n.as_u64() {
                Cell::Number(i128::from(u))
            } else {
                #[allow(
                    clippy::cast_possible_truncation,
                    reason = "the client holds reals as 32-bit floats: the rounding is the comparison"
                )]
                let f = n.as_f64().unwrap_or(f64::NAN) as f32;
                if f.fract() == 0.0 && f.abs() < INTEGRAL_LIMIT {
                    #[allow(
                        clippy::cast_possible_truncation,
                        reason = "integral and below the limit"
                    )]
                    let i = f as i128;
                    Cell::Number(i)
                } else {
                    Cell::Float(f.to_bits())
                }
            }
        }
        // the exports hold no arrays or objects; compared by their text
        Some(other) => Cell::Text(other.to_string()),
    }
}

type Rows = Vec<serde_json::Map<String, Value>>;

fn read_rows(path: &Path, table: &str) -> Result<Rows, SnapshotError> {
    let text = fs::read_to_string(path).map_err(|e| SnapshotError::io(path, e))?;
    text.lines()
        .enumerate()
        .map(|(i, line)| {
            serde_json::from_str(line).map_err(|e| SnapshotError::OriginsDiffer {
                table: table.to_owned(),
                detail: format!("line {} is no JSON object ({e})", i + 1),
            })
        })
        .collect()
}

/// Drops the earlier rows with the same key, for a table of [`LATER_ROW_WINS`].
fn later_row_wins(table: &str, rows: Rows) -> Rows {
    let Some((_, key)) = LATER_ROW_WINS.iter().find(|(t, _)| *t == table) else {
        return rows;
    };
    let mut last: HashMap<Cell, usize> = HashMap::new();
    for (i, row) in rows.iter().enumerate() {
        last.insert(cell(row.get(*key)), i);
    }
    rows.into_iter()
        .enumerate()
        .filter(|(i, row)| last.get(&cell(row.get(*key))) == Some(i))
        .map(|(_, row)| row)
        .collect()
}

/// Compares every table both roots hold; returns the compared tables with their row counts. `ramtables` is
/// the taken dump directory. At least one table must be compared.
pub(super) fn cross_check(
    gamedb: &Path,
    tables: &[(String, String)],
    ramtables: &Path,
) -> Result<Vec<(String, usize)>, SnapshotError> {
    let mut compared = Vec::new();
    for (table, file) in tables {
        let ram = ramtables.join(file);
        if !ram.is_file() {
            continue;
        }
        let game = allowed(gamedb, &gamedb.join(file))?;
        let ram = allowed(ramtables, &ram)?;
        let game_rows = later_row_wins(table, read_rows(&game, table)?);
        let ram_rows = read_rows(&ram, table)?;
        compare(table, &game_rows, &ram_rows)?;
        compared.push((table.clone(), game_rows.len()));
    }
    if compared.is_empty() {
        return Err(SnapshotError::OriginsShareNoTable);
    }
    Ok(compared)
}

fn columns(rows: &Rows) -> BTreeSet<&str> {
    rows.iter()
        .flat_map(|r| r.keys().map(String::as_str))
        .collect()
}

fn compare(table: &str, game: &Rows, ram: &Rows) -> Result<(), SnapshotError> {
    let differ = |detail: String| SnapshotError::OriginsDiffer {
        table: table.to_owned(),
        detail,
    };
    if game.len() != ram.len() {
        return Err(differ(format!(
            "{} rows in the database file, {} in RAM",
            game.len(),
            ram.len()
        )));
    }
    let (game_columns, ram_columns) = (columns(game), columns(ram));
    let common: Vec<&str> = game_columns.intersection(&ram_columns).copied().collect();
    if common.is_empty() && !game.is_empty() {
        return Err(differ("no column in common".to_owned()));
    }
    let count = |rows: &Rows| {
        let mut counted: BTreeMap<Vec<Cell>, usize> = BTreeMap::new();
        for row in rows {
            let key: Vec<Cell> = common.iter().map(|c| cell(row.get(*c))).collect();
            *counted.entry(key).or_default() += 1;
        }
        counted
    };
    let (in_game, in_ram) = (count(game), count(ram));
    let missing = in_game
        .iter()
        .find(|(row, n)| in_ram.get(*row).unwrap_or(&0) != *n);
    if let Some((row, _)) = missing {
        let shown: Vec<String> = common
            .iter()
            .zip(row)
            .take(4)
            .map(|(c, v)| format!("{c}={v:?}"))
            .collect();
        let only_game: usize = in_game
            .iter()
            .map(|(r, n)| n.saturating_sub(*in_ram.get(r).unwrap_or(&0)))
            .sum();
        return Err(differ(format!(
            "{only_game} rows of the database file are not in RAM, e.g. {}",
            shown.join(", ")
        )));
    }
    Ok(())
}

#[cfg(test)]
#[path = "gamedb_tests.rs"]
mod tests;

//! The `ramtables` origin of a build without a memory dump, written from its `gamedb` export (K340).
//!
//! The listed RAM tables are tables of the client's game database, which the client loads into RAM. On
//! build 2026-12-17 the two readings were equal for every table both held (`docs/tools/ro-gamedb.md` section 5).
//! So, for a build whose RAM was not dumped, the tables are written from the database export in the form
//! `tools/ro-ramtables` gives them. The form comes from the dump of an earlier build (`like`): for every table
//! its columns, their stored types, the key and the columns the client does not load. Each value becomes what
//! the client's loader makes of it:
//! - an integer column takes the integer; NULL and the empty text become 0 (the loader reads them as 0); a value
//!   outside the stored width is refused;
//! - a `float32` column takes the value as a 32-bit float, written as its shortest round-trip decimal;
//! - a `bool` column takes 0 or 1 as false or true;
//! - a text column takes the text; NULL becomes the empty text;
//! - `_load_index` is the row's position in the database file (the client's map key of such a table).
//!
//! The columns are written in the order of the earlier dump's file (its first row), which is the order of the
//! client's struct, not of the inventory.
//!
//! A table of [`LATER_ROW_WINS`] keeps only the last row of a key, as the loader does. Rows are sorted by the key
//! as `ro-ramtables` sorts them. A table whose columns in the database differ from those of the earlier dump
//! is refused: its RAM form is then not known, and a memory dump is needed.
//!
//! `MMOCraftInfoLevel_ExpLevel` is no table of the database: it is the `ExpLevel` array of the
//! `MMOCraftInfoLevel` data assets the client loads, and it is written from the pak export
//! (`data/assets/pak_data_assets.jsonl` of a `ro-uexport` output). The assets are those the earlier dump read
//! (its containers); an asset of the pak export that is not among them is left out and named in the summary
//! (build 2026-12-17: `CareerDatabase/Others`, which the client does not load). The client's schema (`client_schema.sql`) is copied from the earlier dump, which is
//! right only because the column check above passed for every table.
//!
//! The output is a directory with `inventory.json`, so `ro-import snapshot --from ramtables=<out>` takes it like
//! a dump. Its inventory names the build, the earlier dump and the database file.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use ro_util::ClientBuild;
use serde::Deserialize;
use serde_json::{Map, Value};

use super::SnapshotError;
use super::gamedb::{LATER_ROW_WINS, export_tables};
use super::list::{LISTED, RAMTABLES_ORIGIN, SCHEMA_SOURCE};
use crate::paths::matches_pattern;

/// The file of an extraction that describes its tables.
const INVENTORY: &str = "inventory.json";
/// The `tool` written into the inventory of the output.
pub const FROM_GAMEDB_TOOL: &str = "ro-import ram-from-gamedb";
/// The column of a table whose key is the row's position in the client's map.
const LOAD_INDEX: &str = "_load_index";
/// The table that comes from the pak export, not from the database.
const EXP_LEVEL_TABLE: &str = "MMOCraftInfoLevel_ExpLevel";
/// The class of the data assets that hold it, and the array.
const EXP_LEVEL_CLASS: &str = "MMOCraftInfoLevel";
const EXP_LEVEL_ARRAY: &str = "ExpLevel";
/// Its two key columns: the asset's object path and the position in the array.
const OBJECT_COLUMN: &str = "_object";
const INDEX_COLUMN: &str = "_index";
/// The pak export file below a `ro-uexport` output.
const PAK_DATA_ASSETS: &str = "data/assets/pak_data_assets.jsonl";

/// What to read and where to write.
#[derive(Debug, Clone)]
pub struct FromGameDbOptions {
    pub build: ClientBuild,
    /// The `ro-gamedb export` of the build.
    pub gamedb: PathBuf,
    /// A `ro-ramtables` dump directory of an earlier build: the form of every table.
    pub like: PathBuf,
    /// The `ro-uexport` output of the build (for `MMOCraftInfoLevel_ExpLevel`).
    pub uexport: PathBuf,
    /// The new directory to write; it must not exist or be empty.
    pub out: PathBuf,
}

/// What was written: every table with its rows.
#[derive(Debug)]
pub struct FromGameDbSummary {
    pub tables: Vec<(String, usize)>,
    /// Career level assets of the pak export that the earlier dump did not read, left out.
    pub skipped_assets: Vec<String>,
}

#[derive(Deserialize)]
struct LikeInventory {
    build: String,
    tables: Vec<LikeTable>,
}

#[derive(Deserialize)]
struct LikeTable {
    name: String,
    #[serde(default)]
    sqlite: bool,
    status: String,
    #[serde(default)]
    key: Vec<String>,
    #[serde(default)]
    columns: Vec<LikeColumn>,
    #[serde(default)]
    columns_not_loaded: Vec<String>,
    #[serde(default)]
    containers: Vec<LikeContainer>,
}

#[derive(Deserialize)]
struct LikeContainer {
    #[serde(default)]
    at: String,
}

#[derive(Deserialize, Clone)]
struct LikeColumn {
    name: String,
    stored: String,
}

/// The kind of a column in the RAM form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Int { min: i128, max: i128 },
    Float32,
    Bool,
    Text,
}

fn kind(table: &str, column: &LikeColumn) -> Result<Kind, SnapshotError> {
    let int = |min: i128, max: i128| Ok(Kind::Int { min, max });
    match column.stored.as_str() {
        "int32" => int(i128::from(i32::MIN), i128::from(i32::MAX)),
        "int64" => int(i128::from(i64::MIN), i128::from(i64::MAX)),
        "uint8" | "enum8" => int(0, i128::from(u8::MAX)),
        "float32" => Ok(Kind::Float32),
        "bool" => Ok(Kind::Bool),
        "string" | "name" | "text" => Ok(Kind::Text),
        other => Err(form(
            table,
            format!(
                "column {} is stored as `{other}`, which this tool does not write",
                column.name
            ),
        )),
    }
}

fn form(table: &str, detail: String) -> SnapshotError {
    SnapshotError::RamForm {
        table: table.to_owned(),
        detail,
    }
}

/// One value in the RAM form.
#[derive(Debug, Clone, PartialEq)]
enum Out {
    Int(i128),
    Float32(f32),
    Bool(bool),
    Text(String),
}

impl Out {
    fn write(&self, out: &mut String) {
        match self {
            Out::Int(i) => {
                let _ = write!(out, "{i}");
            }
            // As tools/ro-ramtables: Rust's Display is the shortest round-trip decimal without an exponent.
            Out::Float32(f) => {
                let _ = write!(out, "{f}");
            }
            Out::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Out::Text(s) => write_str(out, s),
        }
    }

    /// The order of `tools/ro-ramtables` (`Value::sort_cmp`): numbers numerically, texts by code point.
    fn sort_cmp(&self, other: &Out) -> Ordering {
        fn rank(v: &Out) -> u8 {
            match v {
                Out::Bool(_) => 1,
                Out::Int(_) | Out::Float32(_) => 2,
                Out::Text(_) => 3,
            }
        }
        match (self, other) {
            (Out::Int(a), Out::Int(b)) => a.cmp(b),
            (Out::Bool(a), Out::Bool(b)) => a.cmp(b),
            (Out::Text(a), Out::Text(b)) => a.cmp(b),
            (Out::Float32(a), Out::Float32(b)) => a.total_cmp(b),
            (Out::Int(a), Out::Float32(b)) => integer_as_f64(*a).total_cmp(&f64::from(*b)),
            (Out::Float32(a), Out::Int(b)) => f64::from(*a).total_cmp(&integer_as_f64(*b)),
            (a, b) => rank(a).cmp(&rank(b)),
        }
    }
}

#[allow(
    clippy::cast_precision_loss,
    reason = "ordering of mixed numeric kinds only, as tools/ro-ramtables does"
)]
fn integer_as_f64(i: i128) -> f64 {
    i as f64
}

/// The JSON string form of `tools/ro-ramtables` (`value.rs`).
fn write_str(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if u32::from(c) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// The value of a database cell for a column of `kind`.
fn convert(
    table: &str,
    column: &str,
    kind: Kind,
    value: Option<&Value>,
) -> Result<Out, SnapshotError> {
    let refused = |what: String| form(table, format!("column {column}: {what}"));
    let empty = matches!(value, None | Some(Value::Null))
        || matches!(value, Some(Value::String(s)) if s.is_empty());
    match kind {
        Kind::Text => match value {
            None | Some(Value::Null) => Ok(Out::Text(String::new())),
            Some(Value::String(s)) => Ok(Out::Text(s.clone())),
            Some(Value::Number(n)) => Ok(Out::Text(n.to_string())),
            Some(other) => Err(refused(format!("{other} is no text"))),
        },
        _ if empty => Ok(match kind {
            Kind::Float32 => Out::Float32(0.0),
            Kind::Bool => Out::Bool(false),
            _ => Out::Int(0),
        }),
        Kind::Int { min, max } => {
            let i =
                integer(value).ok_or_else(|| refused(format!("{} is no integer", shown(value))))?;
            if i < min || i > max {
                return Err(refused(format!("{i} is outside the stored width")));
            }
            Ok(Out::Int(i))
        }
        Kind::Bool => match integer(value) {
            Some(0) => Ok(Out::Bool(false)),
            Some(1) => Ok(Out::Bool(true)),
            _ => Err(refused(format!("{} is no 0 or 1", shown(value)))),
        },
        Kind::Float32 => match value {
            Some(Value::Number(n)) => {
                let f = n
                    .as_f64()
                    .ok_or_else(|| refused(format!("{n} is no number")))?;
                #[allow(
                    clippy::cast_possible_truncation,
                    reason = "the client holds the value as a 32-bit float: the rounding is the conversion"
                )]
                let f = f as f32;
                if !f.is_finite() {
                    return Err(refused(format!("{n} is no finite 32-bit float")));
                }
                Ok(Out::Float32(f))
            }
            other => Err(refused(format!("{} is no number", shown(other)))),
        },
    }
}

fn shown(value: Option<&Value>) -> String {
    value.map_or_else(|| "nothing".to_owned(), ToString::to_string)
}

/// An integer cell: a JSON integer, or a real without a fraction (SQLite REAL affinity).
fn integer(value: Option<&Value>) -> Option<i128> {
    let Some(Value::Number(n)) = value else {
        return None;
    };
    if let Some(i) = n.as_i64() {
        return Some(i128::from(i));
    }
    if let Some(u) = n.as_u64() {
        return Some(i128::from(u));
    }
    let f = n.as_f64()?;
    if f.fract() != 0.0 || !f.is_finite() || f.abs() > 9.0e15 {
        return None;
    }
    #[allow(
        clippy::cast_possible_truncation,
        reason = "integral and below 2^53, so exact"
    )]
    Some(f as i128)
}

/// A table in the RAM form: its column names in order and its rows.
struct Written {
    columns: Vec<String>,
    rows: Vec<Vec<Out>>,
}

impl Written {
    fn sort(&mut self, table: &str, key: &[String]) -> Result<(), SnapshotError> {
        let positions: Vec<usize> = key
            .iter()
            .map(|k| {
                self.columns
                    .iter()
                    .position(|c| c == k)
                    .ok_or_else(|| form(table, format!("the key column {k} is not written")))
            })
            .collect::<Result<_, _>>()?;
        self.rows.sort_by(|a, b| {
            positions
                .iter()
                .map(|p| a[*p].sort_cmp(&b[*p]))
                .find(|o| *o != Ordering::Equal)
                .unwrap_or(Ordering::Equal)
        });
        Ok(())
    }

    /// Puts the columns into `order`, which must name the same columns.
    fn reorder(&mut self, table: &str, order: &[String]) -> Result<(), SnapshotError> {
        let same: BTreeSet<&String> = order.iter().collect();
        if same != self.columns.iter().collect::<BTreeSet<_>>() || order.len() != self.columns.len()
        {
            return Err(form(
                table,
                format!(
                    "the earlier dump's file has the columns {order:?}, its inventory {:?}",
                    self.columns
                ),
            ));
        }
        let from: Vec<usize> = order
            .iter()
            .filter_map(|c| self.columns.iter().position(|x| x == c))
            .collect();
        for row in &mut self.rows {
            let old = std::mem::take(row);
            *row = from.iter().filter_map(|i| old.get(*i).cloned()).collect();
        }
        self.columns = order.to_vec();
        Ok(())
    }

    fn text(&self) -> String {
        let mut out = String::new();
        for row in &self.rows {
            out.push('{');
            for (i, (column, value)) in self.columns.iter().zip(row).enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_str(&mut out, column);
                out.push(':');
                value.write(&mut out);
            }
            out.push_str("}\n");
        }
        out
    }
}

/// Writes the listed RAM tables of `options.build` from its database export (see the module documentation).
pub fn ram_tables_from_gamedb(
    options: &FromGameDbOptions,
) -> Result<FromGameDbSummary, SnapshotError> {
    let gamedb = canonical(&options.gamedb)?;
    let exported: BTreeMap<String, String> = export_tables(&gamedb, &options.build)?
        .into_iter()
        .collect();
    let like = read_like(&options.like)?;
    let gamedb_columns = gamedb_columns(&gamedb)?;
    prepare_out(&options.out)?;

    let listed = |name: &str| {
        let file = format!("{name}.jsonl");
        LISTED
            .iter()
            .any(|l| l.origin == RAMTABLES_ORIGIN && matches_pattern(l.source, &file))
    };
    let mut written = Vec::new();
    let mut skipped_assets = Vec::new();
    for table in like.tables.iter().filter(|t| listed(&t.name)) {
        let order = column_order(&options.like, &table.name)?;
        let mut out = if table.name == EXP_LEVEL_TABLE {
            let (out, skipped) = exp_level(table, &options.uexport)?;
            skipped_assets = skipped;
            out
        } else if table.sqlite && matches!(table.status.as_str(), "extracted" | "empty") {
            let file = exported.get(&table.name).ok_or_else(|| {
                form(
                    &table.name,
                    "the database export has no such table".to_owned(),
                )
            })?;
            let columns = gamedb_columns.get(&table.name).cloned().unwrap_or_default();
            database_table(table, &gamedb.join(file), &columns)?
        } else {
            return Err(form(
                &table.name,
                format!(
                    "neither a table of the database nor {EXP_LEVEL_TABLE} (status `{}`)",
                    table.status
                ),
            ));
        };
        if let Some(order) = order {
            out.reorder(&table.name, &order)?;
        }
        out.sort(&table.name, &table.key)?;
        let path = options.out.join(format!("{}.jsonl", table.name));
        fs::write(&path, out.text()).map_err(|e| SnapshotError::io(&path, e))?;
        written.push((table.name.clone(), out.rows.len()));
    }
    let schema = options.like.join(SCHEMA_SOURCE);
    let target = options.out.join(SCHEMA_SOURCE);
    fs::copy(&schema, &target).map_err(|e| SnapshotError::io(&schema, e))?;
    write_inventory(options, &like.build, &written)?;
    Ok(FromGameDbSummary {
        tables: written,
        skipped_assets,
    })
}

/// The column names of the first row of the earlier dump's file of `table`, in their order; `None` for an
/// empty or missing file.
fn column_order(like: &Path, table: &str) -> Result<Option<Vec<String>>, SnapshotError> {
    let path = like.join(format!("{table}.jsonl"));
    let Ok(text) = fs::read_to_string(&path) else {
        return Ok(None);
    };
    let Some(line) = text.lines().next() else {
        return Ok(None);
    };
    let keys: OrderedKeys = serde_json::from_str(line)
        .map_err(|e| form(table, format!("{}: line 1 ({e})", path.display())))?;
    Ok(Some(keys.0))
}

/// The keys of a JSON object in their order (`serde_json::Map` sorts them).
struct OrderedKeys(Vec<String>);

impl<'de> Deserialize<'de> for OrderedKeys {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Keys;
        impl<'de> serde::de::Visitor<'de> for Keys {
            type Value = OrderedKeys;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a JSON object")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> Result<OrderedKeys, A::Error> {
                let mut keys = Vec::new();
                while let Some(key) = map.next_key::<String>()? {
                    map.next_value::<serde::de::IgnoredAny>()?;
                    keys.push(key);
                }
                Ok(OrderedKeys(keys))
            }
        }
        deserializer.deserialize_map(Keys)
    }
}

fn canonical(path: &Path) -> Result<PathBuf, SnapshotError> {
    path.canonicalize().map_err(|e| SnapshotError::io(path, e))
}

fn read_like(dir: &Path) -> Result<LikeInventory, SnapshotError> {
    let path = dir.join(INVENTORY);
    let text = fs::read_to_string(&path).map_err(|e| SnapshotError::io(&path, e))?;
    serde_json::from_str(&text)
        .map_err(|e| form(INVENTORY, format!("{}: unreadable ({e})", path.display())))
}

#[derive(Deserialize)]
struct GameDbInventory {
    tables: Vec<GameDbTable>,
}

#[derive(Deserialize)]
struct GameDbTable {
    name: String,
    #[serde(default)]
    columns: Vec<String>,
}

/// The columns of every table of the database export, as its inventory names them.
fn gamedb_columns(gamedb: &Path) -> Result<HashMap<String, Vec<String>>, SnapshotError> {
    let path = gamedb.join(INVENTORY);
    let text = fs::read_to_string(&path).map_err(|e| SnapshotError::io(&path, e))?;
    let inventory: GameDbInventory = serde_json::from_str(&text)
        .map_err(|e| form(INVENTORY, format!("{}: unreadable ({e})", path.display())))?;
    Ok(inventory
        .tables
        .into_iter()
        .map(|t| (t.name, t.columns))
        .collect())
}

fn prepare_out(out: &Path) -> Result<(), SnapshotError> {
    if out.exists() {
        let mut entries = fs::read_dir(out).map_err(|e| SnapshotError::io(out, e))?;
        if entries.next().is_some() {
            return Err(SnapshotError::AlreadyExists(out.to_owned()));
        }
    }
    fs::create_dir_all(out).map_err(|e| SnapshotError::io(out, e))
}

/// A table of the database in the form of `table`. `columns` are the table's columns in the database.
fn database_table(
    table: &LikeTable,
    path: &Path,
    columns: &[String],
) -> Result<Written, SnapshotError> {
    let name = table.name.as_str();
    // The columns must be those the earlier dump knew, loaded or not.
    let known: BTreeSet<&str> = table
        .columns
        .iter()
        .map(|c| c.name.as_str())
        .filter(|c| *c != LOAD_INDEX)
        .chain(table.columns_not_loaded.iter().map(String::as_str))
        .collect();
    let now: BTreeSet<&str> = columns.iter().map(String::as_str).collect();
    if known != now {
        let gone: Vec<&str> = known.difference(&now).copied().collect();
        let new: Vec<&str> = now.difference(&known).copied().collect();
        return Err(form(
            name,
            format!(
                "its columns changed (gone: {gone:?}, new: {new:?}); its RAM form is not known, take a memory dump"
            ),
        ));
    }
    let kinds: Vec<(LikeColumn, Option<Kind>)> = table
        .columns
        .iter()
        .map(|c| {
            if c.name == LOAD_INDEX {
                Ok((c.clone(), None))
            } else {
                kind(name, c).map(|k| (c.clone(), Some(k)))
            }
        })
        .collect::<Result<_, _>>()?;

    let text = fs::read_to_string(path).map_err(|e| SnapshotError::io(path, e))?;
    let mut rows: Vec<Map<String, Value>> = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let row: Map<String, Value> = serde_json::from_str(line)
            .map_err(|e| form(name, format!("line {} is no JSON object ({e})", i + 1)))?;
        rows.push(row);
    }
    let rows = later_row_wins(name, rows);
    let mut written = Written {
        columns: kinds.iter().map(|(c, _)| c.name.clone()).collect(),
        rows: Vec::with_capacity(rows.len()),
    };
    for (position, row) in rows.iter().enumerate() {
        let mut out = Vec::with_capacity(kinds.len());
        for (column, kind) in &kinds {
            out.push(match kind {
                None => Out::Int(i128::try_from(position).unwrap_or(i128::MAX)),
                Some(kind) => convert(name, &column.name, *kind, row.get(&column.name))?,
            });
        }
        written.rows.push(out);
    }
    Ok(written)
}

/// Keeps the last row of each key for a table of [`LATER_ROW_WINS`], in the order of the file.
fn later_row_wins(table: &str, rows: Vec<Map<String, Value>>) -> Vec<Map<String, Value>> {
    let Some((_, key)) = LATER_ROW_WINS.iter().find(|(t, _)| *t == table) else {
        return rows;
    };
    let text =
        |row: &Map<String, Value>| row.get(*key).map(ToString::to_string).unwrap_or_default();
    let mut last: HashMap<String, usize> = HashMap::new();
    for (i, row) in rows.iter().enumerate() {
        last.insert(text(row), i);
    }
    rows.into_iter()
        .enumerate()
        .filter(|(i, row)| last.get(&text(row)) == Some(i))
        .map(|(_, row)| row)
        .collect()
}

#[derive(Deserialize)]
struct PakRecord {
    exports: Vec<PakExport>,
}

#[derive(Deserialize)]
struct PakExport {
    #[serde(rename = "Type")]
    kind: Option<String>,
    #[serde(rename = "Name")]
    name: Option<String>,
    #[serde(rename = "Package")]
    package: Option<String>,
    #[serde(rename = "Properties")]
    properties: Option<Map<String, Value>>,
}

/// `MMOCraftInfoLevel_ExpLevel` from the pak export: one row per element of the `ExpLevel` of each asset the
/// earlier dump read; the other assets are returned by name.
fn exp_level(table: &LikeTable, uexport: &Path) -> Result<(Written, Vec<String>), SnapshotError> {
    let name = table.name.as_str();
    let kinds: Vec<(String, Kind)> = table
        .columns
        .iter()
        .map(|c| kind(name, c).map(|k| (c.name.clone(), k)))
        .collect::<Result<_, _>>()?;
    let path = uexport.join(PAK_DATA_ASSETS);
    let text = fs::read_to_string(&path).map_err(|e| SnapshotError::io(&path, e))?;
    // Two spellings of one path are two records with the same content: the object path decides.
    let mut arrays: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for (i, line) in text.lines().enumerate() {
        let record: PakRecord = serde_json::from_str(line)
            .map_err(|e| form(name, format!("{PAK_DATA_ASSETS} line {}: {e}", i + 1)))?;
        for export in record.exports {
            if export.kind.as_deref() != Some(EXP_LEVEL_CLASS) {
                continue;
            }
            let (Some(package), Some(object)) = (export.package, export.name) else {
                return Err(form(name, "an asset without package or name".to_owned()));
            };
            let array = match export
                .properties
                .and_then(|mut p| p.remove(EXP_LEVEL_ARRAY))
            {
                Some(Value::Array(a)) => a,
                None => Vec::new(),
                Some(other) => {
                    return Err(form(
                        name,
                        format!("{package}: {EXP_LEVEL_ARRAY} is {other}"),
                    ));
                }
            };
            let path = format!("{package}.{object}");
            if arrays.get(&path).is_some_and(|seen| *seen != array) {
                return Err(form(name, format!("{path}: two copies differ")));
            }
            arrays.entry(path).or_insert(array);
        }
    }
    let loaded: BTreeSet<&str> = table.containers.iter().map(|c| c.at.as_str()).collect();
    if let Some(missing) = loaded.iter().find(|at| !arrays.contains_key(**at)) {
        return Err(form(name, format!("the pak export has no asset {missing}")));
    }
    let skipped: Vec<String> = arrays
        .keys()
        .filter(|path| !loaded.contains(path.as_str()))
        .cloned()
        .collect();
    let mut written = Written {
        columns: [OBJECT_COLUMN, INDEX_COLUMN]
            .into_iter()
            .map(str::to_owned)
            .chain(kinds.iter().map(|(c, _)| c.clone()))
            .collect(),
        rows: Vec::new(),
    };
    for (object, array) in arrays
        .iter()
        .filter(|(path, _)| loaded.contains(path.as_str()))
    {
        for (index, element) in array.iter().enumerate() {
            let Value::Object(element) = element else {
                return Err(form(name, format!("{object}[{index}] is no struct")));
            };
            let mut out = vec![
                Out::Text(object.clone()),
                Out::Int(i128::try_from(index).unwrap_or(i128::MAX)),
            ];
            for (column, kind) in &kinds {
                let value = element
                    .get(column)
                    .ok_or_else(|| form(name, format!("{object}[{index}] has no {column}")))?;
                out.push(convert(name, column, *kind, Some(value))?);
            }
            written.rows.push(out);
        }
    }
    Ok((written, skipped))
}

fn write_inventory(
    options: &FromGameDbOptions,
    like_build: &str,
    written: &[(String, usize)],
) -> Result<(), SnapshotError> {
    let like = options
        .like
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tables: Vec<Value> = written
        .iter()
        .map(|(name, rows)| {
            let source = if name == EXP_LEVEL_TABLE { "uexport" } else { "gamedb" };
            serde_json::json!({ "name": name, "file": format!("{name}.jsonl"), "rows": rows, "source": source })
        })
        .collect();
    let inventory = serde_json::json!({
        "tool": FROM_GAMEDB_TOOL,
        "build": options.build.as_str(),
        "dump": Value::Null,
        "form_of": { "dump": like, "build": like_build },
        "note": "no memory dump (K340): the tables are the client's game database (ro-gamedb export) in the form of the earlier dump; MMOCraftInfoLevel_ExpLevel is the pak export",
        "tables": tables,
    });
    let text = serde_json::to_string_pretty(&inventory)
        .map_err(|e| form("inventory.json", e.to_string()))?;
    let path = options.out.join(INVENTORY);
    fs::write(&path, text + "\n").map_err(|e| SnapshotError::io(&path, e))
}

#[cfg(test)]
#[path = "from_gamedb_tests.rs"]
mod tests;

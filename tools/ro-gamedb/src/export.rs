//! The export: every table of the deciphered database as `<TABLE>.jsonl` (one JSON object per row, in rowid
//! order, the columns in table order, NULL kept as `null`), then `inventory.json` with the hashes. The
//! inventory comes last, so a directory without one is no export.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use ro_util::ClientBuild;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::Error;
use crate::cipher::{Key, PAGE_SIZE, decrypt};
use crate::sqlite::{Table, Value, read_tables};

/// The `tool` of the inventory, which `ro-import snapshot` checks for the origin `gamedb`.
pub const TOOL: &str = "ro-gamedb";
/// Version of the layout of the export.
pub const FORMAT: u32 = 1;
pub const INVENTORY_FILE: &str = "inventory.json";
pub const TABLE_SUFFIX: &str = ".jsonl";

/// What the export holds; written as `inventory.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Inventory {
    pub tool: String,
    pub format: u32,
    pub build: ClientBuild,
    /// The enciphered file as read; `None` when the input was a database that is deciphered already
    /// (`--plain`).
    pub pak: Option<FileFacts>,
    /// The deciphered database (kept in memory only, never written).
    pub database: DatabaseFacts,
    pub tables: Vec<TableFacts>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileFacts {
    /// File name only, no directory.
    pub name: String,
    pub bytes: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DatabaseFacts {
    pub bytes: u64,
    pub sha256: String,
    pub page_size: u32,
    pub pages: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TableFacts {
    pub name: String,
    pub file: String,
    pub rows: u64,
    pub columns: Vec<String>,
    /// SHA-256 of the written file.
    pub sha256: String,
}

fn sha256(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn len(bytes: &[u8]) -> u64 {
    u64::try_from(bytes.len()).unwrap_or(u64::MAX)
}

/// Deciphers `pak`, reads its tables and writes them into `out`, which must be new or empty.
pub fn export(
    pak: &[u8],
    pak_name: &str,
    key: &Key,
    build: &ClientBuild,
    out: &Path,
) -> Result<Inventory, Error> {
    ensure_empty(out)?;
    let database = decrypt(pak, key)?;
    let pak = FileFacts {
        name: pak_name.to_owned(),
        bytes: len(pak),
        sha256: sha256(pak),
    };
    write_export(&database, Some(pak), build, out)
}

/// Reads the tables of a database that is deciphered already (the same bytes [`export`] deciphers) and writes
/// them into `out`, which must be new or empty. The inventory then names no `pak`.
pub fn export_plain(database: &[u8], build: &ClientBuild, out: &Path) -> Result<Inventory, Error> {
    ensure_empty(out)?;
    write_export(database, None, build, out)
}

fn write_export(
    database: &[u8],
    pak: Option<FileFacts>,
    build: &ClientBuild,
    out: &Path,
) -> Result<Inventory, Error> {
    let tables = read_tables(database)?;
    check_names(&tables)?;

    fs::create_dir_all(out).map_err(Error::io(out))?;
    let mut facts = Vec::with_capacity(tables.len());
    for table in &tables {
        let text = render(table)?;
        let file = format!("{}{TABLE_SUFFIX}", table.name);
        let path = out.join(&file);
        fs::write(&path, &text).map_err(Error::io(&path))?;
        facts.push(TableFacts {
            name: table.name.clone(),
            file,
            rows: u64::try_from(table.rows.len()).unwrap_or(u64::MAX),
            columns: table.columns.iter().map(|c| c.name.clone()).collect(),
            sha256: sha256(text.as_bytes()),
        });
    }
    let inventory = Inventory {
        tool: TOOL.to_owned(),
        format: FORMAT,
        build: build.clone(),
        pak,
        database: DatabaseFacts {
            bytes: len(database),
            sha256: sha256(database),
            page_size: u32::try_from(PAGE_SIZE).unwrap_or(u32::MAX),
            pages: len(database) / u64::try_from(PAGE_SIZE).unwrap_or(u64::MAX),
        },
        tables: facts,
    };
    let path = out.join(INVENTORY_FILE);
    let mut json = serde_json::to_string_pretty(&inventory).map_err(|e| Error::Value {
        table: INVENTORY_FILE.to_owned(),
        what: e.to_string(),
    })?;
    json.push('\n');
    fs::write(&path, json).map_err(Error::io(&path))?;
    Ok(inventory)
}

fn ensure_empty(out: &Path) -> Result<(), Error> {
    match fs::read_dir(out) {
        Ok(mut entries) => match entries.next() {
            None => Ok(()),
            Some(_) => Err(Error::NotEmpty(out.to_owned())),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(Error::io(out)(e)),
    }
}

/// A table name becomes a file name: letters, digits and `_` only, and no two names that differ only in
/// case (Windows file systems ignore case).
fn check_names(tables: &[Table]) -> Result<(), Error> {
    let mut seen = BTreeSet::new();
    for table in tables {
        if table.name.is_empty()
            || !table
                .name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            return Err(Error::Unsupported(format!(
                "table name {:?} is no file name",
                table.name
            )));
        }
        if !seen.insert(table.name.to_ascii_lowercase()) {
            return Err(Error::Unsupported(format!(
                "two tables are named {} apart from case",
                table.name
            )));
        }
    }
    Ok(())
}

/// The JSONL text of a table.
pub fn render(table: &Table) -> Result<String, Error> {
    let keys: Vec<String> = table
        .columns
        .iter()
        .map(|c| serde_json::to_string(&c.name))
        .collect::<Result<_, _>>()
        .map_err(|e| Error::Value {
            table: table.name.clone(),
            what: e.to_string(),
        })?;
    let mut text = String::new();
    for row in &table.rows {
        text.push('{');
        for (i, (key, value)) in keys.iter().zip(row).enumerate() {
            if i > 0 {
                text.push(',');
            }
            text.push_str(key);
            text.push(':');
            match value {
                Value::Null => text.push_str("null"),
                Value::Integer(n) => text.push_str(&n.to_string()),
                Value::Real(f) if f.is_finite() => {
                    text.push_str(&serde_json::to_string(f).map_err(|e| Error::Value {
                        table: table.name.clone(),
                        what: e.to_string(),
                    })?)
                }
                Value::Real(f) => {
                    return Err(Error::Value {
                        table: table.name.clone(),
                        what: format!("{f} is no JSON number"),
                    });
                }
                Value::Text(s) => {
                    text.push_str(&serde_json::to_string(s).map_err(|e| Error::Value {
                        table: table.name.clone(),
                        what: e.to_string(),
                    })?)
                }
            }
        }
        text.push_str("}\n");
    }
    Ok(text)
}

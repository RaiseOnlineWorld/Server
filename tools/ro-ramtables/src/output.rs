//! Writing an extraction: one JSONL file per table (rows sorted by key, one compact JSON object per
//! line, `\n` line ends) and `inventory.json`. A table whose read failed leaves no file; a table with a
//! failed check is written as `<TABLE>.check_failed.jsonl`; stale files of earlier runs are removed.

use std::path::Path;

use crate::error::{Error, Result};
use crate::extract::Extracted;
use crate::inventory::{Inventory, Status};

/// Infix of the file a table with a failed check is written to (`<TABLE>.check_failed.jsonl`), so
/// that nothing picks it up as a valid table.
pub const FAILED_SUFFIX: &str = "check_failed";

/// Infix of the page-cache file holding rows without an equal RAM row (`<TABLE>.unmatched.jsonl`).
pub const UNMATCHED_SUFFIX: &str = "unmatched";

/// Writes the tables and the inventory into `dir` (created if missing).
pub fn write(dir: &Path, inventory: &Inventory, tables: &[Extracted]) -> Result<()> {
    let io = |path: &Path| {
        let path = path.to_owned();
        move |source| Error::Io { path, source }
    };
    std::fs::create_dir_all(dir).map_err(io(dir))?;
    for t in tables {
        let normal = dir.join(format!("{}.jsonl", t.entry.name));
        let failed = dir.join(format!("{}.{FAILED_SUFFIX}.jsonl", t.entry.name));
        for stale in [&normal, &failed] {
            match std::fs::remove_file(stale) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(io(stale)(e)),
                _ => {}
            }
        }
        let path = match t.entry.status {
            Status::Error => continue,
            Status::CheckFailed => failed,
            _ => normal,
        };
        let mut text = String::new();
        for r in &t.rows {
            r.write_json(&mut text);
            text.push('\n');
        }
        std::fs::write(&path, text).map_err(io(&path))?;
    }
    let path = dir.join("inventory.json");
    let mut json =
        serde_json::to_string_pretty(inventory).map_err(|e| Error::Build(e.to_string()))?;
    json.push('\n');
    std::fs::write(&path, json).map_err(io(&path))?;
    Ok(())
}

/// Writes the rows recovered from cached pages (one JSONL per table) and `pages-inventory.json`.
pub fn write_pages(dir: &Path, dump_name: &str, rec: &crate::pages::Recovery) -> Result<()> {
    let io = |path: &Path| {
        let path = path.to_owned();
        move |source| Error::Io { path, source }
    };
    std::fs::create_dir_all(dir).map_err(io(dir))?;
    for t in &rec.tables {
        let unmatched = format!("{}.{UNMATCHED_SUFFIX}.jsonl", t.entry.name);
        for (rows, file) in [
            (&t.rows, format!("{}.jsonl", t.entry.name)),
            (&t.unmatched, unmatched),
        ] {
            let path = dir.join(file);
            if rows.is_empty() {
                match std::fs::remove_file(&path) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(io(&path)(e)),
                    _ => continue,
                }
            }
            let mut text = String::new();
            for r in rows {
                r.write_json(&mut text);
                text.push('\n');
            }
            std::fs::write(&path, text).map_err(io(&path))?;
        }
    }
    let path = dir.join("pages-inventory.json");
    let doc = serde_json::json!({ "dump": dump_name, "status": "page_cache", "note": crate::pages::NOTE, "scan": rec });
    let mut json = serde_json::to_string_pretty(&doc).map_err(|e| Error::Build(e.to_string()))?;
    json.push('\n');
    std::fs::write(&path, json).map_err(io(&path))?;
    Ok(())
}

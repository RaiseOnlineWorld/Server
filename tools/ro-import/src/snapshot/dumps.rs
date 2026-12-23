//! The root of the `ramtables` origin: which `tools/ro-ramtables` dump is taken, and the check that the
//! other dumps of the same build agree with it.
//!
//! Rule: a directory that holds `inventory.json` is one dump and is taken as is. Otherwise every
//! subdirectory that holds one is a dump of the client build; the first by name (byte order) is taken
//! and every listed file must be byte-identical in all the others. The tool writes the same tables from
//! every dump of one build (`docs/data/live-ram-tables.md`), so a difference means a dump of another
//! patch or a broken run, and nothing is copied. Every dump's inventory must name the snapshot's build.

use std::fs;
use std::path::{Path, PathBuf};

use ro_util::ClientBuild;
use serde::Deserialize;

use super::SnapshotError;
use super::facts::describe;
use super::list::SCHEMA_SOURCE;

/// The file `tools/ro-ramtables` writes into every dump directory next to the tables.
const INVENTORY: &str = "inventory.json";

/// The tool's name for a table whose check failed (`tools/ro-ramtables/src/output.rs`).
pub(super) const CHECK_FAILED_SUFFIX: &str = ".check_failed.jsonl";

/// The part of `inventory.json` read here.
#[derive(Deserialize)]
struct Inventory {
    build: String,
}

/// The dumps below a `ramtables` root, the taken one first. `root` is canonical.
pub(super) fn dumps(root: &Path, build: &ClientBuild) -> Result<Vec<PathBuf>, SnapshotError> {
    let mut found = Vec::new();
    if root.join(INVENTORY).is_file() {
        found.push(root.to_owned());
    } else {
        for entry in fs::read_dir(root).map_err(|e| SnapshotError::io(root, e))? {
            let path = entry.map_err(|e| SnapshotError::io(root, e))?.path();
            if path.join(INVENTORY).is_file() {
                found.push(path);
            }
        }
        found.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
    }
    if found.is_empty() {
        return Err(SnapshotError::NoDump(root.to_owned()));
    }
    for dump in &found {
        check_build(dump, build)?;
    }
    Ok(found)
}

fn check_build(dump: &Path, build: &ClientBuild) -> Result<(), SnapshotError> {
    let path = dump.join(INVENTORY);
    let text = fs::read_to_string(&path).map_err(|e| SnapshotError::io(&path, e))?;
    let found = match serde_json::from_str::<Inventory>(&text) {
        Ok(inventory) if inventory.build == build.as_str() => return Ok(()),
        Ok(inventory) => inventory.build,
        Err(e) => format!("unreadable ({e})"),
    };
    Err(SnapshotError::DumpBuild {
        dump: dump_name(dump),
        found,
        expected: build.to_string(),
    })
}

/// Checks that `relative` (below the taken dump, with `/`) has the sha256 `sha256` in every other dump.
///
/// Only the files the taken dump provides for the list are compared, one call each: a file that exists
/// only in another dump is not looked at, and unlisted tables may differ.
pub(super) fn check_same(
    others: &[PathBuf],
    relative: &str,
    sha256: &str,
) -> Result<(), SnapshotError> {
    for other in others {
        let differs = || SnapshotError::DumpsDiffer {
            file: relative.to_owned(),
            dump: dump_name(other),
        };
        let path = other.join(relative);
        if !path.is_file() {
            return Err(differs());
        }
        super::take::allowed(other, &path)?;
        if describe(&path, relative, |_| Ok(()))?.sha256 != sha256 {
            return Err(differs());
        }
    }
    Ok(())
}

/// Refuses a file name of a dump that is not a table: a failed check or a page-cache side file.
/// `matches` says whether a table file of that name would be on the list.
pub(super) fn check_name(
    name: &str,
    matches: impl Fn(&str) -> bool,
) -> Result<bool, SnapshotError> {
    if let Some(table) = name.strip_suffix(CHECK_FAILED_SUFFIX) {
        if matches(&format!("{table}.jsonl")) {
            return Err(SnapshotError::CheckFailed(name.to_owned()));
        }
        return Ok(false);
    }
    if !matches(name) {
        return Ok(false);
    }
    // The client's schema is no table; it is listed by its full name.
    if name == SCHEMA_SOURCE {
        return Ok(true);
    }
    let stem = name.strip_suffix(".jsonl").unwrap_or(name);
    if stem.contains('.') {
        return Err(SnapshotError::NotATable(name.to_owned()));
    }
    Ok(true)
}

fn dump_name(dump: &Path) -> String {
    dump.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

//! The path guard: captures with live credentials never reach a snapshot (R-SEC-1, spec 18.4).

use std::path::Path;

use super::SnapshotError;

/// Part of the name of capture directories and files.
const CAPTURES: &str = "captures";
/// Part of the name of files with live session keys.
const SESSION_KEYS: &str = "session-keys";

/// Refuses a path with any directory or file name that contains `captures` or `session-keys`, in any
/// case and with either separator.
///
/// The path is checked as written and, if it exists, also as the real path behind it, so `..`, symbolic
/// links and junctions do not help. A path that only passes through such a directory is refused too.
pub fn snapshot_file_allowed(path: &Path) -> Result<(), SnapshotError> {
    let check = |candidate: &Path| {
        check_names(candidate).map_err(|reason| SnapshotError::Forbidden {
            path: path.to_owned(),
            reason,
        })
    };
    check(path)?;
    match path.canonicalize() {
        Ok(real) => check(&real),
        // Nothing to copy; the caller gets the error when it opens the file.
        Err(_) => Ok(()),
    }
}

fn check_names(path: &Path) -> Result<(), &'static str> {
    let text = path.to_string_lossy().to_lowercase();
    let names: Vec<&str> = text
        .split(['/', '\\'])
        .filter(|name| !name.is_empty())
        .collect();
    if names.iter().any(|name| name.contains(SESSION_KEYS)) {
        return Err("files with session keys are never copied");
    }
    if names.iter().any(|name| name.contains(CAPTURES)) {
        return Err("captures are never copied");
    }
    Ok(())
}

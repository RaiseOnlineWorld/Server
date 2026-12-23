//! Reading a file once for its sha256, its number of lines and whatever else looks at the lines.

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

use sha2::{Digest, Sha256};

use super::SnapshotError;
use super::manifest::has_rows;

/// What the manifest records about the content of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Facts {
    /// Lower-case hex.
    pub sha256: String,
    /// Number of lines, for JSONL files.
    pub rows: Option<u64>,
}

/// Reads the file at `path`, which is called `name` in the snapshot. `on_line` sees every line with its line ending.
/// A blank line in a JSONL file is an error, so the number of rows is the number of lines.
pub(super) fn describe(
    path: &Path,
    name: &str,
    mut on_line: impl FnMut(&[u8]) -> std::io::Result<()>,
) -> Result<Facts, SnapshotError> {
    let io = |e| SnapshotError::io(path, e);
    let mut reader = BufReader::new(File::open(path).map_err(io)?);
    let mut hasher = Sha256::new();
    let mut line = Vec::new();
    let mut lines: usize = 0;
    loop {
        line.clear();
        if reader.read_until(b'\n', &mut line).map_err(io)? == 0 {
            break;
        }
        lines += 1;
        if has_rows(name) && line.trim_ascii().is_empty() {
            return Err(SnapshotError::BlankLine {
                file: name.to_owned(),
                line: lines,
            });
        }
        hasher.update(&line);
        on_line(&line).map_err(io)?;
    }
    Ok(Facts {
        sha256: hex::encode(hasher.finalize()),
        rows: if has_rows(name) {
            u64::try_from(lines).ok()
        } else {
            None
        },
    })
}

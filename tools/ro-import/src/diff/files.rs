//! Reading the lines of two versions of a file and leaving out what is the same in both.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

use sha2::{Digest, Sha256};

use crate::error::{ImportError, io_error};
use crate::snapshot::{FileEntry, ManifestLines, Snapshot, read_whole};

/// The place of a line in its file. Lines of the level export are tens of megabytes, so only the ones
/// in work are held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Line {
    /// Counted from 1.
    pub number: usize,
    offset: u64,
    len: usize,
}

/// The lines of the older and of the newer file that have no equal line in the other, in file order.
/// Both files are checked against their manifests.
pub(super) fn unmatched_lines(
    old: (&Snapshot, &FileEntry),
    new: (&Snapshot, &FileEntry),
) -> Result<(Vec<Line>, Vec<Line>), ImportError> {
    let (old, new) = (hashed_lines(old)?, hashed_lines(new)?);
    Ok((without(&old, &new), without(&new, &old)))
}

/// A line with the hash of its content.
type Hashed = (Vec<u8>, Line);

fn hashed_lines((snapshot, file): (&Snapshot, &FileEntry)) -> Result<Vec<Hashed>, ImportError> {
    let mut lines = ManifestLines::open(snapshot, file)?;
    let mut found = Vec::new();
    let mut text = Vec::new();
    let mut offset = 0_u64;
    for number in 1.. {
        if !lines.next_line(&mut text)? {
            break;
        }
        let line = Line {
            number,
            offset,
            len: text.len(),
        };
        found.push((Sha256::digest(&text).to_vec(), line));
        offset += text.len() as u64;
    }
    Ok(found)
}

/// The lines of `lines` left when every line of `other` has taken one equal line away.
fn without(lines: &[Hashed], other: &[Hashed]) -> Vec<Line> {
    let mut counts: HashMap<&[u8], usize> = HashMap::new();
    for (hash, _) in other {
        *counts.entry(hash.as_slice()).or_default() += 1;
    }
    let mut left = Vec::new();
    for (hash, line) in lines {
        match counts.get_mut(hash.as_slice()) {
            Some(count) if *count > 0 => *count -= 1,
            _ => left.push(*line),
        }
    }
    left
}

/// The content of one line.
pub(super) fn read_line(
    (snapshot, file): (&Snapshot, &FileEntry),
    line: Line,
) -> Result<Vec<u8>, ImportError> {
    let path = snapshot.path_of(&file.path);
    let mut text = vec![0; line.len];
    let mut source = File::open(&path).map_err(|e| io_error(&path, e))?;
    source
        .seek(SeekFrom::Start(line.offset))
        .and_then(|_| source.read_exact(&mut text))
        .map_err(|e| io_error(&path, e))?;
    Ok(text)
}

/// A whole text file, checked against the manifest.
pub(super) fn read_text(snapshot: &Snapshot, file: &FileEntry) -> Result<String, ImportError> {
    String::from_utf8(read_whole(snapshot, file)?).map_err(|e| row_error(&file.path, 1, e))
}

pub(super) fn row_error(file: &str, line: usize, msg: impl ToString) -> ImportError {
    ImportError::Row {
        file: file.to_owned(),
        line,
        location: None,
        path: ".".to_owned(),
        msg: msg.to_string(),
    }
}

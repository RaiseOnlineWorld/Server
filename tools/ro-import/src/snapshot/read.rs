//! Reading a snapshot file for the import while checking that it is still the file of the manifest.
//!
//! The hash is taken from the very bytes that become rows, so a file that changes after the import
//! checked it can never be imported.

use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;

use sha2::{Digest, Sha256};

use super::{FileEntry, Snapshot};
use crate::error::{ImportError, io_error};

/// The lines of a snapshot file. At the end of the file its sha256 and number of rows are compared
/// with the manifest.
pub(crate) struct ManifestLines {
    entry: FileEntry,
    path: PathBuf,
    reader: BufReader<File>,
    hasher: Sha256,
    lines: u64,
}

impl ManifestLines {
    pub fn open(snapshot: &Snapshot, entry: &FileEntry) -> Result<Self, ImportError> {
        let path = snapshot.path_of(&entry.path);
        let file = File::open(&path).map_err(|e| io_error(&path, e))?;
        Ok(Self {
            entry: entry.clone(),
            reader: BufReader::new(file),
            path,
            hasher: Sha256::new(),
            lines: 0,
        })
    }

    /// Reads the next line, with its line ending, into `line`. `false` at the end of the file, after
    /// the comparison with the manifest succeeded.
    pub fn next_line(&mut self, line: &mut Vec<u8>) -> Result<bool, ImportError> {
        line.clear();
        let read = self
            .reader
            .read_until(b'\n', line)
            .map_err(|e| io_error(&self.path, e))?;
        if read == 0 {
            let rows = self.entry.rows.map(|_| self.lines);
            compare(&self.entry, &self.hasher.clone().finalize(), rows)?;
            return Ok(false);
        }
        self.hasher.update(&*line);
        self.lines += 1;
        Ok(true)
    }
}

/// Reads a whole snapshot file and compares it with the manifest.
pub(crate) fn read_whole(snapshot: &Snapshot, entry: &FileEntry) -> Result<Vec<u8>, ImportError> {
    let path = snapshot.path_of(&entry.path);
    let mut bytes = Vec::new();
    File::open(&path)
        .and_then(|mut file| file.read_to_end(&mut bytes))
        .map_err(|e| io_error(&path, e))?;
    let rows = entry
        .rows
        .map(|_| bytes.split_inclusive(|&b| b == b'\n').count() as u64);
    compare(entry, &Sha256::digest(&bytes), rows)?;
    Ok(bytes)
}

fn compare(entry: &FileEntry, sha256: &[u8], rows: Option<u64>) -> Result<(), ImportError> {
    if hex::encode(sha256) != entry.sha256 || rows != entry.rows {
        return Err(ImportError::Manifest(format!(
            "`{}` changed while it was imported: it is no longer the file of the manifest",
            entry.path
        )));
    }
    Ok(())
}

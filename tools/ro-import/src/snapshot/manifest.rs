//! The manifest: which files a snapshot consists of, with their hashes and row counts.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use ro_util::ClientBuild;
use serde::{Deserialize, Serialize};

use super::guard::snapshot_file_allowed;
use crate::paths::check_relative;

/// Length of a sha256 in hex digits.
const SHA256_HEX_LEN: usize = 64;

/// One data file of a snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileEntry {
    /// Path relative to the snapshot directory, with `/`.
    pub path: String,
    /// The pipeline or tool that produced the file: a key of [`Manifest::source_root`].
    pub origin: String,
    /// Lower-case hex.
    pub sha256: String,
    /// Number of lines; only for `.jsonl` files, where every line is a row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rows: Option<u64>,
}

/// `manifest.toml` of a snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub client_build: ClientBuild,
    /// RFC 3339, UTC.
    pub created_at: String,
    /// The command that regenerates the snapshot.
    pub generated_by: String,
    /// Origin to name of the directory its files came from, without any personal path.
    pub source_root: BTreeMap<String, String>,
    /// Sorted by path (byte order).
    #[serde(rename = "file")]
    pub files: Vec<FileEntry>,
}

/// `true` for files whose lines are rows.
pub(crate) fn has_rows(path: &str) -> bool {
    path.ends_with(".jsonl")
}

impl Manifest {
    /// Parses and checks a manifest. The error is the reason it is rejected.
    pub fn parse(text: &str) -> Result<Self, String> {
        let manifest: Self = toml::from_str(text).map_err(|e| e.to_string())?;
        if manifest.files.is_empty() {
            return Err("the manifest lists no files".to_owned());
        }
        // Compared without case: Windows would store two such files as one.
        let mut seen = BTreeSet::new();
        for file in &manifest.files {
            let reject = |reason: &str| Err(format!("file `{}`: {reason}", file.path));
            if let Err(reason) = check_relative(&file.path) {
                return reject(reason);
            }
            if !manifest.source_root.contains_key(&file.origin) {
                return reject("its origin has no source_root");
            }
            if file.path.contains('*') {
                return reject("the path contains `*`");
            }
            if snapshot_file_allowed(Path::new(&file.path)).is_err() {
                return reject("captures never belong to a snapshot");
            }
            let is_hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
            if file.sha256.len() != SHA256_HEX_LEN || !file.sha256.bytes().all(is_hex) {
                return reject("sha256 is not 64 lower-case hex digits");
            }
            if file.rows.is_some() != has_rows(&file.path) {
                return reject("`rows` is needed for .jsonl files and only for them");
            }
            if !seen.insert(file.path.to_lowercase()) {
                return reject("listed twice");
            }
        }
        Ok(manifest)
    }

    /// The text of `manifest.toml`.
    pub(super) fn render(&self) -> Result<String, toml::ser::Error> {
        let body = toml::to_string(self)?;
        Ok(format!(
            "# Files of one client build snapshot. Written by `ro-import snapshot`; do not edit.\n\
             # The files themselves are not in git (spec 18.4).\n{body}"
        ))
    }

    /// The differences between the files of two manifests, one line each.
    pub(super) fn differences(committed: &[FileEntry], found: &[FileEntry]) -> Vec<String> {
        let mut lines = Vec::new();
        for file in committed {
            match found.iter().find(|f| f.path == file.path) {
                None => lines.push(format!("  missing: {}", file.path)),
                Some(f) if f != file => lines.push(format!("  changed: {}", file.path)),
                Some(_) => {}
            }
        }
        for file in found {
            if !committed.iter().any(|f| f.path == file.path) {
                lines.push(format!("  new: {}", file.path));
            }
        }
        lines
    }
}

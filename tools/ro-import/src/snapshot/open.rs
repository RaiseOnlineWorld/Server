//! Opening a snapshot for reading and checking it against its manifest.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use ro_util::ClientBuild;

use super::facts::describe;
use super::{FileEntry, Manifest};
use crate::error::{ImportError, io_error};
use crate::paths::{MANIFEST_FILE, matches_pattern};

/// A snapshot whose directory holds exactly the files of its manifest. Contents are checked by
/// [`Snapshot::verify`], for the files that are read.
#[derive(Debug, Clone)]
pub struct Snapshot {
    dir: PathBuf,
    manifest: Manifest,
}

impl Snapshot {
    /// Opens the snapshot of `build` in `dir`. Refuses the manifest of another build, missing files,
    /// files that are not in the manifest, and links.
    pub fn open(dir: &Path, build: &ClientBuild) -> Result<Self, ImportError> {
        let path = dir.join(MANIFEST_FILE);
        let fail = |reason: String| ImportError::Manifest(format!("{}: {reason}", path.display()));
        let text = std::fs::read_to_string(&path).map_err(|e| fail(e.to_string()))?;
        let manifest = Manifest::parse(&text).map_err(&fail)?;
        if manifest.client_build != *build {
            return Err(fail(format!(
                "it belongs to build {}, not {build}",
                manifest.client_build
            )));
        }
        let mut on_disk = BTreeSet::new();
        list_files(dir, "", &mut on_disk)?;
        for file in &manifest.files {
            if !on_disk.remove(&file.path) {
                return Err(fail(format!(
                    "file `{}` is missing in the snapshot; fill it with `ro-import snapshot`",
                    file.path
                )));
            }
        }
        if let Some(extra) = on_disk.first() {
            return Err(fail(format!(
                "`{extra}` is in the snapshot directory but not in the manifest"
            )));
        }
        Ok(Self {
            dir: dir.to_owned(),
            manifest,
        })
    }

    /// The manifest.
    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    /// Where a file of the snapshot is on disk.
    pub fn path_of(&self, file: &str) -> PathBuf {
        self.dir.join(file)
    }

    /// The files of one source block in the byte order of their paths. Every pattern must match, and
    /// no file may match twice: its rows would be read twice.
    pub fn resolve(&self, patterns: &[String]) -> Result<Vec<FileEntry>, ImportError> {
        let mut files: Vec<FileEntry> = Vec::new();
        for pattern in patterns {
            let mut matched = false;
            for file in &self.manifest.files {
                if !matches_pattern(pattern, &file.path) {
                    continue;
                }
                matched = true;
                if files.contains(file) {
                    return Err(ImportError::Manifest(format!(
                        "`{}` matches more than one file pattern of the same source block",
                        file.path
                    )));
                }
                files.push(file.clone());
            }
            if !matched {
                return Err(ImportError::Manifest(format!(
                    "no file of the snapshot matches `{pattern}`"
                )));
            }
        }
        files.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(files)
    }

    /// Compares the content of `files` with the manifest: sha256 and number of rows.
    pub fn verify(&self, files: &[FileEntry]) -> Result<(), ImportError> {
        for file in files {
            let found = describe(&self.path_of(&file.path), &file.path, |_| Ok(()))
                .map_err(|e| ImportError::Manifest(e.to_string()))?;
            if found.sha256 != file.sha256 {
                return Err(ImportError::Manifest(format!(
                    "`{}` was changed: its sha256 is not the one in the manifest",
                    file.path
                )));
            }
            if found.rows != file.rows {
                return Err(ImportError::Manifest(format!(
                    "`{}` has {} rows, the manifest says {}",
                    file.path,
                    found.rows.unwrap_or(0),
                    file.rows.unwrap_or(0)
                )));
            }
        }
        Ok(())
    }
}

/// Adds every file below `dir` except the manifest, as paths relative to the snapshot.
fn list_files(dir: &Path, prefix: &str, files: &mut BTreeSet<String>) -> Result<(), ImportError> {
    for entry in std::fs::read_dir(dir).map_err(|e| io_error(dir, e))? {
        let entry = entry.map_err(|e| io_error(dir, e))?;
        let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
        let kind = entry.file_type().map_err(|e| io_error(&entry.path(), e))?;
        if kind.is_dir() {
            list_files(&entry.path(), &format!("{name}/"), files)?;
        } else if !kind.is_file() {
            return Err(ImportError::Manifest(format!(
                "`{name}` in the snapshot directory is a link or special file"
            )));
        } else if name != MANIFEST_FILE {
            files.insert(name);
        }
    }
    Ok(())
}

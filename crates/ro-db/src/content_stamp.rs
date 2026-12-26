//! The identity of what an import reads: the manifest of a build's snapshot (it names every source
//! file with its hash) and the mapping files.
//!
//! `ro-import` writes the stamp of its run into `content.import_meta.source_sha256`; `ro-server`
//! carries the stamp of the files it was built with (its `build.rs` includes this very file) and
//! compares ([`crate::stale_imports`]). So a corrected snapshot or mapping of the SAME client build
//! asks for a new import too (data review N-2). This file uses `std` and `sha2` only.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::{fs, io};

use sha2::{Digest, Sha256};

/// Adds the path to an io error, so that a failed build or import names the file.
fn at(path: &Path) -> impl Fn(io::Error) -> io::Error {
    move |error| io::Error::new(error.kind(), format!("{}: {error}", path.display()))
}

/// The mapping files of `dir`: every `<table>.toml` that does not start with `_`, by name. The same
/// rule as `ro-import`'s loader.
fn mapping_files(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir).map_err(at(dir))? {
        let path = entry.map_err(at(dir))?.path();
        let is_mapping = path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.ends_with(".toml") && !name.starts_with('_'));
        if is_mapping {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

/// SHA-256 (hexadecimal) over the manifest and every mapping file: the name, the length and the
/// bytes of each, so that no two different sets read the same.
///
/// # Errors
/// A file or the folder that cannot be read, named.
pub fn content_stamp(manifest: &Path, mapping_dir: &Path) -> io::Result<String> {
    let mut hasher = Sha256::new();
    let mut files = vec![manifest.to_owned()];
    files.extend(mapping_files(mapping_dir)?);
    for path in &files {
        let bytes = fs::read(path).map_err(at(path))?;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        hasher.update(format!("{name}\n{}\n", bytes.len()));
        hasher.update(&bytes);
    }
    let mut hex = String::with_capacity(64);
    for byte in hasher.finalize().iter() {
        // Writing to a String never fails.
        let _ = write!(hex, "{byte:02x}");
    }
    Ok(hex)
}

//! Embedded migrations: `sqlx::migrate!` reads the migration folders at compile time, so a new or
//! changed migration file must rebuild this crate.
//!
//! `rerun-if-changed` makes cargo run this script again and recompile the crate. A compile cache
//! does not see that: sccache (the queue builds, K130) remembers which files rustc read for one
//! set of arguments and environment, and takes that list again while those files are unchanged. A
//! new migration is in no such list, because only the macro lists the folder. The cache key then
//! stays the same and the cache returns the object with the old migration set.
//!
//! This script therefore exports a hash of every migration file as `RO_MIGRATION_SET_STAMP`, and
//! `migrate.rs` reads it with `env!`. The stamp is then part of rustc's environment, so the
//! remembered list no longer applies, and it is an input rustc reports (`env-dep` in its
//! dep-info), so it is part of the cache key. Another migration set is another stamp and so
//! another cache entry.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::{fs, io};

const MIGRATIONS: &str = "../../migrations";

/// Adds the path to an io error, so that a failed build names the folder or file.
fn at(path: &Path) -> impl Fn(io::Error) -> io::Error {
    move |error| io::Error::new(error.kind(), format!("{}: {error}", path.display()))
}

/// The folders (`root` included) and the files below `root`, each list sorted.
fn walk(root: &Path) -> io::Result<(Vec<PathBuf>, Vec<PathBuf>)> {
    let mut folders = vec![root.to_path_buf()];
    let mut files = Vec::new();
    let mut next = 0;
    while let Some(folder) = folders.get(next).cloned() {
        next += 1;
        for entry in fs::read_dir(&folder).map_err(at(&folder))? {
            let path = entry.map_err(at(&folder))?.path();
            if path.is_dir() {
                folders.push(path);
            } else {
                files.push(path);
            }
        }
    }
    folders.sort();
    files.sort();
    Ok((folders, files))
}

/// Hash of the path and the bytes of every file, in the given order. It changes when a file is
/// added, removed, renamed or edited.
fn stamp(files: &[PathBuf]) -> io::Result<u64> {
    let mut hasher = DefaultHasher::new();
    for file in files {
        file.hash(&mut hasher);
        fs::read(file).map_err(at(file))?.hash(&mut hasher);
    }
    Ok(hasher.finish())
}

#[allow(
    clippy::print_stdout,
    reason = "build scripts talk to cargo through stdout"
)]
fn main() -> io::Result<()> {
    let (folders, files) = walk(Path::new(MIGRATIONS))?;
    // Every folder gets its own line. With the root alone, cargo on Windows misses a file moved
    // out of a subfolder: nothing but the subfolder's time changes, and cargo takes that from the
    // root's listing, which NTFS updates late. The stamp then stays, the cache remembers the
    // smaller set under it, and returns that set when the file is back.
    for folder in &folders {
        println!("cargo::rerun-if-changed={}", folder.display());
    }
    println!(
        "cargo::rustc-env=RO_MIGRATION_SET_STAMP={:016x}",
        stamp(&files)?
    );
    Ok(())
}

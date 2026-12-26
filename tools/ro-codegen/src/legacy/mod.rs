//! Converters from the prototype's legacy sources to catalog files (K36: rerun on every client
//! patch).
//!
//! - [`enums`]: the enum records of the UE5CEDumper dump, with the corrections of
//!   `legacy/enum-fixes.toml`.
//! - [`tcp`]: the TCP field matrix of the prototype, with the decisions of `legacy/tcp-fixes.toml`,
//!   and the Phase 1 marker computed from the Dorion login capture.
//!
//! - [`udp`]: replicated classes and structs (class net cache, RepLayout tables, dump, SDK header),
//!   [`rpc`]: every RPC (class net cache, c2s registry, value matrix), [`nmt`]: the control channel
//!   messages checked against the NMT corpus, [`constants`]: unavoidable constants. Their decisions
//!   are in `legacy/udp-fixes.toml`; build values go to the build layer (R-PROTO-11).
//!
//! All write whole files; the written files may be maintained by hand afterwards. Every imported
//! text passes [`text::guard_hits`], so that no captured secret reaches the catalog (R-SEC-1).
//!
//! The `phase` key the TCP, NMT, RPC and class importers write is a seed, not the owning phase: it
//! marks what the Dorion login capture holds ([`tcp::mark_phase1`] and its NMT, RPC and class
//! counterparts), which the import's own Phase 1 checks and reports read. The committed catalog
//! carries the owning phase of every record by hand instead (K112, the implementation matrix, Task
//! 39b): the rerun comparison of the `full` tests ignores `phase` (`tests/common/legacy.rs`
//! `MATRIX_KEYS`), and an import never overwrites a file that has the matrix keys
//! (`refuse_to_drop_decisions`).

pub mod channels;
pub mod constants;
mod emit;
pub mod enums;
pub mod nmt;
pub mod rpc;
mod sources;
pub mod tcp;
pub mod text;
pub mod udp;
mod udp_fixes;
pub mod ue;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Why a legacy source could not be converted.
#[derive(Debug, thiserror::Error)]
pub enum LegacyError {
    /// A file could not be read or written.
    #[error("{path}: {source}", path = .path.display())]
    Io {
        /// The file.
        path: PathBuf,
        /// The cause.
        source: std::io::Error,
    },
    /// A line or document of a source is not what the converter expects.
    #[error("{file}:{line}: {message}")]
    Source {
        /// The file name.
        file: String,
        /// Line, counted from 1; 0 when the whole document is meant.
        line: usize,
        /// What is wrong.
        message: String,
    },
    /// A committed fix table cannot be read.
    #[error("fix table {table}: {message}")]
    Fixes {
        /// The table file.
        table: &'static str,
        /// What is wrong.
        message: String,
    },
    /// The source and the fix tables do not fit together, or a rule of the conversion is broken.
    #[error("{0}")]
    Convert(String),
}

/// What an import wrote.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportSummary {
    /// The written files, relative to the output directory, with `/` separators.
    pub files: Vec<String>,
    /// Number of top-level records written (enums or opcodes).
    pub records: usize,
    /// Things the user should know that do not stop the import.
    pub warnings: Vec<String>,
    /// What the import found, for the report (for example the Phase 1 boundary).
    pub notes: Vec<String>,
}

/// Writes `files` (relative path, content) below `out`, creating directories.
fn write_files(out: &Path, files: &BTreeMap<String, String>) -> Result<Vec<String>, LegacyError> {
    let mut written = Vec::with_capacity(files.len());
    for (relative, content) in files {
        let path = out.join(relative);
        refuse_to_drop_decisions(&path, content)?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|source| LegacyError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        std::fs::write(&path, content).map_err(|source| LegacyError::Io {
            path: path.clone(),
            source,
        })?;
        written.push(relative.clone());
    }
    Ok(written)
}

/// The import knows no user decisions (`decision` keys, K85) and no implementation matrix
/// (`impl` keys, K112: with them the file also carries the hand-set owning `phase` of each record).
/// A file that carries some is hand-maintained from then on, so overwriting it would silently drop
/// them: stop instead.
fn refuse_to_drop_decisions(path: &Path, new: &str) -> Result<(), LegacyError> {
    let Ok(old) = std::fs::read_to_string(path) else {
        return Ok(());
    };
    for (key, what) in [
        (
            "decision = ",
            "`decision` keys (user decisions such as K85)",
        ),
        (
            "impl = ",
            "`impl` and `phase` keys (the K112 implementation matrix)",
        ),
    ] {
        let has = |text: &str| text.lines().any(|l| l.starts_with(key));
        if has(&old) && !has(new) {
            return Err(LegacyError::Convert(format!(
                "{}: the file carries {what} that the import would drop; re-annotate the imported file by hand or write to another directory",
                path.display()
            )));
        }
    }
    Ok(())
}

/// Warnings for the `*.toml` files below `out` that this run did not write (`written` relative,
/// with `/`): they are left over from an earlier run or written by hand, and the catalog loader
/// would still read them. They are not deleted.
fn stale_files(out: &Path, written: &[String]) -> Result<Vec<String>, LegacyError> {
    let mut stale = Vec::new();
    let mut pending = vec![out.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let entries = std::fs::read_dir(&dir).map_err(|source| LegacyError::Io {
            path: dir.clone(),
            source,
        })?;
        for entry in entries {
            let path = entry
                .map_err(|source| LegacyError::Io {
                    path: dir.clone(),
                    source,
                })?
                .path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|e| e == "toml") {
                let relative = path
                    .strip_prefix(out)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/");
                if !written.contains(&relative) {
                    stale.push(relative);
                }
            }
        }
    }
    stale.sort();
    Ok(stale
        .into_iter()
        .map(|f| {
            format!(
                "{f} in the output directory was not written by this run; remove it if it is left \
                 over from an earlier run"
            )
        })
        .collect())
}

/// [`stale_files`] limited to the files whose relative path starts with one of `prefixes` or is in
/// `written`: other commands write the rest of `out`.
pub(crate) fn stale_files_in(
    out: &Path,
    written: &[String],
    prefixes: &[&str],
) -> Result<Vec<String>, LegacyError> {
    let all = stale_files(out, written)?;
    Ok(all
        .into_iter()
        .filter(|w| prefixes.iter().any(|p| w.starts_with(p)))
        .collect())
}

/// Reads a whole text file.
fn read(path: &Path) -> Result<String, LegacyError> {
    std::fs::read_to_string(path).map_err(|source| LegacyError::Io {
        path: path.to_path_buf(),
        source,
    })
}

/// The file name of `path` for messages and `source` texts.
fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_import_refuses_to_drop_decisions() {
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
        let file = dir.path().join("structs.toml");
        let with = "[[struct]]
name = \"S\"
decision = \"K85\"
";
        let without = "[[struct]]
name = \"S\"
";
        let files =
            |content: &str| BTreeMap::from([("structs.toml".to_owned(), content.to_owned())]);
        // Vacuum guard: without decisions in the old file the write goes through.
        std::fs::write(&file, without).unwrap_or_else(|e| panic!("write: {e}"));
        assert!(write_files(dir.path(), &files(without)).is_ok());
        std::fs::write(&file, with).unwrap_or_else(|e| panic!("write: {e}"));
        let err = write_files(dir.path(), &files(without))
            .err()
            .map(|e| e.to_string());
        assert!(err.is_some_and(|m| m.contains("decision")));
        assert_eq!(std::fs::read_to_string(&file).ok().as_deref(), Some(with));
        assert!(write_files(dir.path(), &files(with)).is_ok());
    }

    #[test]
    fn an_import_refuses_to_drop_matrix_keys() {
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
        let file = dir.path().join("rpcs.toml");
        let with = "[[rpc]]
name = \"R\"
phase = 4
impl = \"none\"
";
        let without = "[[rpc]]
name = \"R\"
";
        let files = |content: &str| BTreeMap::from([("rpcs.toml".to_owned(), content.to_owned())]);
        // Vacuum guard: without matrix keys in the old file the write goes through.
        std::fs::write(&file, without).unwrap_or_else(|e| panic!("write: {e}"));
        assert!(write_files(dir.path(), &files(without)).is_ok());
        std::fs::write(&file, with).unwrap_or_else(|e| panic!("write: {e}"));
        let err = write_files(dir.path(), &files(without))
            .err()
            .map(|e| e.to_string());
        assert!(err.is_some_and(|m| m.contains("K112")));
        assert_eq!(std::fs::read_to_string(&file).ok().as_deref(), Some(with));
    }
}

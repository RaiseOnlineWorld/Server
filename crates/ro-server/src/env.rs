//! `.env` loading.

use std::path::Path;

use anyhow::{Context, anyhow};

/// Loads the first `.env` found in `start` or one of its parent directories.
///
/// A missing file is fine. A malformed file is an error that names the file (and the line
/// number when known) but never echoes its content, which may hold a password (R-SEC-1).
/// Variables already set in the real environment win over the file.
pub fn load_dotenv_from(start: &Path) -> anyhow::Result<()> {
    let Some(file) = start
        .ancestors()
        .map(|d| d.join(".env"))
        .find(|p| p.is_file())
    else {
        return Ok(());
    };
    match dotenvy::from_path(&file) {
        Ok(()) => Ok(()),
        Err(dotenvy::Error::LineParse(_, index)) => Err(anyhow!(
            "malformed {} (parse error at character {index}; content not shown)",
            file.display()
        )),
        Err(dotenvy::Error::Io(e)) => Err(e).with_context(|| format!("reading {}", file.display())),
        Err(_) => Err(anyhow!("cannot load {}", file.display())),
    }
}

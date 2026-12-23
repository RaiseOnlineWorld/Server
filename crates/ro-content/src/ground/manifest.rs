//! The `manifest.json` of a ground folder (`docs/phase-4/ground-height.md` section 7d) and the load
//! of its grids.

use std::path::{Component, Path, PathBuf};

use ro_util::ClientBuild;
use serde::Deserialize;

use super::{GroundGrids, RozhError, rozh};

/// The manifest's file name in a ground folder.
pub const MANIFEST: &str = "manifest.json";
/// The manifest's `format`.
const FORMAT: &str = "rozh";
/// The largest `.rozh` file the loader reads: twice the reader's largest payload (raw DEFLATE
/// adds at most 5 bytes per 65,535 stored bytes), so the read is bounded before the header is
/// checked.
const MAX_FILE_BYTES: u64 = 2 * rozh::MAX_PAYLOAD_BYTES;

/// Why a ground folder could not be read at all; no level has ground data then.
#[derive(Debug, thiserror::Error)]
pub enum ManifestError {
    /// The manifest could not be read.
    #[error("{path}: {source}")]
    Read {
        /// The manifest's path.
        path: PathBuf,
        /// The I/O error.
        source: std::io::Error,
    },
    /// The manifest is not the JSON of section 7d.
    #[error("{path}: {source}")]
    Json {
        /// The manifest's path.
        path: PathBuf,
        /// The parse error.
        source: serde_json::Error,
    },
    /// Not a version 1 `rozh` manifest.
    #[error("the manifest is format {format:?} version {version}, not rozh version 1")]
    Format {
        /// Its `format`.
        format: String,
        /// Its `version`.
        version: u64,
    },
    /// The manifest was exported from another client build.
    #[error("the manifest is of build {found}, the server runs {expected}")]
    Build {
        /// Its `build`.
        found: String,
        /// The build the server runs.
        expected: String,
    },
}

/// A level the manifest lists with a file that was not loaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefusedLevel {
    /// The level path.
    pub level: String,
    /// Why (the file is missing or unreadable, its path leaves the folder, or a check of section
    /// 7b failed).
    pub reason: String,
}

/// What a load found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GroundReport {
    /// The levels whose grid loaded.
    pub loaded: Vec<String>,
    /// The levels the manifest lists without a file (no landscape and no navmesh).
    pub without_file: Vec<String>,
    /// The levels whose file was refused.
    pub refused: Vec<RefusedLevel>,
}

/// The manifest's keys the loader reads (section 7d; the others are the exporter's statistics).
#[derive(Debug, Deserialize)]
struct Manifest {
    format: String,
    version: u64,
    build: String,
    levels: Vec<ManifestLevel>,
}

/// One level of the manifest.
#[derive(Debug, Deserialize)]
struct ManifestLevel {
    level: String,
    file: Option<String>,
    #[serde(rename = "mergeDistance")]
    merge_distance: Option<f64>,
}

/// [`GroundGrids::load_dir`].
pub(super) fn load(
    dir: &Path,
    build: &ClientBuild,
) -> Result<(GroundGrids, GroundReport), ManifestError> {
    let path = dir.join(MANIFEST);
    let text = std::fs::read_to_string(&path).map_err(|source| ManifestError::Read {
        path: path.clone(),
        source,
    })?;
    let manifest: Manifest = serde_json::from_str(&text).map_err(|source| ManifestError::Json {
        path: path.clone(),
        source,
    })?;
    if manifest.format != FORMAT || manifest.version != u64::from(rozh::VERSION) {
        return Err(ManifestError::Format {
            format: manifest.format,
            version: manifest.version,
        });
    }
    if manifest.build != build.as_str() {
        return Err(ManifestError::Build {
            found: manifest.build,
            expected: build.as_str().to_owned(),
        });
    }
    let mut grids = GroundGrids::new();
    let mut report = GroundReport::default();
    for level in manifest.levels {
        let Some(file) = level.file else {
            report.without_file.push(level.level);
            continue;
        };
        match load_level(dir, &file, level.merge_distance) {
            Ok((grid, step)) => match grids.insert(level.level.clone(), grid, step) {
                Ok(()) => report.loaded.push(level.level),
                Err(error) => report.refused.push(RefusedLevel {
                    level: level.level,
                    reason: error.to_string(),
                }),
            },
            Err(reason) => report.refused.push(RefusedLevel {
                level: level.level,
                reason,
            }),
        }
    }
    Ok((grids, report))
}

/// The grid of the file `file` (relative to `dir`) and its step.
fn load_level(
    dir: &Path,
    file: &str,
    merge_distance: Option<f64>,
) -> Result<(super::LayeredGrid, f64), String> {
    let relative = Path::new(file);
    if !relative
        .components()
        .all(|part| matches!(part, Component::Normal(_)))
    {
        return Err(format!("{file}: the path leaves the ground folder"));
    }
    let step = merge_distance.ok_or_else(|| format!("{file}: no mergeDistance"))?;
    if !(step.is_finite() && step >= 0.0) {
        return Err(format!("{file}: {}", RozhError::MergeDistance));
    }
    let path = dir.join(relative);
    let size = std::fs::metadata(&path)
        .map_err(|e| format!("{}: {e}", path.display()))?
        .len();
    if size > MAX_FILE_BYTES {
        return Err(format!(
            "{}: {size} bytes, more than the {MAX_FILE_BYTES} a .rozh file may have",
            path.display()
        ));
    }
    let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let grid = rozh::decode(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok((grid, step))
}

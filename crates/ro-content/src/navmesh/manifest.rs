//! The `manifest.json` of a navmesh folder (`docs/tools/ro-uexport.md` section 11c) and the load of
//! its meshes. The folder is `data/navmesh/<build>/`, apart from the ground heights'.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use ro_util::ClientBuild;
use serde::Deserialize;

use super::{NavMesh, file};
use crate::ground::RefusedLevel;

/// The manifest's file name in a navmesh folder.
pub const MANIFEST: &str = "manifest.json";
/// The manifest's `format`.
const FORMAT: &str = "ronm";
/// The largest `.ronm` file the loader reads: twice the reader's largest payload, so the read is
/// bounded before the header is checked.
const MAX_FILE_BYTES: u64 = 2 * file::MAX_PAYLOAD_BYTES;

/// Why a navmesh folder could not be read at all; no level has a navmesh then.
#[derive(Debug, thiserror::Error)]
pub enum NavManifestError {
    /// The manifest could not be read.
    #[error("{path}: {source}")]
    Read {
        /// The manifest's path.
        path: PathBuf,
        /// The I/O error.
        source: std::io::Error,
    },
    /// The manifest is not the JSON of section 11c.
    #[error("{path}: {source}")]
    Json {
        /// The manifest's path.
        path: PathBuf,
        /// The parse error.
        source: serde_json::Error,
    },
    /// Not a `ronm` manifest of the version the reader reads.
    #[error(
        "the manifest is format {format:?} version {version}, not ronm version {}",
        file::VERSION
    )]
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

/// A level the client has no navmesh for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavLevelWithoutMesh {
    /// The level path.
    pub level: String,
    /// The exporter's reason; empty when the manifest gives none.
    pub reason: String,
}

/// What a load found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NavReport {
    /// The levels whose mesh loaded.
    pub loaded: Vec<String>,
    /// The levels the manifest lists without a file.
    pub without_mesh: Vec<NavLevelWithoutMesh>,
    /// The levels whose file was refused; the reason starts with the file's name.
    pub refused: Vec<RefusedLevel>,
    /// The levels with a file that nobody asked for.
    pub skipped: Vec<String>,
    /// The memory of the loaded meshes, bytes.
    pub memory_bytes: usize,
}

/// The manifest's keys the loader reads (section 11c; the others are the exporter's statistics).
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
    reason: Option<String>,
}

/// The navmesh of every level that has one, by level path (`content.zone_map.level_path`,
/// `/Game/Maps/Dorion/L_Dorion`). Read-only once loaded; all instances of a level share its mesh.
#[derive(Debug, Clone, Default)]
pub struct NavMeshes {
    levels: HashMap<String, Arc<NavMesh>>,
}

impl NavMeshes {
    /// No navmesh for any level.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds (or replaces) the navmesh of `level`.
    pub fn insert(&mut self, level: impl Into<String>, mesh: Arc<NavMesh>) {
        self.levels.insert(level.into(), mesh);
    }

    /// The navmesh of `level`; `None` for a level without one.
    pub fn level(&self, level: &str) -> Option<&Arc<NavMesh>> {
        self.levels.get(level)
    }

    /// The levels with a navmesh.
    pub fn len(&self) -> usize {
        self.levels.len()
    }

    /// Whether no level has a navmesh.
    pub fn is_empty(&self) -> bool {
        self.levels.is_empty()
    }

    /// Reads the mesh of every level `wanted` answers yes for from the folder `dir`
    /// (`data/navmesh/<build>/`) through its `manifest.json`, which must name `build`. A level
    /// whose file is missing or fails a check is refused by name and has no navmesh; the others
    /// load ([`NavReport`]). It reads files and inflates them: never inside a tick or on an async
    /// thread (R-ARCH-1, R-RUST-6).
    ///
    /// # Errors
    /// [`NavManifestError`] when the manifest cannot be read, has another format or version or
    /// names another build: then no level has a navmesh.
    pub fn load_dir(
        dir: &Path,
        build: &ClientBuild,
        wanted: impl Fn(&str) -> bool,
    ) -> Result<(Self, NavReport), NavManifestError> {
        let manifest = read_manifest(dir, build)?;
        let mut meshes = Self::new();
        let mut report = NavReport::default();
        for level in manifest.levels {
            let Some(name) = level.file else {
                report.without_mesh.push(NavLevelWithoutMesh {
                    level: level.level,
                    reason: level.reason.unwrap_or_default(),
                });
                continue;
            };
            if !wanted(&level.level) {
                report.skipped.push(level.level);
                continue;
            }
            match load_level(dir, &name) {
                Ok(mesh) => {
                    report.memory_bytes = report.memory_bytes.saturating_add(mesh.memory_bytes());
                    meshes.insert(level.level.clone(), Arc::new(mesh));
                    report.loaded.push(level.level);
                }
                Err(reason) => report.refused.push(RefusedLevel {
                    level: level.level,
                    reason,
                }),
            }
        }
        Ok((meshes, report))
    }
}

fn read_manifest(dir: &Path, build: &ClientBuild) -> Result<Manifest, NavManifestError> {
    let path = dir.join(MANIFEST);
    let text = std::fs::read_to_string(&path).map_err(|source| NavManifestError::Read {
        path: path.clone(),
        source,
    })?;
    let manifest: Manifest =
        serde_json::from_str(&text).map_err(|source| NavManifestError::Json { path, source })?;
    if manifest.format != FORMAT || manifest.version != u64::from(file::VERSION) {
        return Err(NavManifestError::Format {
            format: manifest.format,
            version: manifest.version,
        });
    }
    if manifest.build != build.as_str() {
        return Err(NavManifestError::Build {
            found: manifest.build,
            expected: build.as_str().to_owned(),
        });
    }
    Ok(manifest)
}

/// The mesh of the file `name` (relative to `dir`).
fn load_level(dir: &Path, name: &str) -> Result<NavMesh, String> {
    let relative = Path::new(name);
    if !relative
        .components()
        .all(|part| matches!(part, Component::Normal(_)))
    {
        return Err(format!("{name}: the path leaves the navmesh folder"));
    }
    let path = dir.join(relative);
    let size = std::fs::metadata(&path)
        .map_err(|e| format!("{name}: {e}"))?
        .len();
    if size > MAX_FILE_BYTES {
        return Err(format!(
            "{name}: {size} bytes, more than the {MAX_FILE_BYTES} a .ronm file may have"
        ));
    }
    let bytes = std::fs::read(&path).map_err(|e| format!("{name}: {e}"))?;
    file::decode(&bytes).map_err(|e| format!("{name}: {e}"))
}

//! The ground height of the levels (Phase 4 Task 4b; K178, K182, K185): the `.rozh` grids that
//! `ro-uexport heightmap` exports into `data/zones/<build>/` (`docs/phase-4/ground-height.md`
//! section 7, `docs/tools/ro-uexport.md` section 10), read at boot through the folder's
//! `manifest.json`.
//!
//! A level without a grid, a grid that fails a check of section 7b, and a position outside its
//! grid or over a cell without a layer all mean "no ground data": the caller keeps the Z it has
//! (registered as guessed, `docs/phase-3/guessed-values.md`). The ground is picked with the two
//! rules of section 7c: [`grid::pick`] for a placement, [`grid::nearest`] for a step. Where the
//! server puts a player is `player`'s (K306, section 9).

mod floor;
pub mod grid;
mod manifest;
mod player;
pub mod rozh;

use std::collections::HashMap;
use std::path::Path;

use ro_util::ClientBuild;

pub use grid::{GridSpec, LayeredGrid, Layers};
pub use manifest::{GroundReport, ManifestError, RefusedLevel};
pub use player::{LevelWithoutGround, PLAYER_HALF_HEIGHT_CM};

/// Why a `.rozh` file or a grid was refused (section 7b). The level then has no ground data.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum RozhError {
    /// Shorter than its header.
    #[error("shorter than the 52-byte header")]
    TooShort,
    /// The magic is not `ROZH`.
    #[error("not a .rozh file (magic)")]
    Magic,
    /// A version this reader does not read.
    #[error(".rozh version {0} is not 1")]
    Version(u16),
    /// Flags other than "raw DEFLATE".
    #[error(".rozh flags {0:#x} are not 1 (raw DEFLATE)")]
    Flags(u16),
    /// An origin that is not finite.
    #[error("the origin is not finite")]
    Origin,
    /// A cell size that is not finite and positive.
    #[error("the cell size is not finite and positive")]
    CellSize,
    /// No cell.
    #[error("the grid has no cell")]
    EmptyGrid,
    /// A size that does not fit the arithmetic or the address space.
    #[error("a size does not fit")]
    Size,
    /// `payload_length` is not `width * height + 2 * layer_total`.
    #[error("payload_length is not width * height + 2 * layer_total")]
    PayloadLength,
    /// The file is not `52 + compressed_length` bytes.
    #[error("the file is not 52 + compressed_length bytes")]
    FileLength,
    /// The payload is larger than its compressed bytes can produce or than the reader's buffer.
    #[error(
        "the payload is larger than 1032 times its compressed bytes or than the reader's buffer"
    )]
    PayloadTooLarge,
    /// `base_z + 65535` does not fit an `i32`.
    #[error("the base height leaves no room for the u16 offsets")]
    BaseZ,
    /// The payload does not inflate to exactly `payload_length` bytes.
    #[error("the payload does not inflate: {0}")]
    Inflate(ro_zlib::ZlibError),
    /// The counts do not cover the grid or do not add up to `layer_total`.
    #[error("the layer counts do not add up")]
    Counts,
    /// Heights spanning more than 65,535 cm (a grid built in memory).
    #[error("the heights span more than 65535 cm")]
    Span,
    /// A step (`mergeDistance`) that is not finite and at least 0.
    #[error("the merge distance is not finite and at least 0")]
    MergeDistance,
    /// The buffers could not be allocated.
    #[error("out of memory")]
    OutOfMemory,
}

/// The ground of one level: its grid and the step of its rule (`mergeDistance`, cm).
#[derive(Debug, Clone, PartialEq)]
pub struct LevelGround {
    grid: LayeredGrid,
    merge_distance_cm: f64,
}

impl LevelGround {
    /// The level's grid.
    pub fn grid(&self) -> &LayeredGrid {
        &self.grid
    }

    /// The step of the rule: the navmesh's `WalkableClimb` (0 without a navmesh).
    pub fn merge_distance_cm(&self) -> f64 {
        self.merge_distance_cm
    }

    /// The ground under `(x, y)` for a position at height `z` ([`grid::pick`]), whole cm.
    pub fn ground_at(&self, x: f64, y: f64, z: f64) -> Option<i32> {
        self.grid.ground_at(x, y, z, self.merge_distance_cm)
    }

    /// The ground under `(x, y)` for a body that walks there with its feet at height `z`
    /// ([`grid::nearest`]), whole cm.
    pub fn step_at(&self, x: f64, y: f64, z: f64) -> Option<i32> {
        self.grid.step_at(x, y, z)
    }

    /// The highest surface under the disk of `radius` cm around `(x, y)`, whole cm: of every cell the disk
    /// touches, the layer nearest to the ground of the centre for the height `z`. `None` when the centre has
    /// no ground. A radius that is not finite and positive is the centre alone; the search never leaves
    /// the grid's extent.
    pub fn highest_within(&self, x: f64, y: f64, z: f64, radius: f64) -> Option<i32> {
        let own = self.ground_at(x, y, z)?;
        let spec = self.grid.spec();
        let cell = spec.cell_size();
        let radius = if radius.is_finite() {
            radius.max(0.0)
        } else {
            0.0
        };
        let extent = f64::from(spec.width().max(spec.height()));
        // whole cells, so the walk below stays on the cell centres
        let reach = ((radius / cell).floor() + 1.0).min(extent) * cell;
        let (gx, gy) = spec.cell_of(x, y)?;
        let (cx, cy) = spec.centre(gx, gy);
        let away =
            || std::iter::successors(Some(-reach), |d| Some(d + cell)).take_while(|d| *d <= reach);
        let gap = |centre: f64, at: f64| ((centre - at).abs() - cell / 2.0).max(0.0);
        let surfaces = away()
            .flat_map(|dx| away().map(move |dy| (cx + dx, cy + dy)))
            .filter(|(px, py)| gap(*px, x).hypot(gap(*py, y)) <= radius)
            .filter_map(|(px, py)| self.step_at(px, py, f64::from(own)));
        Some(surfaces.fold(own, i32::max))
    }
}

/// The ground of every level that has a grid, by level path (`content.zone_map.level_path`,
/// `/Game/Maps/Dorion/L_Dorion`). Read-only once loaded; part of [`crate::Content`].
#[derive(Clone, Default, PartialEq)]
pub struct GroundGrids {
    levels: HashMap<String, LevelGround>,
}

impl std::fmt::Debug for GroundGrids {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let layers: usize = self.levels.values().map(|l| l.grid.layer_total()).sum();
        f.debug_struct("GroundGrids")
            .field("levels", &self.levels.len())
            .field("layers", &layers)
            .finish()
    }
}

impl GroundGrids {
    /// No ground data for any level.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds (or replaces) the ground of `level` with the step `merge_distance_cm`.
    ///
    /// # Errors
    /// [`RozhError::MergeDistance`] for a step that is not finite and at least 0.
    pub fn insert(
        &mut self,
        level: impl Into<String>,
        grid: LayeredGrid,
        merge_distance_cm: f64,
    ) -> Result<(), RozhError> {
        if !(merge_distance_cm.is_finite() && merge_distance_cm >= 0.0) {
            return Err(RozhError::MergeDistance);
        }
        self.levels.insert(
            level.into(),
            LevelGround {
                grid,
                merge_distance_cm,
            },
        );
        Ok(())
    }

    /// The ground of `level`; `None` for a level without ground data.
    pub fn level(&self, level: &str) -> Option<&LevelGround> {
        self.levels.get(level)
    }

    /// The ground under `(x, y)` of `level` for a position at height `z` (section 7c), whole cm;
    /// `None` without ground data there.
    pub fn ground_at(&self, level: &str, x: f64, y: f64, z: f64) -> Option<i32> {
        self.levels.get(level)?.ground_at(x, y, z)
    }

    /// The ground under `(x, y)` of `level` for a body that walks there with its feet at height `z`
    /// (section 7c), whole cm; `None` without ground data there.
    pub fn step_at(&self, level: &str, x: f64, y: f64, z: f64) -> Option<i32> {
        self.levels.get(level)?.step_at(x, y, z)
    }

    /// The levels with ground data.
    pub fn len(&self) -> usize {
        self.levels.len()
    }

    /// Whether no level has ground data.
    pub fn is_empty(&self) -> bool {
        self.levels.is_empty()
    }

    /// Reads every grid of the folder `dir` (`data/zones/<build>/`) through its `manifest.json`,
    /// which must name `build`. A level whose file is missing or fails a check of section 7b is
    /// refused and has no ground data; the others load ([`GroundReport`]).
    ///
    /// # Errors
    /// [`ManifestError`] when the manifest cannot be read, is not a version 1 `rozh` manifest or
    /// names another build: then no level has ground data.
    pub fn load_dir(
        dir: &Path,
        build: &ClientBuild,
    ) -> Result<(Self, GroundReport), ManifestError> {
        manifest::load(dir, build)
    }
}

#[cfg(test)]
mod tests;

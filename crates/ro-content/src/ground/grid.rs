//! The layered ground grid of one level and the two ground rules (`docs/phase-4/ground-height.md`
//! sections 7a and 7c; the C# reference is `LayeredGrid.CellOf` and `LayeredGrid.TryPick` of
//! `tools/ro-uexport`).
//!
//! **Storage.** A file stores the layer count of every cell (row-major) and the layer heights of
//! the cells in order. The grid keeps the counts in tiles of 8 x 8 cells and only the tiles that
//! hold a layer: `L_NarunTower` has 61 million cells of which 0.15 % have ground (its tower floors
//! lie far apart), so a dense count array would hold 60 MB of zeros. A tile keeps, per row of
//! its 8 cells, the index of the first layer of that row (the 8 cells of a row are consecutive in
//! the file's order), so the layers of a cell are found without reordering the heights. A height
//! is kept as the file's u16 offset from the level's base height.

use super::RozhError;

/// Cells along one edge of a tile.
const TILE_EDGE: usize = 8;
/// `log2(TILE_EDGE)`.
const TILE_SHIFT: usize = 3;
/// Cells of a tile.
const TILE_CELLS: usize = TILE_EDGE * TILE_EDGE;
/// The tile index of a tile without any layer.
const NO_TILE: u32 = u32::MAX;
/// The largest height above the base one file holds (u16 offsets, whole cm; section 7b).
pub const MAX_SPAN_CM: i32 = u16::MAX as i32;

/// The cells of a grid (section 7a): cell `(gx, gy)` covers `[origin_x + gx * cell_size, + cell_size)`
/// x `[origin_y + gy * cell_size, + cell_size)` in UE world centimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridSpec {
    origin_x: f64,
    origin_y: f64,
    cell_size: f64,
    width: u32,
    height: u32,
}

impl GridSpec {
    /// A grid of `width` x `height` cells of `cell_size` cm from `(origin_x, origin_y)`.
    ///
    /// # Errors
    /// [`RozhError::Origin`] for an origin that is not finite, [`RozhError::CellSize`] for a cell
    /// size that is not finite and positive, [`RozhError::EmptyGrid`] without a cell.
    pub fn new(
        origin_x: f64,
        origin_y: f64,
        cell_size: f64,
        width: u32,
        height: u32,
    ) -> Result<Self, RozhError> {
        if !(origin_x.is_finite() && origin_y.is_finite()) {
            return Err(RozhError::Origin);
        }
        if !(cell_size.is_finite() && cell_size > 0.0) {
            return Err(RozhError::CellSize);
        }
        if width == 0 || height == 0 {
            return Err(RozhError::EmptyGrid);
        }
        Ok(Self {
            origin_x,
            origin_y,
            cell_size,
            width,
            height,
        })
    }

    /// The edge of a cell, cm.
    pub fn cell_size(&self) -> f64 {
        self.cell_size
    }

    /// Cells along X.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Cells along Y.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// The number of cells, in checked u64 arithmetic (it cannot overflow: two u32 factors).
    pub fn cells(&self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }

    /// The cell `(gx, gy)` holding `(x, y)`: `floor((x - origin_x) / cell_size)` and the same for
    /// Y; `None` outside the grid or for a coordinate that is not finite (section 7b).
    pub fn cell_of(&self, x: f64, y: f64) -> Option<(usize, usize)> {
        let gx = axis_cell(x, self.origin_x, self.cell_size, self.width)?;
        let gy = axis_cell(y, self.origin_y, self.cell_size, self.height)?;
        Some((gx, gy))
    }

    /// The world centre of cell `(gx, gy)`, where its layers were sampled.
    pub fn centre(&self, gx: usize, gy: usize) -> (f64, f64) {
        #[expect(
            clippy::cast_precision_loss,
            reason = "a cell index is below 2^32, exact in f64"
        )]
        let (fx, fy) = (gx as f64, gy as f64);
        (
            self.origin_x + (fx + 0.5) * self.cell_size,
            self.origin_y + (fy + 0.5) * self.cell_size,
        )
    }
}

/// The cell index along one axis, `None` outside `0..count` or for a coordinate that is not finite.
fn axis_cell(at: f64, origin: f64, cell_size: f64, count: u32) -> Option<usize> {
    if !at.is_finite() {
        return None;
    }
    let cell = ((at - origin) / cell_size).floor();
    if !(cell >= 0.0 && cell < f64::from(count)) {
        return None;
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "checked above: an integral value in 0..count, count a u32"
    )]
    let index = cell as usize;
    Some(index)
}

/// One tile of 8 x 8 cells that holds at least one layer.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Tile {
    /// The index (into the heights) of the first layer of each of the tile's 8 cell rows.
    row_first: [u32; TILE_EDGE],
    /// The layer count of each cell, row-major inside the tile.
    counts: [u8; TILE_CELLS],
}

/// The ground layers of one level (section 7): per cell, the heights of its walkable surfaces,
/// ascending.
#[derive(Clone, PartialEq, Eq)]
pub struct LayeredGrid {
    spec: GridSpecBits,
    base_z: i32,
    tiles_x: usize,
    tile_index: Vec<u32>,
    tiles: Vec<Tile>,
    heights: Vec<u16>,
    cells_with_ground: u64,
}

/// [`GridSpec`] with `Eq` (the floats compared by their bits), so the grid can derive it.
#[derive(Debug, Clone, Copy)]
struct GridSpecBits(GridSpec);

impl PartialEq for GridSpecBits {
    fn eq(&self, other: &Self) -> bool {
        let (a, b) = (self.0, other.0);
        a.origin_x.to_bits() == b.origin_x.to_bits()
            && a.origin_y.to_bits() == b.origin_y.to_bits()
            && a.cell_size.to_bits() == b.cell_size.to_bits()
            && a.width == b.width
            && a.height == b.height
    }
}

impl Eq for GridSpecBits {}

impl std::fmt::Debug for LayeredGrid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LayeredGrid")
            .field("spec", &self.spec.0)
            .field("base_z", &self.base_z)
            .field("tiles", &self.tiles.len())
            .field("layers", &self.heights.len())
            .field("cells_with_ground", &self.cells_with_ground)
            .finish()
    }
}

impl LayeredGrid {
    /// The grid of `spec` from the file's parts: the layer count of every cell (row-major,
    /// `spec.cells()` bytes) and every layer height as its u16 offset from `base_z`, the cells'
    /// layers in cell order.
    ///
    /// # Errors
    /// [`RozhError::Counts`] when the counts do not cover the grid or do not add up to the
    /// heights, [`RozhError::BaseZ`] when `base_z + 65535` does not fit an `i32`,
    /// [`RozhError::OutOfMemory`] when the tiles cannot be allocated.
    pub fn from_parts(
        spec: GridSpec,
        counts: &[u8],
        base_z: i32,
        heights: Vec<u16>,
    ) -> Result<Self, RozhError> {
        if base_z.checked_add(MAX_SPAN_CM).is_none() {
            return Err(RozhError::BaseZ);
        }
        let width = usize::try_from(spec.width).map_err(|_| RozhError::Size)?;
        let height = usize::try_from(spec.height).map_err(|_| RozhError::Size)?;
        let cells = width.checked_mul(height).ok_or(RozhError::Size)?;
        if counts.len() != cells {
            return Err(RozhError::Counts);
        }
        let total: u64 = counts.iter().map(|&c| u64::from(c)).sum();
        if u64::try_from(heights.len()) != Ok(total) || u32::try_from(total).is_err() {
            return Err(RozhError::Counts);
        }
        let tiles_x = width.div_ceil(TILE_EDGE);
        let tiles_y = height.div_ceil(TILE_EDGE);
        let tile_count = tiles_x.checked_mul(tiles_y).ok_or(RozhError::Size)?;
        let mut tile_index = Vec::new();
        tile_index
            .try_reserve_exact(tile_count)
            .map_err(|_| RozhError::OutOfMemory)?;
        tile_index.resize(tile_count, NO_TILE);
        // Pass 1: which tiles hold a layer; they are numbered in tile order.
        let mut used = 0_usize;
        for (gy, row) in counts.chunks_exact(width).enumerate() {
            let band = (gy >> TILE_SHIFT) * tiles_x;
            for (tx, chunk) in row.chunks(TILE_EDGE).enumerate() {
                if chunk.iter().any(|&c| c > 0)
                    && let Some(slot) = tile_index.get_mut(band + tx)
                    && *slot == NO_TILE
                {
                    *slot = u32::try_from(used).map_err(|_| RozhError::Size)?;
                    used += 1;
                }
            }
        }
        let mut tiles = Vec::new();
        tiles
            .try_reserve_exact(used)
            .map_err(|_| RozhError::OutOfMemory)?;
        tiles.resize(
            used,
            Tile {
                row_first: [0; TILE_EDGE],
                counts: [0; TILE_CELLS],
            },
        );
        // Pass 2: each tile row's first layer and its counts, with the running layer index.
        let mut first = 0_u32;
        let mut cells_with_ground = 0_u64;
        for (gy, row) in counts.chunks_exact(width).enumerate() {
            let band = (gy >> TILE_SHIFT) * tiles_x;
            let row_in_tile = gy & (TILE_EDGE - 1);
            for (tx, chunk) in row.chunks(TILE_EDGE).enumerate() {
                let layers: u32 = chunk.iter().map(|&c| u32::from(c)).sum();
                let slot = tile_index.get(band + tx).copied().unwrap_or(NO_TILE);
                if let Some(tile) = usize::try_from(slot).ok().and_then(|t| tiles.get_mut(t)) {
                    if let Some(row_first) = tile.row_first.get_mut(row_in_tile) {
                        *row_first = first;
                    }
                    let at = row_in_tile * TILE_EDGE;
                    if let Some(target) = tile.counts.get_mut(at..at + chunk.len()) {
                        target.copy_from_slice(chunk);
                    }
                }
                let grounded = chunk.iter().filter(|&&c| c > 0).count();
                cells_with_ground += u64::try_from(grounded).unwrap_or(0);
                // The total fits a u32 (checked above), so no partial sum overflows.
                first = first.saturating_add(layers);
            }
        }
        Ok(Self {
            spec: GridSpecBits(spec),
            base_z,
            tiles_x,
            tile_index,
            tiles,
            heights,
            cells_with_ground,
        })
    }

    /// A grid of `spec` whose cell `gy * width + gx` holds the heights `cells[gy * width + gx]`
    /// (whole cm, ascending): the base height is the lowest of them.
    ///
    /// # Errors
    /// [`RozhError::Counts`] when `cells` does not cover the grid or a cell holds more than 255
    /// layers, [`RozhError::Span`] when the heights span more than 65,535 cm, and the errors of
    /// [`LayeredGrid::from_parts`].
    pub fn from_cells(spec: GridSpec, cells: &[Vec<i32>]) -> Result<Self, RozhError> {
        if u64::try_from(cells.len()) != Ok(spec.cells()) {
            return Err(RozhError::Counts);
        }
        let base_z = cells.iter().flatten().copied().min().unwrap_or(0);
        let mut counts = Vec::with_capacity(cells.len());
        let mut heights = Vec::new();
        for cell in cells {
            counts.push(u8::try_from(cell.len()).map_err(|_| RozhError::Counts)?);
            for &h in cell {
                let offset = i64::from(h) - i64::from(base_z);
                heights.push(u16::try_from(offset).map_err(|_| RozhError::Span)?);
            }
        }
        Self::from_parts(spec, &counts, base_z, heights)
    }

    /// The grid's cells.
    pub fn spec(&self) -> &GridSpec {
        &self.spec.0
    }

    /// The number of layer heights.
    pub fn layer_total(&self) -> usize {
        self.heights.len()
    }

    /// The lowest layer height of the level, whole cm (`base_z`).
    pub fn lowest(&self) -> i32 {
        self.base_z
    }

    /// The number of cells with at least one layer.
    pub fn cells_with_ground(&self) -> u64 {
        self.cells_with_ground
    }

    /// The layers over the cell holding `(x, y)`, ascending; `None` outside the grid or for a
    /// coordinate that is not finite, and empty for a cell without ground.
    pub fn layers_at(&self, x: f64, y: f64) -> Option<Layers<'_>> {
        let (gx, gy) = self.spec.0.cell_of(x, y)?;
        Some(self.cell_layers(gx, gy))
    }

    /// The layers of cell `(gx, gy)`, ascending (empty for a cell without ground or outside the
    /// grid).
    pub fn cell_layers(&self, gx: usize, gy: usize) -> Layers<'_> {
        let empty = Layers {
            base_z: self.base_z,
            offsets: &[],
        };
        let tile = (gy >> TILE_SHIFT)
            .checked_mul(self.tiles_x)
            .and_then(|band| band.checked_add(gx >> TILE_SHIFT))
            .and_then(|at| self.tile_index.get(at))
            .and_then(|&slot| usize::try_from(slot).ok())
            .and_then(|slot| self.tiles.get(slot));
        let Some(tile) = tile else {
            return empty;
        };
        let (row, column) = (gy & (TILE_EDGE - 1), gx & (TILE_EDGE - 1));
        let row_counts = tile
            .counts
            .get(row * TILE_EDGE..(row + 1) * TILE_EDGE)
            .unwrap_or(&[]);
        let before: usize = row_counts
            .iter()
            .take(column)
            .map(|&c| usize::from(c))
            .sum();
        let count = row_counts.get(column).map_or(0, |&c| usize::from(c));
        let first = tile
            .row_first
            .get(row)
            .and_then(|&f| usize::try_from(f).ok())
            .and_then(|f| f.checked_add(before));
        let offsets = first
            .and_then(|f| self.heights.get(f..f.checked_add(count)?))
            .unwrap_or(&[]);
        Layers {
            base_z: self.base_z,
            offsets,
        }
    }

    /// The ground under `(x, y)` for a position at height `z` with the placement rule of
    /// section 7c and the step `step_cm` (the level's `mergeDistance`): whole cm, or `None` outside the grid,
    /// over a cell without ground, or for a coordinate that is not finite.
    pub fn ground_at(&self, x: f64, y: f64, z: f64, step_cm: f64) -> Option<i32> {
        if !z.is_finite() {
            return None;
        }
        pick(self.layers_at(x, y)?, z, step_cm)
    }

    /// The ground under `(x, y)` for a body that walks there with its feet at height `z`, with the
    /// movement rule of section 7c ([`nearest`]): whole cm, or `None` as for [`Self::ground_at`].
    pub fn step_at(&self, x: f64, y: f64, z: f64) -> Option<i32> {
        if !z.is_finite() {
            return None;
        }
        nearest(self.layers_at(x, y)?, z)
    }
}

/// The layers of one cell: whole-cm heights, ascending.
#[derive(Debug, Clone, Copy)]
pub struct Layers<'a> {
    base_z: i32,
    offsets: &'a [u16],
}

impl Layers<'_> {
    /// The heights, whole cm.
    pub fn iter(&self) -> impl Iterator<Item = i32> + '_ {
        // `base_z + 65535` fits an i32 (checked when the grid was built).
        self.offsets
            .iter()
            .map(|&offset| self.base_z.saturating_add(i32::from(offset)))
    }

    /// The number of layers.
    pub fn len(&self) -> usize {
        self.offsets.len()
    }

    /// Whether the cell has no layer (no ground data).
    pub fn is_empty(&self) -> bool {
        self.offsets.is_empty()
    }
}

/// The placement rule of section 7c for a position at height `z` over `layers`, with the step
/// `step_cm`: the highest layer at or below `z + step_cm`; when no layer is that low, the layer
/// nearest to `z` ([`nearest`]). `None` for a cell without layers.
pub fn pick(layers: Layers<'_>, z: f64, step_cm: f64) -> Option<i32> {
    let reach = z + step_cm;
    layers
        .iter()
        .filter(|&layer| f64::from(layer) <= reach)
        .max()
        .or_else(|| nearest(layers, z))
}

/// The movement rule of section 7c for feet at height `z` over `layers`: the nearest layer, a tie
/// going to the lower one. `None` for a cell without layers.
pub fn nearest(layers: Layers<'_>, z: f64) -> Option<i32> {
    layers.iter().reduce(|best, layer| {
        let (to_best, to_layer) = ((f64::from(best) - z).abs(), (f64::from(layer) - z).abs());
        if to_layer < to_best || (to_layer == to_best && layer < best) {
            layer
        } else {
            best
        }
    })
}

//! Small hand-made meshes for tests (feature `test-support`): rectangles on whole centimetres, linked
//! where their edges touch and their heights are at most the agent's climb apart, as Detour links
//! tiles.

use glam::DVec2;

use super::{EDGE_END, NavAgent, NavCell, NavLink, NavMesh, NavMeshError, NavParts};

/// The agent of build 2026-12-04 (`docs/phase-4/ground-height.md` section 2c).
pub const AGENT: NavAgent = NavAgent {
    radius_cm: 35.0,
    height_cm: 144.0,
    climb_cm: 35.0,
};

/// The edge of one square of [`squares`], cm.
pub const SQUARE_CM: i32 = 100;

/// A rectangle, sloped along X.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Rect {
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    z_west: i32,
    z_east: i32,
}

impl Rect {
    /// The corners, counter-clockwise from the south-west: edge 0 is the south one, then east, north
    /// and west.
    fn corners(&self) -> [[i32; 3]; 4] {
        [
            [self.x0, self.y0, self.z_west],
            [self.x1, self.y0, self.z_east],
            [self.x1, self.y1, self.z_east],
            [self.x0, self.y1, self.z_west],
        ]
    }

    /// The height at `x`.
    fn height(&self, x: f64) -> f64 {
        let share = (x - f64::from(self.x0)) / f64::from(self.x1 - self.x0);
        f64::from(self.z_west) + share * f64::from(self.z_east - self.z_west)
    }
}

/// A mesh being drawn.
#[derive(Debug, Clone)]
pub struct Sketch {
    cell_size: i32,
    rects: Vec<Rect>,
}

impl Sketch {
    /// A mesh of cells of `cell_size` cm with its corner at the origin.
    pub fn new(cell_size: i32) -> Self {
        Self {
            cell_size,
            rects: Vec::new(),
        }
    }

    /// Adds the flat rectangle from `(x0, y0)` to `(x1, y1)` at the height `z`. It must lie in one
    /// cell; a polygon's number is its place after sorting by cell (row, then column), then by the
    /// order of the calls.
    #[must_use]
    pub fn rect(self, x0: i32, y0: i32, x1: i32, y1: i32, z: i32) -> Self {
        self.ramp(x0, y0, x1, y1, z, z)
    }

    /// Adds a rectangle that climbs along X from `z_west` to `z_east`.
    #[must_use]
    pub fn ramp(mut self, x0: i32, y0: i32, x1: i32, y1: i32, z_west: i32, z_east: i32) -> Self {
        self.rects.push(Rect {
            x0,
            y0,
            x1,
            y1,
            z_west,
            z_east,
        });
        self
    }

    /// The parts of the mesh, for tests that damage one.
    pub fn parts(&self) -> NavParts {
        let cell_of = |rect: &Rect| {
            (
                rect.y0.div_euclid(self.cell_size),
                rect.x0.div_euclid(self.cell_size),
            )
        };
        let mut rects = self.rects.clone();
        rects.sort_by_key(cell_of);
        let mut parts = NavParts {
            cell_size_cm: f64::from(self.cell_size),
            origin: DVec2::ZERO,
            agent: AGENT,
            cells: Vec::new(),
            vertices: Vec::new(),
            corner_counts: Vec::new(),
            areas: Vec::new(),
            link_counts: Vec::new(),
            corners: Vec::new(),
            links: Vec::new(),
        };
        for (own, rect) in (0_u32..).zip(&rects) {
            let (gy, gx) = cell_of(rect);
            match parts.cells.last_mut() {
                Some(cell) if (cell.gy, cell.gx) == (gy, gx) => cell.polygons += 1,
                _ => parts.cells.push(NavCell {
                    gx,
                    gy,
                    polygons: 1,
                }),
            }
            parts.vertices.extend(rect.corners());
            parts.corners.extend((0..4).map(|corner| own * 4 + corner));
            parts.corner_counts.push(4);
            // `NavArea_Default` of build 2026-12-04.
            parts.areas.push(63);
            let mut links = 0_u8;
            for edge in 0_u8..4 {
                for (target, other) in (0_u32..).zip(&rects) {
                    if let Some((lo, hi)) = shared(rect, other, edge) {
                        parts.links.push(NavLink {
                            target,
                            edge,
                            lo,
                            hi,
                        });
                        links += 1;
                    }
                }
            }
            parts.link_counts.push(links);
        }
        parts
    }

    /// The mesh.
    ///
    /// # Errors
    /// [`NavMesh::from_parts`]: a rectangle over the border of a cell, or none at all.
    pub fn build(&self) -> Result<NavMesh, NavMeshError> {
        NavMesh::from_parts(self.parts())
    }
}

/// The part of `edge` of `a` that touches the opposite edge of `b`, as a link's ends.
fn shared(a: &Rect, b: &Rect, edge: u8) -> Option<(u16, u16)> {
    let (touches, own, other) = match edge {
        0 => (a.y0 == b.y1, (a.x0, a.x1), (b.x0, b.x1)),
        1 => (a.x1 == b.x0, (a.y0, a.y1), (b.y0, b.y1)),
        2 => (a.y1 == b.y0, (a.x0, a.x1), (b.x0, b.x1)),
        _ => (a.x0 == b.x1, (a.y0, a.y1), (b.y0, b.y1)),
    };
    let (low, high) = (own.0.max(other.0), own.1.min(other.1));
    if !touches || low >= high {
        return None;
    }
    let x = match edge {
        1 => f64::from(a.x1),
        3 => f64::from(a.x0),
        _ => f64::midpoint(f64::from(low), f64::from(high)),
    };
    if (a.height(x) - b.height(x)).abs() > AGENT.climb_cm {
        return None;
    }
    let (low, high) = (share(low, own), share(high, own));
    // The north and the west edge run against their axis.
    Some(if edge < 2 {
        (low, high)
    } else {
        (EDGE_END - high, EDGE_END - low)
    })
}

/// `at` as a share of the span `from` to `to`, in a link's steps.
fn share(at: i32, (from, to): (i32, i32)) -> u16 {
    let steps = i64::from(at - from) * i64::from(EDGE_END) / i64::from(to - from);
    u16::try_from(steps).unwrap_or(EDGE_END)
}

/// The mesh of a drawing: one square of [`SQUARE_CM`] for each character, the first at the origin,
/// columns along X and rows along Y, in cells of four by four squares. `#` is a wall (no polygon),
/// `.` floor at height 0, a digit floor at that many times 100 cm.
///
/// # Errors
/// [`NavMeshError::Empty`] for a drawing without floor.
pub fn squares(rows: &[&str]) -> Result<NavMesh, NavMeshError> {
    let mut sketch = Sketch::new(4 * SQUARE_CM);
    for (y, row) in (0_i32..).zip(rows) {
        for (x, square) in (0_i32..).zip(row.chars()) {
            let height = match square {
                '#' => continue,
                floor => floor.to_digit(10).unwrap_or(0),
            };
            let z = i32::try_from(height).unwrap_or(0) * SQUARE_CM;
            let (x, y) = (x * SQUARE_CM, y * SQUARE_CM);
            sketch = sketch.rect(x, y, x + SQUARE_CM, y + SQUARE_CM, z);
        }
    }
    sketch.build()
}

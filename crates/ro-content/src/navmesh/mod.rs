//! The navmesh of the levels (Phase 8 Task 9; K18, K178): the polygons a body of the game's one
//! agent may stand on and the links between them, read from the `.ronm` files `ro-uexport navmesh`
//! exports from the client's cooked Recast tiles (`docs/tools/ro-uexport.md` section 11).
//!
//! **What it holds.** Convex polygons in UE world space (whole cm, X/Y horizontal, Z up), grouped
//! by the square cells of the Recast tile grid, and for every polygon its links: the part of an
//! edge a body can walk through, and the polygon behind it. The mesh is already shrunk by the
//! agent's radius, so a point body on it keeps that distance from every wall.
//!
//! **What it does not hold.** The exact ground: a polygon is flat where the terrain is not. Heights
//! here only tell floors above each other apart; where a body stands comes from [`crate::ground`].
//! Jump links of the client's mesh are counted by the exporter and left out.
//!
//! A level without a file, or with a file a check refuses, has no navmesh: the caller keeps the
//! behaviour it has without one. A [`NavMesh`] is read-only and every query is bounded by the
//! polygons of at most nine cells or by [`query::MAX_LINE_POLYGONS`], so none can hold up a tick
//! (R-ARCH-1).

pub mod file;
mod manifest;
pub mod query;
#[cfg(any(test, feature = "test-support"))]
pub mod sketch;

use glam::{DVec2, DVec3};

pub use manifest::{NavLevelWithoutMesh, NavManifestError, NavMeshes, NavReport};
pub use query::Line;

/// The most corners a polygon has (Detour's `DT_VERTS_PER_POLYGON`).
pub const MAX_CORNERS: u8 = 6;
/// The number of polygons a mesh stays below: a link keeps its edge in the bits above.
pub const POLYGON_LIMIT: u32 = 1 << EDGE_SHIFT;
/// The end of an edge in a link's `lo` and `hi` (0 is its start).
pub const EDGE_END: u16 = u16::MAX;
/// How far outside its cell a corner may lie, cm: the exporter rounds corners to whole cm.
const CELL_SLACK_CM: f64 = 1.0;
/// The bit a link's edge number starts at, above its target.
const EDGE_SHIFT: u32 = 29;

/// Why a `.ronm` file or a mesh was refused. The level then has no navmesh.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum NavMeshError {
    /// Shorter than its header.
    #[error("shorter than the {} byte header", file::HEADER_LEN)]
    TooShort,
    /// The magic is not `RONM`.
    #[error("not a .ronm file (magic)")]
    Magic,
    /// A version this reader does not read.
    #[error(".ronm version {0} is not {version}", version = file::VERSION)]
    Version(u16),
    /// Flags other than "raw DEFLATE".
    #[error(".ronm flags {0:#x} are not 1 (raw DEFLATE)")]
    Flags(u16),
    /// The file's bytes do not have the checksum its header names.
    #[error("the checksum is {found:#010x}, the header says {expected:#010x}")]
    Checksum {
        /// The header's checksum.
        expected: u32,
        /// The checksum of the bytes.
        found: u32,
    },
    /// The file or the payload does not have the length the header's counts give.
    #[error("the lengths do not match the header")]
    Length,
    /// A payload above the reader's limit.
    #[error("the payload is larger than the reader's limit")]
    PayloadTooLarge,
    /// The payload does not inflate to exactly its length.
    #[error("the payload does not inflate: {0}")]
    Inflate(ro_zlib::ZlibError),
    /// The origin is not finite, or the cell size is not finite and positive.
    #[error("the origin or the cell size is not usable")]
    Grid,
    /// An agent size that is not finite and at least 0.
    #[error("an agent size is not finite and at least 0")]
    Agent,
    /// No polygon.
    #[error("the mesh has no polygon")]
    Empty,
    /// The counts of the cells or polygons do not add up, or there are too many polygons.
    #[error("the counts do not add up")]
    Counts,
    /// Cells that are not strictly ascending by row, then column.
    #[error("cell {0} is not after the one before it")]
    CellOrder(u32),
    /// A polygon with fewer than 3 or more than [`MAX_CORNERS`] corners.
    #[error("polygon {0} does not have 3 to 6 corners")]
    CornerCount(u32),
    /// A corner that names no vertex.
    #[error("polygon {0} has a corner without a vertex")]
    Corner(u32),
    /// A corner outside the polygon's cell: a lookup by position would miss the polygon.
    #[error("polygon {0} leaves its cell")]
    OutsideCell(u32),
    /// A polygon that is not convex and counter-clockwise (X right, Y up) with an area.
    #[error("polygon {0} is not convex and counter-clockwise")]
    Shape(u32),
    /// A link to no polygon or to its own, over an edge the polygon does not have, over an empty
    /// part of it, or before the link of an earlier edge.
    #[error("polygon {0} has a link that leads nowhere")]
    Link(u32),
    /// A link whose target has no link back.
    #[error("polygon {0} has a link without a way back")]
    OneWay(u32),
}

/// The sizes of the agent the mesh was built for, cm.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NavAgent {
    /// Its radius: how far the mesh stays from a wall.
    pub radius_cm: f64,
    /// Its height: two floors above each other are at least this far apart.
    pub height_cm: f64,
    /// The highest step it takes.
    pub climb_cm: f64,
}

/// A polygon of one [`NavMesh`]. Another mesh answers for it as for any polygon of that number, or
/// with nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PolyRef(u32);

impl PolyRef {
    /// Its number in the mesh.
    pub const fn index(self) -> u32 {
        self.0
    }
}

/// One cell of a mesh being built: its column and row and how many polygons it has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NavCell {
    /// Column: the cell covers `origin_x + gx * cell_size ..= origin_x + (gx + 1) * cell_size`.
    pub gx: i32,
    /// Row, along Y.
    pub gy: i32,
    /// Its polygons; they follow those of the cells before it.
    pub polygons: u32,
}

/// One link of a mesh being built.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NavLink {
    /// The polygon behind the edge.
    pub target: u32,
    /// The edge: from corner `edge` to the next one.
    pub edge: u8,
    /// Where the open part of the edge starts: 0 at its first corner, [`EDGE_END`] at its second.
    pub lo: u16,
    /// Where the open part ends; above `lo`.
    pub hi: u16,
}

/// The parts of a mesh, in the order of the file. [`NavMesh::from_parts`] checks them.
#[derive(Debug, Clone, PartialEq)]
pub struct NavParts {
    /// The cell edge (the Recast tile size), cm.
    pub cell_size_cm: f64,
    /// The corner of cell (0, 0).
    pub origin: DVec2,
    /// The agent.
    pub agent: NavAgent,
    /// The cells with polygons, by row, then column.
    pub cells: Vec<NavCell>,
    /// The vertices, whole cm.
    pub vertices: Vec<[i32; 3]>,
    /// How many corners each polygon has.
    pub corner_counts: Vec<u8>,
    /// The Recast area id of each polygon.
    pub areas: Vec<u8>,
    /// How many links each polygon has.
    pub link_counts: Vec<u8>,
    /// The corners of all polygons, one after the other: vertex numbers, counter-clockwise.
    pub corners: Vec<u32>,
    /// The links of all polygons, one after the other, by edge.
    pub links: Vec<NavLink>,
}

/// A cell of the mesh.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Cell {
    gx: i32,
    gy: i32,
    first: u32,
    count: u32,
}

/// Where a polygon's corners and links start; they end where the next polygon's start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Polygon {
    corner: u32,
    link: u32,
    area: u8,
}

/// A link: the target with the edge number above it, and the open part of the edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PackedLink {
    target_and_edge: u32,
    lo: u16,
    hi: u16,
}

impl PackedLink {
    fn target(self) -> PolyRef {
        PolyRef(self.target_and_edge & (POLYGON_LIMIT - 1))
    }

    fn edge(self) -> usize {
        // At most 7: the three bits above the target.
        (self.target_and_edge >> EDGE_SHIFT) as usize
    }
}

/// The way from one polygon into a neighbour: the open part of the edge between them, seen by a
/// body that walks through it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Portal {
    /// The polygon behind it.
    pub target: PolyRef,
    /// The end on the walker's left.
    pub left: DVec3,
    /// The end on the walker's right.
    pub right: DVec3,
}

impl Portal {
    /// The middle of the portal.
    pub fn middle(&self) -> DVec3 {
        self.left.midpoint(self.right)
    }
}

/// The navmesh of one level.
#[derive(Clone, PartialEq)]
pub struct NavMesh {
    cell_size: f64,
    origin: DVec2,
    agent: NavAgent,
    cells: Vec<Cell>,
    vertices: Vec<[i32; 3]>,
    /// One more than there are polygons: the last one only ends the ranges.
    polygons: Vec<Polygon>,
    corners: Vec<u32>,
    links: Vec<PackedLink>,
}

impl std::fmt::Debug for NavMesh {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NavMesh")
            .field("cells", &self.cells.len())
            .field("polygons", &self.polygon_count())
            .field("links", &self.links.len())
            .finish_non_exhaustive()
    }
}

/// The twice signed area of the triangle `a`, `b`, `c`: positive when `c` is left of `a` to `b`.
pub fn turn(a: DVec2, b: DVec2, c: DVec2) -> f64 {
    (b - a).perp_dot(c - a)
}

fn position([x, y, z]: [i32; 3]) -> DVec3 {
    DVec3::new(f64::from(x), f64::from(y), f64::from(z))
}

fn count(len: usize) -> Result<u32, NavMeshError> {
    u32::try_from(len).map_err(|_| NavMeshError::Counts)
}

impl NavMesh {
    /// The mesh of `parts`.
    ///
    /// # Errors
    /// The first check that fails ([`NavMeshError`]): the grid and the agent, the counts, the cell
    /// order, every polygon's corners, place and shape, every link and its way back.
    pub fn from_parts(parts: NavParts) -> Result<Self, NavMeshError> {
        let NavParts {
            cell_size_cm,
            origin,
            agent,
            cells,
            vertices,
            corner_counts,
            areas,
            link_counts,
            corners,
            links,
        } = parts;
        if !(origin.is_finite() && cell_size_cm.is_finite() && cell_size_cm > 0.0) {
            return Err(NavMeshError::Grid);
        }
        let sizes = [agent.radius_cm, agent.height_cm, agent.climb_cm];
        if !sizes.iter().all(|size| size.is_finite() && *size >= 0.0) {
            return Err(NavMeshError::Agent);
        }
        let total = count(corner_counts.len())?;
        if total == 0 {
            return Err(NavMeshError::Empty);
        }
        if total >= POLYGON_LIMIT
            || areas.len() != corner_counts.len()
            || link_counts.len() != corner_counts.len()
        {
            return Err(NavMeshError::Counts);
        }

        let mut first = 0_u32;
        let mut placed: Vec<Cell> = Vec::with_capacity(cells.len());
        for (index, cell) in cells.iter().enumerate() {
            if placed
                .last()
                .is_some_and(|last| (last.gy, last.gx) >= (cell.gy, cell.gx))
            {
                return Err(NavMeshError::CellOrder(count(index)?));
            }
            placed.push(Cell {
                gx: cell.gx,
                gy: cell.gy,
                first,
                count: cell.polygons,
            });
            first = first
                .checked_add(cell.polygons)
                .ok_or(NavMeshError::Counts)?;
        }
        if first != total {
            return Err(NavMeshError::Counts);
        }

        let mut polygons = Vec::with_capacity(corner_counts.len() + 1);
        let (mut corner, mut link) = (0_u32, 0_u32);
        for ((corner_count, area), link_count) in corner_counts.iter().zip(&areas).zip(&link_counts)
        {
            polygons.push(Polygon {
                corner,
                link,
                area: *area,
            });
            corner = corner
                .checked_add(u32::from(*corner_count))
                .ok_or(NavMeshError::Counts)?;
            link = link
                .checked_add(u32::from(*link_count))
                .ok_or(NavMeshError::Counts)?;
        }
        polygons.push(Polygon {
            corner,
            link,
            area: 0,
        });
        if corner != count(corners.len())? || link != count(links.len())? {
            return Err(NavMeshError::Counts);
        }

        let mut packed = Vec::with_capacity(links.len());
        for link in &links {
            // An edge or target too large for its bits is caught by `check_links`, which reads the
            // links as they were given.
            packed.push(PackedLink {
                target_and_edge: (link.target & (POLYGON_LIMIT - 1))
                    | (u32::from(link.edge & 7) << EDGE_SHIFT),
                lo: link.lo,
                hi: link.hi,
            });
        }
        let mesh = Self {
            cell_size: cell_size_cm,
            origin,
            agent,
            cells: placed,
            vertices,
            polygons,
            corners,
            links: packed,
        };
        mesh.check_polygons()?;
        mesh.check_links(&links)?;
        Ok(mesh)
    }

    /// Every polygon has 3 to 6 corners with a vertex, inside its cell, convex, counter-clockwise.
    fn check_polygons(&self) -> Result<(), NavMeshError> {
        for cell in &self.cells {
            let low = self.origin
                + DVec2::new(f64::from(cell.gx), f64::from(cell.gy)) * self.cell_size
                - CELL_SLACK_CM;
            let high = low + self.cell_size + 2.0 * CELL_SLACK_CM;
            for index in cell.first..cell.first.saturating_add(cell.count) {
                let corners = self.corner_numbers(PolyRef(index));
                if !(3..=usize::from(MAX_CORNERS)).contains(&corners.len()) {
                    return Err(NavMeshError::CornerCount(index));
                }
                let mut points = [DVec2::ZERO; MAX_CORNERS as usize];
                for (point, number) in points.iter_mut().zip(corners) {
                    let vertex = usize::try_from(*number)
                        .ok()
                        .and_then(|number| self.vertices.get(number))
                        .ok_or(NavMeshError::Corner(index))?;
                    *point = position(*vertex).truncate();
                    if point.cmplt(low).any() || point.cmpgt(high).any() {
                        return Err(NavMeshError::OutsideCell(index));
                    }
                }
                let points = points.get(..corners.len()).unwrap_or_default();
                if !convex(points) {
                    return Err(NavMeshError::Shape(index));
                }
            }
        }
        Ok(())
    }

    /// Every link leads over a non-empty part of an edge of its polygon to another polygon that has
    /// a link back.
    fn check_links(&self, given: &[NavLink]) -> Result<(), NavMeshError> {
        let total = self.polygon_count();
        let mut rest = given;
        for index in 0..total {
            let polygon = PolyRef(index);
            let corners = self.corner_numbers(polygon).len();
            let (own, after) = rest
                .split_at_checked(self.packed_links(polygon).len())
                .ok_or(NavMeshError::Counts)?;
            rest = after;
            let mut last_edge = 0;
            for link in own {
                if link.target >= total
                    || link.target == index
                    || usize::from(link.edge) >= corners
                    || link.edge < last_edge
                    || link.lo >= link.hi
                {
                    return Err(NavMeshError::Link(index));
                }
                last_edge = link.edge;
            }
        }
        for polygon in self.polygons() {
            for next in self.neighbours(polygon) {
                if !self.neighbours(next).any(|back| back == polygon) {
                    return Err(NavMeshError::OneWay(polygon.0));
                }
            }
        }
        Ok(())
    }

    /// The number of polygons.
    pub fn polygon_count(&self) -> u32 {
        // The list has one more entry than polygons, and fewer than `POLYGON_LIMIT` (`from_parts`).
        u32::try_from(self.polygons.len().saturating_sub(1)).unwrap_or(u32::MAX)
    }

    /// Every polygon, ascending.
    pub fn polygons(&self) -> impl Iterator<Item = PolyRef> + use<> {
        (0..self.polygon_count()).map(PolyRef)
    }

    /// The agent the mesh was built for.
    pub fn agent(&self) -> NavAgent {
        self.agent
    }

    /// The cell edge, cm.
    pub fn cell_size_cm(&self) -> f64 {
        self.cell_size
    }

    /// The bytes the mesh takes in memory (its lists; the struct itself is not counted).
    pub fn memory_bytes(&self) -> usize {
        size_of_val(self.cells.as_slice())
            + size_of_val(self.vertices.as_slice())
            + size_of_val(self.polygons.as_slice())
            + size_of_val(self.corners.as_slice())
            + size_of_val(self.links.as_slice())
    }

    /// The most polygons one cell has: what a lookup by position reads at most per cell.
    pub fn most_polygons_in_a_cell(&self) -> u32 {
        self.cells.iter().map(|cell| cell.count).max().unwrap_or(0)
    }

    /// The Recast area id of `polygon` (the manifest names the classes); `None` for no polygon.
    pub fn area(&self, polygon: PolyRef) -> Option<u8> {
        let index = usize::try_from(polygon.0).ok()?;
        (polygon.0 < self.polygon_count())
            .then(|| self.polygons.get(index).map(|p| p.area))
            .flatten()
    }

    /// The entries of `list` between the starts of `polygon` and of the next one.
    fn range<'mesh, T>(
        &'mesh self,
        list: &'mesh [T],
        polygon: PolyRef,
        start: impl Fn(&Polygon) -> u32,
    ) -> &'mesh [T] {
        usize::try_from(polygon.0)
            .ok()
            .and_then(|index| self.polygons.get(index..)?.first_chunk::<2>())
            .and_then(|[own, next]| {
                let from = usize::try_from(start(own)).ok()?;
                let to = usize::try_from(start(next)).ok()?;
                list.get(from..to)
            })
            .unwrap_or_default()
    }

    fn corner_numbers(&self, polygon: PolyRef) -> &[u32] {
        self.range(&self.corners, polygon, |p| p.corner)
    }

    fn packed_links(&self, polygon: PolyRef) -> &[PackedLink] {
        self.range(&self.links, polygon, |p| p.link)
    }

    /// The corners of `polygon`, counter-clockwise; none for no polygon.
    pub fn corners(&self, polygon: PolyRef) -> impl ExactSizeIterator<Item = DVec3> + Clone + '_ {
        self.corner_numbers(polygon).iter().map(move |number| {
            usize::try_from(*number)
                .ok()
                .and_then(|number| self.vertices.get(number))
                .map_or(DVec3::ZERO, |vertex| position(*vertex))
        })
    }

    /// The polygons a body reaches from `polygon` in one step; one of them can come twice, through
    /// two edges.
    pub fn neighbours(&self, polygon: PolyRef) -> impl Iterator<Item = PolyRef> + '_ {
        self.packed_links(polygon).iter().map(|link| link.target())
    }

    /// The ways out of `polygon`.
    pub fn portals(&self, polygon: PolyRef) -> impl Iterator<Item = Portal> + '_ {
        self.packed_links(polygon).iter().filter_map(move |link| {
            let (from, to) = self.edge(polygon, link.edge())?;
            // A counter-clockwise polygon lies left of its edges, so a body that leaves through one
            // has the edge's start on its right.
            Some(Portal {
                target: link.target(),
                left: from.lerp(to, share(link.hi)),
                right: from.lerp(to, share(link.lo)),
            })
        })
    }

    /// The two ends of an edge of `polygon`.
    fn edge(&self, polygon: PolyRef, edge: usize) -> Option<(DVec3, DVec3)> {
        let mut corners = self.corners(polygon);
        let next = if edge + 1 < corners.len() {
            edge + 1
        } else {
            0
        };
        let to = corners.clone().nth(next)?;
        Some((corners.nth(edge)?, to))
    }
}

/// A link's end as a share of its edge.
fn share(end: u16) -> f64 {
    f64::from(end) / f64::from(EDGE_END)
}

/// Whether `points` turn left at every corner, or go straight on, once around, with an area.
fn convex(points: &[DVec2]) -> bool {
    let at = |i: usize| points.get(i % points.len()).copied().unwrap_or_default();
    let mut area = 0.0;
    for i in 0..points.len() {
        // Every other corner left of (or on) every edge: a star that turns left twice around fails.
        let (from, to) = (at(i), at(i + 1));
        if from == to || points.iter().any(|p| turn(from, to, *p) < 0.0) {
            return false;
        }
        area += turn(at(0), from, to);
    }
    area > 0.0
}

#[cfg(test)]
mod tests;

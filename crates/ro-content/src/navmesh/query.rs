//! What the server asks a [`NavMesh`]: the polygon under a point, the nearest point on the mesh, and
//! whether a straight walk is open.
//!
//! Points are UE world positions in cm at the height of the **feet**, not of a body's centre. A
//! coordinate that is not finite, or a point away from the mesh, gets no answer; nothing here panics
//! or allocates.

use glam::{DVec2, DVec3};

use super::{Cell, NavMesh, PolyRef, turn};

/// The most polygons a straight line is followed through. A cell of build 2026-12-04
/// has 11 detail triangles on average, so at most as many polygons: 256 reach across some 20 cells,
/// 200 m, where a chase spans a few.
pub const MAX_LINE_POLYGONS: u32 = 256;

/// The slack on the share of a line or an edge: two of a link's 65,535 steps, so that a line
/// through the end of a portal is not lost to rounding (0.03 cm on an edge of 988 cm).
const SHARE_SLACK: f64 = 2.0 / 65_535.0;

/// What a straight walk between two points meets.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Line {
    /// The mesh is open all the way.
    Clear,
    /// The mesh ends here first: a wall, a ledge, a floor above or below the goal's.
    Blocked(DVec3),
    /// The start is not over the mesh: no answer.
    OffMesh,
    /// More than [`MAX_LINE_POLYGONS`] polygons: no answer.
    TooLong,
}

impl NavMesh {
    /// The polygon over or under `at` whose surface is nearest in height; of two equally near, the
    /// one with the lower number. `None` beside the mesh.
    pub fn poly_at(&self, at: DVec3) -> Option<PolyRef> {
        let spot = at.truncate();
        let cell = self.cell(self.column(at.x)?, self.row(at.y)?)?;
        let mut best: Option<(f64, PolyRef)> = None;
        for polygon in cell.polygons() {
            if !self.covers(polygon, spot) {
                continue;
            }
            let Some(height) = self.height_at(polygon, spot) else {
                continue;
            };
            let gap = (height - at.z).abs();
            if best.is_none_or(|(smallest, _)| gap < smallest) {
                best = Some((gap, polygon));
            }
        }
        best.map(|(_, polygon)| polygon)
    }

    /// The point of the mesh nearest to `at`, at most `radius_cm` away (in space, height included),
    /// and its polygon. A radius above one cell counts as one cell, so at most nine are read.
    pub fn nearest(&self, at: DVec3, radius_cm: f64) -> Option<(PolyRef, DVec3)> {
        let radius = radius_cm.min(self.cell_size);
        let limit = radius * radius;
        let mut best: Option<(f64, PolyRef, DVec3)> = None;
        self.for_each_around(at.truncate(), radius, |polygon| {
            let Some(point) = self.closest_point(polygon, at) else {
                return;
            };
            let distance = point.distance_squared(at);
            if distance <= limit && best.is_none_or(|(smallest, ..)| distance < smallest) {
                best = Some((distance, polygon, point));
            }
        });
        best.map(|(_, polygon, point)| (polygon, point))
    }

    /// Whether a polygon of any height lies at most `margin_cm` beside `(x, y)`; a margin above one
    /// cell counts as one cell.
    pub fn is_near(&self, x: f64, y: f64, margin_cm: f64) -> bool {
        let spot = DVec2::new(x, y);
        let margin = margin_cm.min(self.cell_size);
        let mut found = false;
        self.for_each_around(spot, margin, |polygon| {
            found = found
                || self
                    .closest_point(polygon, spot.extend(0.0))
                    .is_some_and(|p| p.truncate().distance_squared(spot) <= margin * margin);
        });
        found
    }

    /// Whether a body can walk straight from `from` to `to`.
    pub fn straight_line(&self, from: DVec3, to: DVec3) -> Line {
        let Some(mut current) = self.poly_at(from) else {
            return Line::OffMesh;
        };
        let goal = self.poly_at(to);
        let (start, end) = (from.truncate(), to.truncate());
        let way = end - start;
        if !way.is_finite() {
            return Line::OffMesh;
        }
        for _ in 0..MAX_LINE_POLYGONS {
            if goal == Some(current) {
                return Line::Clear;
            }
            let here = current;
            let blocked = |at: DVec2| {
                let height = self.height_at(here, at).unwrap_or(from.z);
                Line::Blocked(at.extend(height))
            };
            let leaves = self.leaves_at(current, start, way);
            if leaves >= 1.0 {
                // The line ends in this polygon. The goal's own polygon is another one: the
                // neighbour across an edge the goal lies on, or another floor.
                let climb = self.agent.climb_cm;
                let same_floor = goal.is_some_and(|goal| {
                    self.neighbours(current).any(|next| next == goal)
                        && self
                            .height_at(goal, end)
                            .zip(self.height_at(current, end))
                            .is_some_and(|(a, b)| (a - b).abs() <= climb)
                });
                return if same_floor {
                    Line::Clear
                } else {
                    blocked(end)
                };
            }
            let at = start + way * leaves;
            match self.next_polygon(current, start, way, leaves) {
                Some(next) => current = next,
                None => return blocked(at),
            }
        }
        Line::TooLong
    }

    /// The point of `polygon` nearest to `at` seen from above, with the polygon's height there;
    /// `None` for no polygon.
    pub fn closest_point(&self, polygon: PolyRef, at: DVec3) -> Option<DVec3> {
        let spot = at.truncate();
        if self.covers(polygon, spot) {
            return Some(spot.extend(self.height_at(polygon, spot)?));
        }
        let mut best: Option<(f64, DVec3)> = None;
        for (from, to) in self.edges(polygon) {
            let point = from.lerp(to, share_on(from, to, spot));
            let distance = point.truncate().distance_squared(spot);
            if best.is_none_or(|(smallest, _)| distance < smallest) {
                best = Some((distance, point));
            }
        }
        best.map(|(_, point)| point)
    }

    /// The height of `polygon` at `spot`: of the triangle of its fan that holds `spot`, or, beside
    /// the polygon, of the one `spot` is least outside of.
    pub fn height_at(&self, polygon: PolyRef, spot: DVec2) -> Option<f64> {
        let mut corners = self.corners(polygon);
        let first = corners.next()?;
        let mut best: Option<(f64, f64)> = None;
        for (b, c) in corners.clone().zip(corners.skip(1)) {
            let (a2, b2, c2) = (first.truncate(), b.truncate(), c.truncate());
            let whole = turn(a2, b2, c2);
            // Three corners in a line: their triangle holds no point the others do not.
            if whole <= 0.0 {
                continue;
            }
            let (of_a, of_b) = (turn(b2, c2, spot) / whole, turn(c2, a2, spot) / whole);
            let of_c = 1.0 - of_a - of_b;
            let inside = of_a.min(of_b).min(of_c);
            if best.is_none_or(|(most, _)| inside > most) {
                best = Some((inside, first.z * of_a + b.z * of_b + c.z * of_c));
            }
        }
        best.map(|(_, height)| height)
    }

    /// The edges of `polygon`, by number.
    fn edges(&self, polygon: PolyRef) -> impl Iterator<Item = (DVec3, DVec3)> + '_ {
        let corners = self.corners(polygon);
        let next = corners.clone().cycle().skip(1);
        corners.zip(next)
    }

    /// Whether `spot` lies in `polygon` seen from above, its edges included.
    fn covers(&self, polygon: PolyRef, spot: DVec2) -> bool {
        let mut any = false;
        for (from, to) in self.edges(polygon) {
            any = true;
            let side = turn(from.truncate(), to.truncate(), spot);
            // A coordinate that is not a number is outside.
            if side.is_nan() || side < 0.0 {
                return false;
            }
        }
        any
    }

    /// The share of the line `start` + `way` at which it leaves `polygon`; infinite when it never
    /// does.
    fn leaves_at(&self, polygon: PolyRef, start: DVec2, way: DVec2) -> f64 {
        self.edges(polygon)
            .filter_map(|(from, to)| crossing(from.truncate(), to.truncate(), start, way))
            .fold(f64::INFINITY, f64::min)
            // A start on the edge itself can come out a hair behind it.
            .max(0.0)
    }

    /// The polygon the line goes on in after leaving `polygon` at the share `leaves`. Through a
    /// corner the line leaves over two edges at once; either may have the link. Near a corner both
    /// edges fall within the slack, and the one the line crosses first is taken: the other one's
    /// neighbour does not hold the line beyond the corner (proptest seed fdad1879 of
    /// `a_walk_agrees_with_the_squares_it_crosses`).
    fn next_polygon(
        &self,
        polygon: PolyRef,
        start: DVec2,
        way: DVec2,
        leaves: f64,
    ) -> Option<PolyRef> {
        let at = start + way * leaves;
        self.portals(polygon)
            .filter_map(|portal| {
                // The body leaves over the portal's edge from its right end to its left end.
                let (from, to) = (portal.right.truncate(), portal.left.truncate());
                let crossed = crossing(from, to, start, way)?;
                let along = (at - from).dot(to - from) / from.distance_squared(to);
                let open = -SHARE_SLACK..=1.0 + SHARE_SLACK;
                (crossed <= leaves + SHARE_SLACK && open.contains(&along))
                    .then_some((crossed, portal.target))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, target)| target)
    }

    fn column(&self, x: f64) -> Option<i32> {
        whole((x - self.origin.x) / self.cell_size)
    }

    fn row(&self, y: f64) -> Option<i32> {
        whole((y - self.origin.y) / self.cell_size)
    }

    fn cell(&self, gx: i32, gy: i32) -> Option<&Cell> {
        self.cells
            .binary_search_by_key(&(gy, gx), |cell| (cell.gy, cell.gx))
            .ok()
            .and_then(|index| self.cells.get(index))
    }

    /// Calls `each` for every polygon of the cells within `radius` (at most one cell) of `spot`, by
    /// row, then column.
    fn for_each_around(&self, spot: DVec2, radius: f64, mut each: impl FnMut(PolyRef)) {
        let columns = self
            .column(spot.x - radius)
            .zip(self.column(spot.x + radius));
        let rows = self.row(spot.y - radius).zip(self.row(spot.y + radius));
        let Some(((left, right), (low, high))) = columns.zip(rows) else {
            return;
        };
        for gy in low..=high {
            for gx in left..=right {
                if let Some(cell) = self.cell(gx, gy) {
                    cell.polygons().for_each(&mut each);
                }
            }
        }
    }
}

impl Cell {
    fn polygons(&self) -> impl Iterator<Item = PolyRef> + use<> {
        (self.first..self.first.saturating_add(self.count)).map(PolyRef)
    }
}

/// Rounded down to a whole cell number; `None` for one that is not finite or does not fit.
fn whole(cells: f64) -> Option<i32> {
    let cells = cells.floor();
    #[expect(
        clippy::cast_possible_truncation,
        reason = "integral and inside the range"
    )]
    (cells >= f64::from(i32::MIN) && cells <= f64::from(i32::MAX)).then_some(cells as i32)
}

/// The share of `from` to `to` nearest to `spot`, seen from above.
fn share_on(from: DVec3, to: DVec3, spot: DVec2) -> f64 {
    let (from, to) = (from.truncate(), to.truncate());
    let length = from.distance_squared(to);
    if length > 0.0 {
        ((spot - from).dot(to - from) / length).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// The share of the line `start` + `way` at which it crosses the edge `from` to `to` of a
/// counter-clockwise polygon outwards; `None` for a line along the edge or inwards over it.
fn crossing(from: DVec2, to: DVec2, start: DVec2, way: DVec2) -> Option<f64> {
    // Outwards is right of the edge.
    let outward = -(to - from).perp();
    let speed = way.dot(outward);
    (speed > 0.0).then(|| (from - start).dot(outward) / speed)
}

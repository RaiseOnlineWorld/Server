//! The uniform interest grid (spec 9.5, §6.4 "our own uniform grid").
//!
//! The grid is horizontal: a unit is filed in the cell of its X/Y position (Unreal Z is up), so a
//! 3D radius query covers it through the cells its horizontal circle overlaps. Cells live in an
//! ordered map keyed `(column, row)`; only occupied cells are stored, and a cell that empties is
//! dropped. A query walks the occupied columns of its range and, inside each, the rows of its range,
//! so the work is bounded by the occupied cells, never by the radius alone, and the order is
//! deterministic.
//!
//! The grid does not remember positions: the caller passes the position a unit was filed at to
//! [`InterestGrid::relocate`] and [`InterestGrid::remove`] (the instance keeps it in the unit).

use crate::unit::UnitRef;
use glam::Vec3;
use std::collections::BTreeMap;
use std::collections::btree_map;
use std::num::NonZeroU32;

/// A cell: `(column, row)`, the X and Y cell indices.
type Cell = (i32, i32);

/// The units of an instance, filed by horizontal cell.
#[derive(Debug, Clone)]
pub struct InterestGrid {
    /// The cell edge in centimetres.
    cell_size_cm: f64,
    /// The occupied cells and their units, in insertion order inside a cell.
    cells: BTreeMap<Cell, Vec<UnitRef>>,
    /// The number of filed units.
    len: usize,
}

impl InterestGrid {
    /// An empty grid with cells of `cell_size_cm` ([`super::InterestConfig::cell_size`]).
    pub fn new(cell_size_cm: NonZeroU32) -> Self {
        Self {
            cell_size_cm: f64::from(cell_size_cm.get()),
            cells: BTreeMap::new(),
            len: 0,
        }
    }

    /// Files `unit` at `pos`. Filing a unit again in the cell it is already in changes nothing.
    pub fn insert(&mut self, unit: UnitRef, pos: Vec3) {
        let units = self.cells.entry(self.cell_of(pos)).or_default();
        if !units.contains(&unit) {
            units.push(unit);
            self.len = self.len.saturating_add(1);
        }
    }

    /// Moves `unit` from `from` (where it was filed) to `to`; nothing changes inside one cell.
    pub fn relocate(&mut self, unit: UnitRef, from: Vec3, to: Vec3) {
        if self.cell_of(from) != self.cell_of(to) {
            self.remove(unit, from);
            self.insert(unit, to);
        }
    }

    /// Removes `unit` filed at `pos`; a unit not filed there is ignored.
    pub fn remove(&mut self, unit: UnitRef, pos: Vec3) {
        let cell = self.cell_of(pos);
        let Some(units) = self.cells.get_mut(&cell) else {
            return;
        };
        if let Some(i) = units.iter().position(|u| *u == unit) {
            units.swap_remove(i);
            self.len = self.len.saturating_sub(1);
        }
        if units.is_empty() {
            self.cells.remove(&cell);
        }
    }

    /// The number of filed units.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether no unit is filed.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Every unit filed in a cell that the horizontal circle of `radius_cm` around `center`
    /// overlaps, each once. A superset of the units within `radius_cm`: the caller still checks the
    /// distance. Nothing for a non-finite center.
    pub fn candidates(&self, center: Vec3, radius_cm: u32) -> Candidates<'_> {
        Candidates {
            cells: &self.cells,
            query: Query::new(center, radius_cm, self.cell_size_cm),
            column: None,
            units: [].iter(),
        }
    }

    fn cell_of(&self, pos: Vec3) -> Cell {
        (
            axis_cell(f64::from(pos.x), self.cell_size_cm),
            axis_cell(f64::from(pos.y), self.cell_size_cm),
        )
    }
}

/// The cell index of coordinate `v`: `floor(v / size)`, clamped to the `i32` range; a NaN
/// coordinate goes to cell 0 (such a unit is never within any radius: its distance is NaN).
fn axis_cell(v: f64, size: f64) -> i32 {
    let index = (v / size).floor();
    if index.is_nan() {
        0
    } else {
        let clamped = index.clamp(f64::from(i32::MIN), f64::from(i32::MAX));
        #[expect(
            clippy::cast_possible_truncation,
            reason = "integral and clamped to the i32 range above"
        )]
        let cell = clamped as i32;
        cell
    }
}

/// One candidate query: the cell range of the circle's bounding square and the circle itself.
#[derive(Debug, Clone, Copy)]
struct Query {
    center_x: f64,
    center_y: f64,
    radius_sq: f64,
    cell_size_cm: f64,
    /// The next column to look at; `i64` so stepping past `i32::MAX` ends the walk.
    next_column: i64,
    last_column: i32,
    first_row: i32,
    last_row: i32,
}

impl Query {
    fn new(center: Vec3, radius_cm: u32, cell_size_cm: f64) -> Option<Self> {
        let (x, y) = (f64::from(center.x), f64::from(center.y));
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        let r = f64::from(radius_cm);
        Some(Self {
            center_x: x,
            center_y: y,
            radius_sq: r * r,
            cell_size_cm,
            next_column: i64::from(axis_cell(x - r, cell_size_cm)),
            last_column: axis_cell(x + r, cell_size_cm),
            first_row: axis_cell(y - r, cell_size_cm),
            last_row: axis_cell(y + r, cell_size_cm),
        })
    }

    /// Whether the circle overlaps `cell`. The outermost cells reach to infinity, because the
    /// clamped cell index files every farther position there.
    fn overlaps(&self, (column, row): Cell) -> bool {
        let dx = axis_gap(self.center_x, column, self.cell_size_cm);
        let dy = axis_gap(self.center_y, row, self.cell_size_cm);
        dx * dx + dy * dy <= self.radius_sq
    }
}

/// The distance from coordinate `c` to the span of cell `index` on one axis (0 inside it).
fn axis_gap(c: f64, index: i32, size: f64) -> f64 {
    let low = if index == i32::MIN {
        f64::NEG_INFINITY
    } else {
        f64::from(index) * size
    };
    let high = if index == i32::MAX {
        f64::INFINITY
    } else {
        (f64::from(index) + 1.0) * size
    };
    if c < low {
        low - c
    } else if c > high {
        c - high
    } else {
        0.0
    }
}

/// The units of [`InterestGrid::candidates`], column by column, row by row.
#[derive(Debug)]
pub struct Candidates<'a> {
    cells: &'a BTreeMap<Cell, Vec<UnitRef>>,
    /// `None` once the walk is over (or for a non-finite center).
    query: Option<Query>,
    /// The cells of the current column inside the row range.
    column: Option<btree_map::Range<'a, Cell, Vec<UnitRef>>>,
    /// The units of the current cell.
    units: std::slice::Iter<'a, UnitRef>,
}

impl Iterator for Candidates<'_> {
    type Item = UnitRef;

    fn next(&mut self) -> Option<UnitRef> {
        loop {
            if let Some(unit) = self.units.next() {
                return Some(*unit);
            }
            let query = self.query?;
            if let Some(column) = self.column.as_mut() {
                match column.next() {
                    Some((cell, units)) => {
                        if query.overlaps(*cell) {
                            self.units = units.iter();
                        }
                        continue;
                    }
                    None => self.column = None,
                }
            }
            // The next occupied column of the range.
            let next = i32::try_from(query.next_column)
                .ok()
                .filter(|c| *c <= query.last_column)
                .and_then(|c| self.cells.range((c, query.first_row)..).next())
                .map(|((column, _), _)| *column)
                .filter(|c| *c <= query.last_column);
            let Some(column) = next else {
                self.query = None;
                return None;
            };
            self.column = Some(
                self.cells
                    .range((column, query.first_row)..=(column, query.last_row)),
            );
            if let Some(q) = self.query.as_mut() {
                q.next_column = i64::from(column).saturating_add(1);
            }
        }
    }
}

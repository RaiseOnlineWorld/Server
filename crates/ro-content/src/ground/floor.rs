//! The ground of a level with floors (Phase 5 Task 5c): floors end in the open, so a landing must not
//! touch a cell without ground.

use super::LevelGround;

impl LevelGround {
    /// The radius of the largest disk around `(x, y)`, at most `radius` cm, that touches no cell without
    /// ground; 0 when the cell of the centre has none, or for a radius that is not finite and positive.
    pub fn grounded_radius(&self, x: f64, y: f64, radius: f64) -> f64 {
        let bare = |x: f64, y: f64| {
            self.grid()
                .layers_at(x, y)
                .is_none_or(|layers| layers.is_empty())
        };
        let spec = self.grid().spec();
        let Some((gx, gy)) = spec.cell_of(x, y) else {
            return 0.0;
        };
        if !(radius.is_finite() && radius > 0.0) || bare(x, y) {
            return 0.0;
        }
        let cell = spec.cell_size();
        let (cx, cy) = spec.centre(gx, gy);
        let extent = f64::from(spec.width().max(spec.height()));
        let reach = ((radius / cell).floor() + 1.0).min(extent) * cell;
        let away =
            || std::iter::successors(Some(-reach), |d| Some(d + cell)).take_while(|d| *d <= reach);
        // How far the nearest edge of the cell around `centre` is on one axis.
        let gap = |centre: f64, at: f64| ((centre - at).abs() - cell / 2.0).max(0.0);
        away()
            .flat_map(|dx| away().map(move |dy| (cx + dx, cy + dy)))
            .filter(|(px, py)| bare(*px, *py))
            .map(|(px, py)| gap(px, x).hypot(gap(py, y)))
            .fold(radius, f64::min)
    }
}

#[cfg(test)]
mod tests {
    use crate::ground::grid::{GridSpec, LayeredGrid};
    use crate::ground::{GroundGrids, LevelGround};

    /// 10 x 10 cells of 200 cm from (-1000, -1000); the columns from `first_bare` on have no ground.
    fn ground(first_bare: usize) -> LevelGround {
        let spec = GridSpec::new(-1000.0, -1000.0, 200.0, 10, 10).unwrap();
        let cells: Vec<Vec<i32>> = (0..100)
            .map(|i| {
                if i % 10 >= first_bare {
                    vec![]
                } else {
                    vec![0]
                }
            })
            .collect();
        let mut grounds = GroundGrids::new();
        grounds
            .insert("/L", LayeredGrid::from_cells(spec, &cells).unwrap(), 35.0)
            .unwrap();
        grounds.level("/L").unwrap().clone()
    }

    #[test]
    fn a_disk_ends_where_the_ground_ends() {
        // The columns 0 to 6 end at x = 400.
        assert_eq!(ground(7).grounded_radius(0.0, 0.0, 750.0), 400.0);
        assert_eq!(ground(7).grounded_radius(100.0, 0.0, 750.0), 300.0);
        // Ground all around: the disk keeps its radius.
        assert_eq!(ground(7).grounded_radius(0.0, 0.0, 300.0), 300.0);
        assert_eq!(ground(10).grounded_radius(0.0, 0.0, 750.0), 750.0);
        // Outside the grid there is no ground either.
        assert_eq!(ground(10).grounded_radius(0.0, 0.0, 5000.0), 1000.0);
    }

    #[test]
    fn a_centre_without_ground_has_no_disk() {
        assert_eq!(ground(7).grounded_radius(500.0, 0.0, 750.0), 0.0);
        assert_eq!(ground(7).grounded_radius(5000.0, 0.0, 750.0), 0.0);
        assert_eq!(ground(7).grounded_radius(0.0, 0.0, f64::NAN), 0.0);
        assert_eq!(ground(7).grounded_radius(f64::NAN, 0.0, 750.0), 0.0);
    }
}

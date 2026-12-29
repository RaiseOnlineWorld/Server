//! The polygon under a point, the nearest point, the straight walk.

use super::*;

/// Ground with a bridge 500 cm above its middle, and a ramp of three polygons up to the bridge's
/// east end: numbers 0 to 2 the ground from west to east, 3 the bridge, 4 to 6 the ramp's parts.
fn bridge() -> NavMesh {
    let mesh = Sketch::new(1000)
        .rect(0, 0, 100, 100, 0)
        .rect(100, 0, 200, 100, 0)
        .rect(200, 0, 300, 100, 0)
        .rect(100, 0, 200, 100, 500)
        .ramp(200, 0, 300, 100, 500, 300)
        .ramp(300, 0, 400, 100, 300, 100)
        .rect(400, 0, 500, 100, 100)
        .build()
        .unwrap();
    assert_eq!(mesh.polygon_count(), 7);
    mesh
}

#[test]
fn the_polygon_under_a_point_is_the_one_nearest_in_height() {
    let mesh = bridge();
    assert_eq!(under(&mesh, 150.0, 50.0, 0.0), Some(1));
    assert_eq!(under(&mesh, 150.0, 50.0, 249.0), Some(1));
    assert_eq!(under(&mesh, 150.0, 50.0, 251.0), Some(3));
    assert_eq!(under(&mesh, 150.0, 50.0, 9000.0), Some(3));
    // Equally near: the lower number.
    assert_eq!(under(&mesh, 150.0, 50.0, 250.0), Some(1));
    // Edges belong to a polygon; beside the mesh, off its cells and without a number, none does.
    assert_eq!(under(&mesh, 0.0, 0.0, 0.0), Some(0));
    assert_eq!(under(&mesh, 50.0, 100.5, 0.0), None);
    assert_eq!(under(&mesh, -5000.0, 50.0, 0.0), None);
    assert_eq!(under(&mesh, 1e300, 50.0, 0.0), None);
    assert_eq!(under(&mesh, f64::NAN, 50.0, 0.0), None);
    assert_eq!(under(&mesh, 50.0, f64::INFINITY, 0.0), None);
}

#[test]
fn a_slope_has_its_height_at_every_point() {
    let mesh = Sketch::new(400)
        .ramp(0, 0, 100, 100, 0, 60)
        .build()
        .unwrap();
    let ramp = mesh.polygons().next().unwrap();
    // 60 cm over 100 cm; the points fall into both triangles of the fan.
    assert_eq!(mesh.height_at(ramp, DVec2::new(50.0, 25.0)), Some(30.0));
    assert_eq!(mesh.height_at(ramp, DVec2::new(50.0, 75.0)), Some(30.0));
    assert_eq!(mesh.height_at(ramp, DVec2::new(100.0, 100.0)), Some(60.0));
}

#[test]
fn the_nearest_point_counts_the_height_and_respects_the_radius() {
    let mesh = bridge();
    // 30 cm south of the ground's middle polygon.
    let (polygon, point) = mesh.nearest(at(150.0, -30.0, 0.0), 40.0).unwrap();
    assert_eq!((polygon.index(), point), (1, at(150.0, 0.0, 0.0)));
    assert_eq!(mesh.nearest(at(150.0, -30.0, 0.0), 29.0), None);
    // Under the bridge, but nearer to it.
    let (polygon, point) = mesh.nearest(at(150.0, 50.0, 480.0), 40.0).unwrap();
    assert_eq!((polygon.index(), point), (3, at(150.0, 50.0, 500.0)));
    assert_eq!(mesh.nearest(at(150.0, 50.0, 200.0), 100.0), None);
    assert_eq!(mesh.nearest(at(f64::NAN, 0.0, 0.0), 100.0), None);
}

#[test]
fn the_nearest_point_is_found_across_a_cell_border() {
    // The only polygon lies in cell (1, 1); the point in cell (0, 0).
    let mesh = Sketch::new(400)
        .rect(400, 400, 500, 500, 0)
        .build()
        .unwrap();
    let (_, point) = mesh.nearest(at(397.0, 396.0, 0.0), 5.0).unwrap();
    assert_eq!(point, at(400.0, 400.0, 0.0));
    assert!(mesh.is_near(397.0, 396.0, 5.0));
    assert!(!mesh.is_near(397.0, 396.0, 4.9));
    // A radius larger than a cell reads no farther than the next cells.
    assert_eq!(mesh.nearest(at(-10.0, 0.0, 0.0), 1e12), None);
}

#[test]
fn a_straight_walk_over_open_floor_is_clear() {
    let mesh = squares(&["......", "......", "......"]).unwrap();
    let walk = |from: (f64, f64), to: (f64, f64)| {
        mesh.straight_line(at(from.0, from.1, 0.0), at(to.0, to.1, 0.0))
    };
    assert_eq!(walk((50.0, 50.0), (550.0, 250.0)), Line::Clear);
    assert_eq!(walk((550.0, 250.0), (50.0, 50.0)), Line::Clear);
    // Straight through corners, along the edges between squares, and nowhere.
    assert_eq!(walk((50.0, 50.0), (250.0, 250.0)), Line::Clear);
    assert_eq!(walk((250.0, 50.0), (50.0, 250.0)), Line::Clear);
    assert_eq!(walk((0.0, 100.0), (600.0, 100.0)), Line::Clear);
    assert_eq!(walk((50.0, 50.0), (50.0, 50.0)), Line::Clear);
}

#[test]
fn a_wall_blocks_the_walk_where_it_stands() {
    let mesh = squares(&["..#..", "..#..", "....."]).unwrap();
    assert_eq!(
        mesh.straight_line(at(50.0, 50.0, 0.0), at(450.0, 50.0, 0.0)),
        Line::Blocked(at(200.0, 50.0, 0.0))
    );
    assert_eq!(
        mesh.straight_line(at(450.0, 50.0, 0.0), at(50.0, 50.0, 0.0)),
        Line::Blocked(at(300.0, 50.0, 0.0))
    );
    // Below the wall the way is open.
    assert_eq!(
        mesh.straight_line(at(50.0, 250.0, 0.0), at(450.0, 250.0, 0.0)),
        Line::Clear
    );
    // Into the wall, and off the edge of the world.
    assert_eq!(
        mesh.straight_line(at(50.0, 50.0, 0.0), at(250.0, 50.0, 0.0)),
        Line::Blocked(at(200.0, 50.0, 0.0))
    );
    assert_eq!(
        mesh.straight_line(at(50.0, 50.0, 0.0), at(50.0, -750.0, 0.0)),
        Line::Blocked(at(50.0, 0.0, 0.0))
    );
    // From inside the wall there is no answer.
    assert_eq!(
        mesh.straight_line(at(250.0, 50.0, 0.0), at(50.0, 50.0, 0.0)),
        Line::OffMesh
    );
}

#[test]
fn two_walls_that_touch_at_a_corner_leave_no_gap() {
    let mesh = squares(&[".#", "#."]).unwrap();
    assert_eq!(
        mesh.straight_line(at(50.0, 50.0, 0.0), at(150.0, 150.0, 0.0)),
        Line::Blocked(at(100.0, 100.0, 0.0))
    );
}

#[test]
fn an_edge_is_open_only_where_its_link_says() {
    // A wide square beside a narrow door in its east edge, from y 100 to 200.
    let mesh = Sketch::new(400)
        .rect(0, 0, 100, 300, 0)
        .rect(100, 100, 200, 200, 0)
        .build()
        .unwrap();
    assert_eq!(
        mesh.straight_line(at(50.0, 150.0, 0.0), at(150.0, 150.0, 0.0)),
        Line::Clear
    );
    assert_eq!(
        mesh.straight_line(at(50.0, 40.0, 0.0), at(150.0, 80.0, 0.0)),
        Line::Blocked(at(100.0, 60.0, 0.0))
    );
}

#[test]
fn a_ledge_and_another_floor_block_the_walk() {
    let ledge = squares(&[".1"]).unwrap();
    assert_eq!(
        ledge.straight_line(at(50.0, 50.0, 0.0), at(150.0, 50.0, 100.0)),
        Line::Blocked(at(100.0, 50.0, 0.0))
    );
    let mesh = bridge();
    // Under the bridge to a goal on it: the way ends below the goal.
    assert_eq!(
        mesh.straight_line(at(50.0, 50.0, 0.0), at(150.0, 50.0, 500.0)),
        Line::Blocked(at(150.0, 50.0, 0.0))
    );
    // Down the ramp from the bridge.
    assert_eq!(
        mesh.straight_line(at(150.0, 50.0, 500.0), at(450.0, 50.0, 100.0)),
        Line::Clear
    );
}

/// P9-461: the two proptest seeds of `a_walk_agrees_with_the_squares_it_crosses` (runs b1701-test2f,
/// seed af478528, and b1701-test2g, seed fdad1879), kept as plain cases besides the regression file.
/// Both lines leave their first square within the share slack of its north-east corner: across the
/// north edge first, then the east one. Before 9239682f7 the walk went on over the east edge, whose
/// neighbour does not hold the line beyond the corner, and came out `Blocked` on an open field. A
/// line from inside the hole has no answer.
#[test]
fn a_walk_past_a_corner_goes_on_through_the_edge_it_crosses_first() {
    let open = squares(&["........"; 8]).unwrap();
    let mut holed = vec!["........"; 8];
    holed[0] = "#.......";
    let holed = squares(&holed).unwrap();
    let seeds = [
        (
            (88.8887444695831, 95.41229943321176),
            (573.0968956811487, 295.527321609928),
        ),
        (
            (9.188608256018318, 152.30512402325192),
            (736.376698185442, 771.7249963562627),
        ),
    ];
    for (from, to) in seeds {
        let (a, b) = (at(from.0, from.1, 0.0), at(to.0, to.1, 0.0));
        assert_eq!(open.straight_line(a, b), Line::Clear, "{a} to {b}");
        assert_eq!(open.straight_line(b, a), Line::Clear, "{b} to {a}");
    }
    // The first seed starts inside the hole of square (0, 0); the second one passes beside it.
    let ((x, y), (to_x, to_y)) = seeds[0];
    assert_eq!(
        holed.straight_line(at(x, y, 0.0), at(to_x, to_y, 0.0)),
        Line::OffMesh
    );
    let ((x, y), (to_x, to_y)) = seeds[1];
    assert_eq!(
        holed.straight_line(at(x, y, 0.0), at(to_x, to_y, 0.0)),
        Line::Clear
    );
}

#[test]
fn a_line_over_too_many_polygons_gets_no_answer() {
    let row = ".".repeat(300);
    let mesh = squares(&[&row]).unwrap();
    let end = |square: f64| at(square * 100.0 + 50.0, 50.0, 0.0);
    assert_eq!(mesh.straight_line(end(0.0), end(255.0)), Line::Clear);
    assert_eq!(mesh.straight_line(end(0.0), end(256.0)), Line::TooLong);
}

proptest! {
    /// On an open field every walk is clear, from every point to every point; a field with one hole
    /// answers each walk the way sampling the line does.
    #[test]
    fn a_walk_agrees_with_the_squares_it_crosses(
        from in (0.0_f64..800.0, 0.0_f64..800.0),
        to in (0.0_f64..800.0, 0.0_f64..800.0),
        hole in (0_usize..8, 0_usize..8),
    ) {
        let open = squares(&["........"; 8]).unwrap();
        let (a, b) = (at(from.0, from.1, 0.0), at(to.0, to.1, 0.0));
        prop_assert_eq!(open.straight_line(a, b), Line::Clear);

        let rows: Vec<String> = (0..8)
            .map(|y| (0..8).map(|x| if (x, y) == hole { '#' } else { '.' }).collect())
            .collect();
        let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
        let mesh = squares(&rows).unwrap();
        // The samples miss a hole only where the line cuts less than a step off its corner, so one
        // direction is claimed: a sample well inside the hole means the walk is not clear.
        let in_hole = |p: DVec3| {
            let (x, y) = (p.x / 100.0, p.y / 100.0);
            let (hx, hy) = (
                f64::from(u32::try_from(hole.0).unwrap()),
                f64::from(u32::try_from(hole.1).unwrap()),
            );
            x > hx + 0.01 && x < hx + 0.99 && y > hy + 0.01 && y < hy + 0.99
        };
        if (0..=1000).any(|i| in_hole(a.lerp(b, f64::from(i) / 1000.0))) {
            prop_assert_ne!(mesh.straight_line(a, b), Line::Clear);
        }
    }
}

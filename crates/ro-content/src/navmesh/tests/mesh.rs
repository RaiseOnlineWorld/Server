//! The checks of a mesh and what it answers about its own polygons.

use super::*;

/// The error of [`pair`]'s parts after `damage`.
fn refused(damage: impl FnOnce(&mut NavParts)) -> NavMeshError {
    let mut parts = pair().parts();
    damage(&mut parts);
    NavMesh::from_parts(parts).unwrap_err()
}

#[test]
fn a_good_mesh_names_its_polygons_corners_and_portals() {
    let mesh = pair().build().unwrap();
    assert_eq!(mesh.polygon_count(), 2);
    assert_eq!(mesh.agent(), AGENT);
    assert_eq!(mesh.cell_size_cm(), 400.0);
    assert_eq!(mesh.most_polygons_in_a_cell(), 2);
    let polygons: Vec<PolyRef> = mesh.polygons().collect();
    let [west, east] = polygons[..] else {
        panic!("two polygons: {polygons:?}");
    };
    assert_eq!(mesh.area(west), Some(63));
    assert_eq!(
        mesh.corners(west).collect::<Vec<_>>(),
        [
            at(0.0, 0.0, 0.0),
            at(100.0, 0.0, 0.0),
            at(100.0, 100.0, 0.0),
            at(0.0, 100.0, 0.0)
        ]
    );
    assert_eq!(mesh.neighbours(west).collect::<Vec<_>>(), [east]);
    // Walking east, north is on the left.
    let portals: Vec<Portal> = mesh.portals(west).collect();
    assert_eq!(
        portals,
        [Portal {
            target: east,
            left: at(100.0, 100.0, 0.0),
            right: at(100.0, 0.0, 0.0),
        }]
    );
    assert_eq!(portals[0].middle(), at(100.0, 50.0, 0.0));
    // Walking west, south is.
    let back: Vec<Portal> = mesh.portals(east).collect();
    assert_eq!(back[0].left, at(100.0, 0.0, 10.0));
    assert_eq!(back[0].right, at(100.0, 100.0, 10.0));
}

#[test]
fn a_polygon_of_another_mesh_gets_no_answer() {
    let other = squares(&["....", "...."]).unwrap();
    let foreign = other.polygons().last().unwrap();
    let mesh = pair().build().unwrap();
    assert_eq!(mesh.area(foreign), None);
    assert_eq!(mesh.corners(foreign).len(), 0);
    assert_eq!(mesh.neighbours(foreign).count(), 0);
    assert_eq!(mesh.closest_point(foreign, DVec3::ZERO), None);
    assert_eq!(mesh.height_at(foreign, DVec2::ZERO), None);
}

#[test]
fn the_memory_is_the_sum_of_the_lists() {
    // 1 cell of 16 bytes, 8 vertices and 2 + 1 polygons of 12, 8 corners of 4, 2 links of 8.
    let mesh = pair().build().unwrap();
    assert_eq!(mesh.memory_bytes(), 16 + 8 * 12 + 3 * 12 + 8 * 4 + 2 * 8);
}

#[test]
fn a_grid_or_agent_that_is_no_size_is_refused() {
    assert_eq!(refused(|p| p.cell_size_cm = 0.0), NavMeshError::Grid);
    assert_eq!(refused(|p| p.cell_size_cm = f64::NAN), NavMeshError::Grid);
    assert_eq!(refused(|p| p.origin.x = f64::INFINITY), NavMeshError::Grid);
    assert_eq!(refused(|p| p.agent.radius_cm = -1.0), NavMeshError::Agent);
    assert_eq!(
        refused(|p| p.agent.climb_cm = f64::NAN),
        NavMeshError::Agent
    );
}

#[test]
fn counts_that_do_not_add_up_are_refused() {
    assert_eq!(refused(|p| p.cells[0].polygons = 1), NavMeshError::Counts);
    assert_eq!(
        refused(|p| p.cells[0].polygons = u32::MAX),
        NavMeshError::Counts
    );
    assert_eq!(
        refused(|p| {
            p.areas.pop();
        }),
        NavMeshError::Counts
    );
    assert_eq!(refused(|p| p.corner_counts[1] = 3), NavMeshError::Counts);
    assert_eq!(refused(|p| p.link_counts[1] = 0), NavMeshError::Counts);
    let empty = Sketch::new(400);
    assert_eq!(empty.build().unwrap_err(), NavMeshError::Empty);
}

#[test]
fn cells_out_of_order_are_refused() {
    let mut parts = Sketch::new(400)
        .rect(0, 0, 100, 100, 0)
        .rect(400, 0, 500, 100, 0)
        .parts();
    assert!(NavMesh::from_parts(parts.clone()).is_ok(), "vacuum guard");
    parts.cells[1].gx = 0;
    assert_eq!(
        NavMesh::from_parts(parts).unwrap_err(),
        NavMeshError::CellOrder(1)
    );
}

#[test]
fn a_polygon_that_is_no_convex_shape_in_its_cell_is_refused() {
    assert_eq!(
        refused(|p| {
            // Two corners for the first polygon, six for the second: the sum stays.
            p.corner_counts = vec![2, 6];
        }),
        NavMeshError::CornerCount(0)
    );
    assert_eq!(refused(|p| p.corners[5] = 8), NavMeshError::Corner(1));
    // One centimetre past the cell is the rounding the exporter may do; two are not.
    assert!(
        {
            let mut parts = pair().parts();
            parts.vertices[0][0] = -1;
            NavMesh::from_parts(parts).is_ok()
        },
        "vacuum guard"
    );
    assert_eq!(
        refused(|p| p.vertices[0][0] = -2),
        NavMeshError::OutsideCell(0)
    );
    // Clockwise.
    assert_eq!(
        refused(|p| p.corners[..4].reverse()),
        NavMeshError::Shape(0)
    );
    // The third corner pulled inside the triangle of the others.
    assert_eq!(
        refused(|p| p.vertices[2] = [40, 40, 0]),
        NavMeshError::Shape(0)
    );
    // Two corners in one place, and four in a line.
    assert_eq!(refused(|p| p.corners[1] = 0), NavMeshError::Shape(0));
    assert_eq!(
        refused(|p| {
            p.vertices[2] = [60, 0, 0];
            p.vertices[3] = [30, 0, 0];
        }),
        NavMeshError::Shape(0)
    );
}

#[test]
fn a_corner_on_a_straight_edge_is_allowed() {
    let mut parts = pair().parts();
    // The west square as a triangle with a fourth corner in the middle of its south edge.
    parts.vertices[..4].copy_from_slice(&[[0, 0, 0], [50, 0, 0], [100, 0, 0], [100, 100, 0]]);
    parts.links[0].edge = 2;
    let mesh = NavMesh::from_parts(parts).unwrap();
    assert_eq!(under(&mesh, 50.0, 10.0, 0.0), Some(0));
    assert_eq!(under(&mesh, 10.0, 50.0, 0.0), None);
}

#[test]
fn a_link_that_leads_nowhere_or_only_one_way_is_refused() {
    assert_eq!(refused(|p| p.links[0].target = 2), NavMeshError::Link(0));
    assert_eq!(
        refused(|p| p.links[0].target = 1 + POLYGON_LIMIT),
        NavMeshError::Link(0)
    );
    assert_eq!(refused(|p| p.links[1].target = 1), NavMeshError::Link(1));
    assert_eq!(refused(|p| p.links[0].edge = 4), NavMeshError::Link(0));
    assert_eq!(refused(|p| p.links[0].hi = 0), NavMeshError::Link(0));
    assert_eq!(
        refused(|p| {
            p.links.pop();
            p.link_counts[1] = 0;
        }),
        NavMeshError::OneWay(0)
    );
    // Links by edge: the second of a row of three has one to the east (1) and one to the west (3).
    let mut parts = Sketch::new(400)
        .rect(0, 0, 100, 100, 0)
        .rect(100, 0, 200, 100, 0)
        .rect(200, 0, 300, 100, 0)
        .parts();
    assert_eq!(parts.link_counts, [1, 2, 1], "vacuum guard");
    parts.links.swap(1, 2);
    assert_eq!(
        NavMesh::from_parts(parts).unwrap_err(),
        NavMeshError::Link(1)
    );
}

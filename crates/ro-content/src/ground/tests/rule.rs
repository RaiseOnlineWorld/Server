//! The grid read back cell by cell, the lookup outside it and the two rules of section 7c.

use super::*;

#[test]
fn a_file_reads_back_cell_by_cell() {
    let cells = sample_cells();
    let grid = decode(&file(3, 2, &cells)).unwrap();
    assert_eq!(grid.layer_total(), 9);
    assert_eq!(grid.cells_with_ground(), 5);
    assert_eq!(grid.spec().width(), 3);
    assert_eq!(grid.spec().height(), 2);
    for (i, expected) in cells.iter().enumerate() {
        let i = u32::try_from(i).unwrap();
        let (gx, gy) = (i % 3, i / 3);
        let (x, y) = centre(gx, gy);
        assert_eq!(
            heights(grid.layers_at(x, y)),
            Some(expected.clone()),
            "cell {i}"
        );
        // Every point of a cell reads its layers: the corner it starts at, not the one it ends at.
        let (left, bottom) = (x - 100.0, y - 100.0);
        assert_eq!(
            heights(grid.layers_at(left, bottom)),
            Some(expected.clone())
        );
        assert_eq!(
            heights(grid.layers_at(left + 199.999, bottom + 199.999)),
            Some(expected.clone())
        );
    }
}

#[test]
fn outside_the_grid_and_non_finite_coordinates_find_no_cell() {
    let grid = decode(&file(3, 2, &sample_cells())).unwrap();
    for (x, y) in [
        (-400.001, 0.0),
        (200.0, 0.0),
        (0.0, -200.001),
        (0.0, 200.0),
        (f64::NAN, 0.0),
        (0.0, f64::INFINITY),
        (f64::NEG_INFINITY, f64::NEG_INFINITY),
    ] {
        assert!(grid.layers_at(x, y).is_none(), "({x}, {y})");
        assert_eq!(grid.ground_at(x, y, 0.0, 35.0), None);
    }
    // Vacuum guard: the grid has ground inside.
    let (x, y) = centre(1, 0);
    assert_eq!(grid.ground_at(x, y, 0.0, 35.0), Some(120));
}

#[test]
fn a_cell_without_layers_or_a_z_that_is_not_finite_has_no_ground() {
    let grid = decode(&file(3, 2, &sample_cells())).unwrap();
    let (x, y) = centre(0, 0);
    assert!(grid.layers_at(x, y).unwrap().is_empty());
    assert_eq!(grid.ground_at(x, y, 0.0, 35.0), None);
    let (x, y) = centre(1, 0);
    assert_eq!(grid.ground_at(x, y, f64::NAN, 35.0), None);
    assert_eq!(grid.ground_at(x, y, f64::INFINITY, 35.0), None);
    assert_eq!(grid.ground_at(x, y, 0.0, 35.0), Some(120));
}

#[test]
fn the_rule_takes_the_highest_layer_within_one_step() {
    // Terrain 100, a bridge 600, a roof 900 (layers more than one step apart).
    let grid = one_cell(&[100, 600, 900]);
    let at = |z: f64, step: f64| grid.ground_at(100.0, 100.0, z, step);
    // Standing on the terrain, above it, or just under it within one step.
    assert_eq!(at(100.0, 35.0), Some(100));
    assert_eq!(at(400.0, 35.0), Some(100));
    assert_eq!(at(66.0, 35.0), Some(100));
    // Exactly one step under a layer: it is still "at or below z + step".
    assert_eq!(at(565.0, 35.0), Some(600));
    assert_eq!(at(564.999, 35.0), Some(100));
    // On the bridge and on the roof.
    assert_eq!(at(600.0, 35.0), Some(600));
    assert_eq!(at(899.0, 35.0), Some(900));
    assert_eq!(at(5000.0, 35.0), Some(900));
    // With step 0 (a level without navmesh) the rule is "at or below z".
    assert_eq!(at(599.0, 0.0), Some(100));
    assert_eq!(at(600.0, 0.0), Some(600));
}

#[test]
fn below_every_layer_the_nearest_one_is_taken_and_a_tie_goes_down() {
    let grid = one_cell(&[100, 600]);
    assert_eq!(grid.ground_at(100.0, 100.0, 20.0, 35.0), Some(100));
    assert_eq!(grid.ground_at(100.0, 100.0, -5000.0, 35.0), Some(100));
    // With step 0 and z under every layer, the lower layer is the nearest.
    assert_eq!(grid.ground_at(100.0, 100.0, 64.0, 0.0), Some(100));
    // A tie (a step that reaches no layer, z halfway between two layers) goes to the lower one:
    // only possible with layers closer than twice the distance to z, which the pick handles alone.
    let layers = one_cell(&[100, 200]);
    let picked = grid::pick(layers.layers_at(0.0, 0.0).unwrap(), 150.0, -100.0);
    assert_eq!(picked, Some(100));
    let picked = grid::pick(layers.layers_at(0.0, 0.0).unwrap(), 151.0, -100.0);
    assert_eq!(picked, Some(200));
}

#[test]
fn a_step_takes_the_nearest_layer_and_a_tie_goes_down() {
    // A floor far below, the terrain, a bridge 500 cm above it.
    let grid = one_cell(&[-19_632, 144, 644]);
    let at = |z: f64| grid.step_at(100.0, 100.0, z);
    // The terrain rose 44 cm: the placement rule falls to the floor, the step does not.
    assert_eq!(grid.ground_at(100.0, 100.0, 100.0, 35.0), Some(-19_632));
    assert_eq!(at(100.0), Some(144));
    assert_eq!(at(144.0), Some(144));
    // Halfway between the terrain and the bridge (394): the lower one; above it the bridge.
    assert_eq!(at(394.0), Some(144));
    assert_eq!(at(394.001), Some(644));
    assert_eq!(at(-30_000.0), Some(-19_632));
    assert_eq!(at(f64::NAN), None);
    assert_eq!(grid.step_at(-1.0, 100.0, 144.0), None, "outside the grid");
}

#[test]
fn a_grid_larger_than_one_tile_reads_every_cell() {
    // 19 x 17 cells: three tiles across with a partial last one, an empty tile, sparse cells.
    let (width, height) = (19_u32, 17_u32);
    let cells: Vec<Vec<i32>> = (0..width * height)
        .map(|i| {
            let (gx, gy) = (i % width, i / width);
            if (8..16).contains(&gx) && (8..16).contains(&gy) {
                vec![] // the tile (1, 1) is empty
            } else {
                let base = i32::try_from(i).unwrap() * 3 - 400;
                (0..(i % 4))
                    .map(|k| base + 100 * i32::try_from(k).unwrap())
                    .collect()
            }
        })
        .collect();
    let grid = decode(&file_at(0.0, 0.0, width, height, &cells)).unwrap();
    let mut checked = 0;
    for gy in 0..height {
        for gx in 0..width {
            let expected = &cells[(gy * width + gx) as usize];
            let got: Vec<i32> = grid.cell_layers(gx as usize, gy as usize).iter().collect();
            assert_eq!(&got, expected, "cell ({gx}, {gy})");
            checked += 1;
        }
    }
    assert_eq!(checked, 19 * 17);
    assert_eq!(
        grid.cells_with_ground(),
        cells.iter().filter(|c| !c.is_empty()).count() as u64
    );
}

/// `highest_within`: every cell the disk touches counts, none beyond it, each with the layer nearest to the
/// centre's ground.
#[test]
fn the_highest_surface_of_a_disk_is_found_in_the_cells_it_touches() {
    let spec = GridSpec::new(0.0, 0.0, 200.0, 5, 5).unwrap();
    let mut cells = vec![vec![10]; 25];
    cells[2 * 5 + 4] = vec![70, 900]; // two cells east of the centre: x 800 .. 1000
    cells[0] = vec![500]; // the corner cell: its near corner is 424 cm from the centre
    let mut grounds = GroundGrids::new();
    let grid = LayeredGrid::from_cells(spec, &cells).unwrap();
    grounds.insert("/L", grid, 35.0).unwrap();
    let level = grounds.level("/L").unwrap();
    let highest = |radius| level.highest_within(500.0, 500.0, 50.0, radius);
    assert_eq!(highest(0.0), Some(10));
    assert_eq!(highest(299.0), Some(10));
    assert_eq!(
        highest(301.0),
        Some(70),
        "the layer near the ground, not the roof"
    );
    assert_eq!(highest(424.0), Some(70));
    assert_eq!(highest(425.0), Some(500));
    // never outside the grid, and no endless search
    for radius in [1e30, f64::MAX] {
        assert_eq!(highest(radius), Some(500));
    }
    for radius in [f64::NAN, f64::INFINITY, -5.0] {
        assert_eq!(highest(radius), Some(10), "{radius}");
    }
    assert_eq!(level.highest_within(-900.0, 500.0, 50.0, 5000.0), None);
}

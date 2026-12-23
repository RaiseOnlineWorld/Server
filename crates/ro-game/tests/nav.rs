//! The navmesh in the game crate: the validator and the path search on hand-made meshes (Phase 8
//! Tasks 9 and 18). One square of a drawing is 100 cm.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeSet;
use std::sync::Arc;

use glam::Vec3;
use proptest::prelude::*;
use ro_content::NavMesh;
use ro_content::navmesh::Line;
use ro_content::navmesh::sketch::{Sketch, squares};
use ro_game::nav::path::{MAX_POLYGONS, PathBudget, PathFinder, PathOutcome, SNAP_CM};
use ro_game::nav::{NavMeshValidator, NavValidator};

/// A point on the floor at height 0.
fn on(x: f32, y: f32) -> Vec3 {
    Vec3::new(x, y, 0.0)
}

/// A search with a budget of its own.
fn search(mesh: &NavMesh, from: Vec3, to: Vec3, max_polygons: u16) -> (PathOutcome, Vec<Vec3>) {
    let mut budget = PathBudget::new(u32::from(max_polygons));
    let mut way = vec![Vec3::ONE];
    let outcome =
        PathFinder::new(max_polygons).find(mesh, from, to, max_polygons, &mut budget, &mut way);
    (outcome, way)
}

fn find(mesh: &NavMesh, from: Vec3, to: Vec3) -> (PathOutcome, Vec<Vec3>) {
    search(mesh, from, to, MAX_POLYGONS)
}

/// Two rooms with a wall between them and a way around it in the south.
fn wall() -> NavMesh {
    squares(&["..#..", "..#..", "....."]).unwrap()
}

#[test]
fn over_open_floor_the_way_is_the_goal() {
    let mesh = squares(&["......", "......", "......"]).unwrap();
    assert_eq!(
        find(&mesh, on(50.0, 50.0), on(550.0, 250.0)),
        (PathOutcome::Found, vec![on(550.0, 250.0)])
    );
    // Both ends in one polygon.
    assert_eq!(
        find(&mesh, on(10.0, 10.0), on(90.0, 20.0)),
        (PathOutcome::Found, vec![on(90.0, 20.0)])
    );
}

#[test]
fn the_way_leads_around_a_wall_over_its_corners() {
    let mesh = wall();
    let (outcome, way) = find(&mesh, on(40.0, 50.0), on(450.0, 50.0));
    assert_eq!(outcome, PathOutcome::Found);
    // The two corners of the wall, one after the other, then the goal.
    let corners = [on(200.0, 200.0), on(300.0, 200.0), on(450.0, 50.0)];
    assert!(way.ends_with(&corners), "{way:?}");
}

#[test]
fn a_door_narrower_than_its_wall_is_entered_through_its_opening() {
    let mesh = Sketch::new(400)
        .rect(0, 0, 100, 300, 0)
        .rect(100, 100, 200, 200, 0)
        .build()
        .unwrap();
    assert_eq!(
        find(&mesh, on(50.0, 20.0), on(190.0, 110.0)),
        (PathOutcome::Found, vec![on(100.0, 100.0), on(190.0, 110.0)])
    );
}

#[test]
fn a_goal_on_the_floor_above_is_reached_over_the_ramp() {
    // A path east, a ramp up at its end, and back west on the gallery.
    let mesh = Sketch::new(1000)
        .rect(0, 0, 100, 100, 0)
        .rect(100, 0, 200, 100, 0)
        .ramp(200, 0, 300, 100, 0, 60)
        .ramp(300, 0, 400, 100, 60, 120)
        .rect(300, 100, 400, 200, 120)
        .rect(200, 100, 300, 200, 120)
        .build()
        .unwrap();
    let goal = Vec3::new(250.0, 150.0, 120.0);
    let (outcome, way) = find(&mesh, on(50.0, 50.0), goal);
    assert_eq!(outcome, PathOutcome::Found);
    assert_eq!(way, vec![Vec3::new(300.0, 100.0, 60.0), goal]);
}

#[test]
fn a_ledge_is_never_climbed() {
    // The middle square of the first row stands 200 cm above the rest.
    let mesh = squares(&[".2.", "..."]).unwrap();
    let (outcome, way) = find(&mesh, on(50.0, 50.0), Vec3::new(150.0, 50.0, 200.0));
    assert_eq!(
        (outcome, way),
        (PathOutcome::Partial, vec![on(100.0, 50.0)])
    );
}

#[test]
fn without_a_way_the_nearest_reachable_point_is_taken() {
    let mesh = squares(&["..#.", "..#.", "..#."]).unwrap();
    let (outcome, way) = find(&mesh, on(50.0, 50.0), on(350.0, 250.0));
    assert_eq!(outcome, PathOutcome::Partial);
    assert_eq!(way.last(), Some(&on(200.0, 250.0)));
    // Already at that point: no way, not a way to itself.
    let mesh = squares(&[".#."]).unwrap();
    assert_eq!(
        find(&mesh, on(100.0, 50.0), on(250.0, 50.0)),
        (PathOutcome::None, vec![])
    );
}

#[test]
fn an_end_beside_the_mesh_is_taken_to_it_or_has_no_way() {
    let mesh = squares(&["......"]).unwrap();
    assert_eq!(
        find(&mesh, on(50.0, -40.0), on(550.0, 140.0)),
        (PathOutcome::Found, vec![on(550.0, 100.0)])
    );
    assert_eq!(SNAP_CM, 300.0, "the distances below are chosen for it");
    let none = (PathOutcome::None, vec![]);
    assert_eq!(find(&mesh, on(50.0, -301.0), on(550.0, 50.0)), none);
    assert_eq!(find(&mesh, on(50.0, 50.0), on(550.0, 401.0)), none);
    assert_eq!(find(&mesh, on(f32::NAN, 50.0), on(550.0, 50.0)), none);
}

#[test]
fn a_path_search_stays_in_its_budget() {
    let row = ".".repeat(40);
    let mesh = squares(&[&row]).unwrap();
    let (start, goal) = (on(50.0, 50.0), on(3950.0, 50.0));
    // 40 squares in a row: 40 polygons to open.
    assert_eq!(
        search(&mesh, start, goal, 40),
        (PathOutcome::Found, vec![goal])
    );
    // With 10 the way ends at the end of the tenth square.
    assert_eq!(
        search(&mesh, start, goal, 10),
        (PathOutcome::Partial, vec![on(1000.0, 50.0)])
    );

    let mut finder = PathFinder::new(40);
    let mut budget = PathBudget::new(90);
    let mut way = Vec::new();
    let mut ask = |budget: &mut PathBudget, way: &mut Vec<Vec3>| {
        let outcome = finder.find(&mesh, start, goal, 40, budget, way);
        (outcome, budget.left())
    };
    assert_eq!(ask(&mut budget, &mut way), (PathOutcome::Found, 50));
    assert_eq!(ask(&mut budget, &mut way), (PathOutcome::Found, 10));
    // A search of up to 40 polygons might not fit into 10: it is not begun, and costs nothing.
    assert_eq!(ask(&mut budget, &mut way), (PathOutcome::Postponed, 10));
    assert_eq!(way, vec![]);
    // The next tick has a new budget.
    let mut next = PathBudget::new(90);
    assert_eq!(ask(&mut next, &mut way), (PathOutcome::Found, 50));
}

#[test]
fn a_search_without_a_start_still_costs_one() {
    let mesh = wall();
    let mut finder = PathFinder::default();
    let mut budget = PathBudget::new(300);
    let mut way = Vec::new();
    let far = on(-9000.0, 0.0);
    let outcome = finder.find(&mesh, far, far, MAX_POLYGONS, &mut budget, &mut way);
    assert_eq!((outcome, budget.left()), (PathOutcome::None, 299));
}

#[test]
fn a_finder_used_again_gives_the_same_way() {
    let mesh = wall();
    let (from, to) = (on(40.0, 50.0), on(450.0, 50.0));
    let fresh = find(&mesh, from, to);
    let mut finder = PathFinder::new(MAX_POLYGONS);
    let mut way = Vec::new();
    for (a, b) in [(to, from), (from, on(40.0, 250.0)), (from, to)] {
        let mut budget = PathBudget::new(u32::from(MAX_POLYGONS));
        finder.find(&mesh, a, b, MAX_POLYGONS, &mut budget, &mut way);
    }
    assert_eq!(way, fresh.1);
}

#[test]
fn a_level_without_a_navmesh_accepts_every_position() {
    let nav = NavMeshValidator::new(None);
    assert!(nav.mesh().is_none());
    assert!(nav.is_walkable(on(1e9, -1e9)));
    assert!(nav.line_of_sight(on(0.0, 0.0), on(1e9, 0.0)));
}

#[test]
fn a_position_is_walkable_up_to_the_agents_radius_beside_the_mesh() {
    let nav = NavMeshValidator::new(Some(Arc::new(wall())));
    assert!(nav.is_walkable(on(50.0, 50.0)));
    // The height is not looked at.
    assert!(nav.is_walkable(Vec3::new(50.0, 50.0, 5000.0)));
    assert!(nav.is_walkable(on(235.0, 50.0)));
    assert!(!nav.is_walkable(on(236.0, 50.0)));
    assert!(nav.is_walkable(on(50.0, -35.0)));
    assert!(!nav.is_walkable(on(50.0, -36.0)));
    assert!(!nav.is_walkable(on(f32::NAN, 50.0)));
}

#[test]
fn a_wall_is_not_seen_through_and_what_the_mesh_cannot_tell_is() {
    let nav = NavMeshValidator::new(Some(Arc::new(wall())));
    assert!(!nav.line_of_sight(on(50.0, 50.0), on(450.0, 50.0)));
    assert!(nav.line_of_sight(on(50.0, 250.0), on(450.0, 250.0)));
    // Either end beside the mesh.
    assert!(nav.line_of_sight(on(50.0, 50.0), on(250.0, 50.0)));
    assert!(nav.line_of_sight(on(250.0, 50.0), on(50.0, 50.0)));
}

/// The squares of `rows` a walk in four directions reaches from `start`.
fn reachable(rows: &[Vec<bool>], start: (usize, usize)) -> BTreeSet<(usize, usize)> {
    let floor = |(x, y): (usize, usize)| rows.get(y).and_then(|r| r.get(x)) == Some(&true);
    let mut seen = BTreeSet::from([start]);
    let mut waiting = vec![start];
    while let Some((x, y)) = waiting.pop() {
        let around = [
            (x + 1, y),
            (x.wrapping_sub(1), y),
            (x, y + 1),
            (x, y.wrapping_sub(1)),
        ];
        for next in around {
            if floor(next) && seen.insert(next) {
                waiting.push(next);
            }
        }
    }
    seen
}

#[allow(clippy::cast_precision_loss, reason = "a drawing of 8 squares")]
fn centre((x, y): (usize, usize)) -> Vec3 {
    on(x as f32 * 100.0 + 50.0, y as f32 * 100.0 + 50.0)
}

proptest! {
    /// On a random field a way is found exactly when one exists, and no leg of it runs through a
    /// wall: a leg may touch a wall's corner, so only points at least 1 cm inside a square count.
    #[test]
    fn a_way_is_found_when_there_is_one_and_crosses_no_wall(
        rows in proptest::collection::vec(proptest::collection::vec(proptest::bool::weighted(0.7), 8), 8),
        from in any::<prop::sample::Index>(),
        to in any::<prop::sample::Index>(),
    ) {
        let floor: Vec<(usize, usize)> = (0..8)
            .flat_map(|y| (0..8).map(move |x| (x, y)))
            .filter(|&(x, y)| rows[y][x])
            .collect();
        prop_assume!(!floor.is_empty());
        let drawing: Vec<String> = rows
            .iter()
            .map(|row| row.iter().map(|floor| if *floor { '.' } else { '#' }).collect())
            .collect();
        let drawing: Vec<&str> = drawing.iter().map(String::as_str).collect();
        let mesh = squares(&drawing).unwrap();
        let (from, to) = (*from.get(&floor), *to.get(&floor));
        let (outcome, way) = find(&mesh, centre(from), centre(to));
        let connected = reachable(&rows, from).contains(&to);
        prop_assert_eq!(outcome == PathOutcome::Found, connected);
        if connected {
            prop_assert_eq!(way.last(), Some(&centre(to)));
        }
        let mut at = centre(from);
        for corner in way {
            for step in 0..=200_u8 {
                let point = at.lerp(corner, f32::from(step) / 200.0);
                let (x, y) = (point.x / 100.0, point.y / 100.0);
                let inside = |v: f32| (0.01..=0.99).contains(&(v - v.floor()));
                if inside(x) && inside(y) {
                    let under = mesh.poly_at(point.as_dvec3());
                    prop_assert!(under.is_some(), "{point} on the way {at} to {corner}");
                }
            }
            at = corner;
        }
        // A straight walk that is clear needs no way around: the way is found too.
        let line = mesh.straight_line(centre(from).as_dvec3(), centre(to).as_dvec3());
        prop_assert!(line != Line::Clear || connected);
    }
}

//! The monsters on a level's navmesh (Phase 8 Task 18): the way around a wall, line of sight for the
//! aggro triggers and attack rows that ask for it, and a spawn draw moved onto the mesh. Hand-made
//! meshes at the origin (`ro_content::navmesh::sketch`, one square 100 cm); the tests' content has
//! no ground grid, so heights stay where the spawn put them.

use super::*;
use ro_content::navmesh::sketch::squares;
use ro_game::nav::NavMeshValidator;

/// Two rooms with a wall between them (x 200 to 300, y 0 to 200) and a way round it in the south.
fn walled() -> Arc<dyn NavValidator> {
    let mesh = squares(&["..#..", "..#..", "....."]).unwrap();
    Arc::new(NavMeshValidator::new(Some(Arc::new(mesh))))
}

/// The same five by three squares without the wall.
fn open() -> Arc<dyn NavValidator> {
    let mesh = squares(&[".....", ".....", "....."]).unwrap();
    Arc::new(NavMeshValidator::new(Some(Arc::new(mesh))))
}

/// The monster's spot in the west room, on the floor.
const WEST: Vec3 = Vec3::new(40.0, 50.0, 0.0);

/// A player's location over the floor at `(x, y)`.
fn player_at(x: f32, y: f32) -> Vec3 {
    Vec3::new(x, y, ro_content::ground::PLAYER_HALF_HEIGHT_CM)
}

/// One Stationary body of `profile` at [`WEST`], spawned over the navigation `nav`.
fn one_at_west(profile: AiProfile, nav: Arc<dyn NavValidator>) -> (World, NpcKey) {
    let w = World::spawned_with_nav(
        content(
            vec![point_at(0, WEST, MONSTER, 1, 0.0)],
            vec![(MONSTER, profile)],
        ),
        nav,
    );
    let npc = w.the_npc();
    assert_eq!(w.npc(npc).unit.position.truncate(), WEST.truncate());
    (w, npc)
}

/// Whether the leg from `a` to `b` passes through the inside of the wall of [`walled`], sampled
/// every 0.5 % of the leg (its edges and corners are open floor's). The samples use the monotonic
/// form `a + (b - a) * s`: `Vec3::lerp` is `a * (1 - s) + b * s`, which puts a leg along the wall's
/// edge (y = 200 at both ends) at y = 199.99998 at s = 66/200 in f32, inside the wall by rounding
/// alone.
fn through_the_wall(a: Vec3, b: Vec3) -> bool {
    (0..=200_u8).any(|share| {
        let p = a.lerp_monotonic(b, f32::from(share) / 200.0);
        p.x > 200.0 && p.x < 300.0 && p.y > 0.0 && p.y < 200.0
    })
}

/// A monster that chases a player behind a wall walks round it over the way the path search found,
/// never through it, and reaches its target.
#[test]
fn a_monster_walks_around_a_wall() {
    // Aggro 1000 cm, melee reach 100 cm: the player 410 cm away behind the wall is taken and chased.
    let profile = AiProfile {
        aggro: Some(AggroTrigger {
            distance_cm: 1000.0,
            ..beast().aggro.unwrap()
        }),
        melee_distance_cm: 100.0,
        ..beast()
    };
    let (mut w, npc) = one_at_west(profile, walled());
    let p = w.add_player(1, player_at(450.0, 50.0));
    let mut walked = vec![w.npc(npc).unit.position];
    let mut reached = false;
    for _ in 0..200 {
        w.step();
        walked.push(w.npc(npc).unit.position);
        if matches!(w.npc(npc).ai, AiState::Attack { .. }) {
            reached = true;
            break;
        }
    }
    assert!(reached, "{:?} after {walked:?}", w.npc(npc).ai);
    assert!(engaged_with(&w.npc(npc).ai, p));
    for leg in walked.windows(2) {
        assert!(
            !through_the_wall(leg[0], leg[1]),
            "{leg:?} crosses the wall"
        );
    }
    // Vacuum guard: the walk went round the wall's end, and ended within reach.
    assert!(walked.iter().any(|at| at.y >= 200.0), "{walked:?}");
    let last = *walked.last().unwrap();
    assert!(horizontal(last, player_at(450.0, 50.0)) <= 100.0, "{last}");
}

/// An aggro trigger that asks for line of sight does not take a player behind a wall; it takes one
/// in sight, and a trigger that does not ask takes the one behind the wall. An attack row that asks
/// for sight does not swing at a target behind the wall within its reach: it walks on.
#[test]
fn a_monster_does_not_see_through_a_wall() {
    let sighted = |sight: bool| AiProfile {
        aggro: Some(AggroTrigger {
            line_of_sight: sight,
            ..beast().aggro.unwrap()
        }),
        ..beast()
    };
    // The Beast's aggro is 500 cm: the player 410 cm away behind the wall is inside it.
    let behind = player_at(450.0, 50.0);
    let (mut w, npc) = one_at_west(sighted(true), walled());
    let p = w.add_player(1, behind);
    w.run(secs(2));
    assert_eq!(w.target(npc), None, "{:?}", w.npc(npc).ai);
    // In sight, 200 cm north over open floor: taken within one think and the tick that applies it.
    w.move_player(p, player_at(40.0, 250.0));
    let taken = w.run_until(SCAN + TICK, |w| engaged_with(&w.npc(npc).ai, p));
    assert!(taken, "{:?}", w.npc(npc).ai);

    // Vacuum guard: the same player behind the wall, a trigger that does not ask for sight.
    let (mut blind, blind_npc) = one_at_west(sighted(false), walled());
    let q = blind.add_player(1, behind);
    let taken = blind.run_until(SCAN + TICK, |w| engaged_with(&w.npc(blind_npc).ai, q));
    assert!(taken, "{:?}", blind.npc(blind_npc).ai);
    // Within the melee reach (500 cm) and no sight asked for the attack: a swing, no chase.
    assert!(
        matches!(blind.npc(blind_npc).ai, AiState::Attack { .. }),
        "{:?}",
        blind.npc(blind_npc).ai
    );

    // An attack row that asks for sight: the same target is chased, not struck.
    let looking = AiProfile {
        attack_requires_line_of_sight: true,
        ..sighted(false)
    };
    let (mut w, npc) = one_at_west(looking.clone(), walled());
    let r = w.add_player(1, behind);
    let taken = w.run_until(SCAN + TICK, |w| engaged_with(&w.npc(npc).ai, r));
    assert!(taken, "{:?}", w.npc(npc).ai);
    assert!(
        matches!(w.npc(npc).ai, AiState::Chase { .. }),
        "{:?}",
        w.npc(npc).ai
    );
    // Without the wall the same row strikes at once.
    let (mut open_world, open_npc) = one_at_west(looking, open());
    let s = open_world.add_player(1, behind);
    let taken = open_world.run_until(SCAN + TICK, |w| engaged_with(&w.npc(open_npc).ai, s));
    assert!(taken, "{:?}", open_world.npc(open_npc).ai);
    assert!(
        matches!(open_world.npc(open_npc).ai, AiState::Attack { .. }),
        "{:?}",
        open_world.npc(open_npc).ai
    );
}

/// A body drawn at a spot beside the mesh stands on its edge (Phase 8 Task 18); without a mesh it
/// stands where it was drawn.
#[test]
fn a_spawn_draw_lands_on_the_mesh() {
    // Four squares in a row: the mesh ends at y = 100; the point stands 50 cm beside it.
    let mesh = squares(&["...."]).unwrap();
    let nav: Arc<dyn NavValidator> = Arc::new(NavMeshValidator::new(Some(Arc::new(mesh))));
    let beside = Vec3::new(200.0, 150.0, 0.0);
    let spawned = |nav: Arc<dyn NavValidator>| {
        let w = World::spawned_with_nav(
            content(
                vec![point_at(0, beside, MONSTER, 1, 0.0)],
                vec![(MONSTER, beast())],
            ),
            nav,
        );
        let npc = w.the_npc();
        w.npc(npc).unit.position
    };
    let on_mesh = spawned(nav);
    assert_eq!(on_mesh.truncate(), glam::Vec2::new(200.0, 100.0));
    // Vacuum guard: the same draw without a mesh.
    let kept = spawned(Arc::new(AlwaysWalkable));
    assert_eq!(kept.truncate(), beside.truncate());
    assert_eq!(on_mesh.z, kept.z, "only X and Y move");
}

/// P9-467 (K372 (4)): a wander point drawn beside the mesh is moved onto it when the monster thinks.
/// Without a mesh the same draws lie beside it.
#[test]
fn a_wander_point_lands_on_the_mesh() {
    // Four squares in a row (x 0 to 400, y 0 to 100), the home in the middle: every point drawn
    // within 250 cm of it lies within 200 cm of the mesh, inside the reach of the snap (300 cm).
    let home = Vec3::new(200.0, 50.0, 0.0);
    let wanderer = AiProfile {
        aggro: None,
        wander: Wander {
            kind: EnumIdleType::RandomLocation,
            radius_cm: 250.0,
            delay: RawAiDelay(0.1),
        },
        ..beast()
    };
    let drawn = |nav: Arc<dyn NavValidator>| {
        let mut w = World::spawned_with_nav(
            content(
                vec![point_at(0, home, MONSTER, 1, 0.0)],
                vec![(MONSTER, wanderer.clone())],
            ),
            nav,
        );
        let npc = w.the_npc();
        // The height a wander point keeps: its home's.
        let home_z = w.npc(npc).memory.home.z;
        // A player far away keeps the instance thinking; it pulls nothing.
        let _far = w.add_player(1, player_at(200_000.0, 50.0));
        let mut points: Vec<Vec3> = Vec::new();
        for _ in 0..(20_000 / 50) {
            w.step();
            if let AiState::Wander { to } = w.npc(npc).ai
                && points.last() != Some(&to)
            {
                points.push(to);
            }
        }
        (points, home_z)
    };
    let mesh = squares(&["...."]).unwrap();
    let (on_mesh, home_z) = drawn(Arc::new(NavMeshValidator::new(Some(Arc::new(mesh)))));
    assert!(on_mesh.len() >= 5, "{on_mesh:?}");
    for to in &on_mesh {
        assert!(
            (0.0..=400.0).contains(&to.x) && (0.0..=100.0).contains(&to.y),
            "{to} lies beside the mesh"
        );
        assert_eq!(to.z, home_z, "only X and Y move");
    }
    // Vacuum guard: without a mesh some of the draws lie beside the four squares.
    let (kept, _) = drawn(Arc::new(AlwaysWalkable));
    assert!(kept.len() >= 5, "{kept:?}");
    assert!(
        kept.iter().any(|to| !(0.0..=100.0).contains(&to.y)),
        "{kept:?}"
    );
}

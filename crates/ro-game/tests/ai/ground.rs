//! A spawned NPC on the ground (Phase 4 Task 4b; K178, K182; `docs/phase-4/ground-height.md` section
//! 7c, `re-ground-height.md` Q4-1..3): its spawn, every step of a chase, a wander and the walk home,
//! and its respawn land on the layer the rule picks, its location the capsule's half height above it
//! (`instance/ground.rs`); without ground data it keeps its height.
//!
//! The grid is synthetic: 200 cm cells around point 0, terrain rising 40 cm per cell along X (more
//! than the 35 cm step, so a step uphill always meets a layer above its reach) and, over the cells
//! 25 ..= 35, a bridge 500 cm above the terrain. A cell's ground is one height for every point of
//! the cell, so an NPC's height is compared exactly with the layer of its cell: no tolerance.

use super::*;
use ro_content::ground::GridSpec;
use ro_content::{GroundGrids, LayeredGrid, NpcTemplate, RawBoxLife};
use ro_game::effect::Effect;
use ro_game::movement::broadcast::SyncParts;
use ro_game::npc::broadcast::StateTimes;
use ro_protocol::enums::EMovementMode;

/// The grid's corner: 20 cells west and 10 cells south of point 0.
const ORIGIN_X: f64 = -204_000.0;
const ORIGIN_Y: f64 = -42_000.0;
/// The cell edge of the committed grids (K185).
const CELL_CM: f64 = 200.0;
const WIDTH: u32 = 60;
const HEIGHT: u32 = 20;
/// The cell column of point 0.
const HOME_COLUMN: i32 = 20;
/// The terrain of point 0's column.
const HOME_TERRAIN_CM: i32 = -1500;
/// The terrain's rise per cell along X.
const RISE_CM: i32 = 40;
/// The bridge's height above the terrain, and its columns.
const BRIDGE_CM: i32 = 500;
const BRIDGE_COLUMNS: std::ops::RangeInclusive<i32> = 25..=35;
/// The step of the rule (`mergeDistance` of every navmesh level of build 2026-12-04).
const STEP_CM: f64 = 35.0;
/// The half height the location follows (`pawn_capsule_height`), and the other capsule's, which it
/// does not: the two columns of Gloomgong 70009, whose official states settled the question.
const HALF_HEIGHT_CM: f32 = 90.0;
const OTHER_CAPSULE_CM: f32 = 110.0;

/// The terrain of column `gx`.
fn terrain(gx: i32) -> i32 {
    HOME_TERRAIN_CM + RISE_CM * (gx - HOME_COLUMN)
}

/// The column of `x`.
#[allow(clippy::cast_possible_truncation, reason = "a test grid of 60 columns")]
fn column(x: f32) -> i32 {
    ((f64::from(x) - ORIGIN_X) / CELL_CM).floor() as i32
}

/// The terrain under `at`, cm.
#[allow(clippy::cast_precision_loss, reason = "whole cm far below 2^24")]
fn terrain_under(at: Vec3) -> f32 {
    terrain(column(at.x)) as f32
}

/// The height of the monster's location standing on the terrain under `at`.
fn standing(at: Vec3) -> f32 {
    terrain_under(at) + HALF_HEIGHT_CM
}

/// The monster's template: its capsules.
fn template() -> NpcTemplate {
    NpcTemplate {
        npc_id: MONSTER,
        name: "Gloomgong".to_owned(),
        actor_class_path: "/Game/MMO/AI/AIBehaviorToolkit/Blueprints/BP_NPC_Base.BP_NPC_Base_C"
            .to_owned(),
        skeletal_mesh_path: String::new(),
        animation_instance_path: String::new(),
        capsule_height_cm: OTHER_CAPSULE_CM,
        capsule_radius_cm: 90.0,
        pawn_capsule_height_cm: HALF_HEIGHT_CM,
        pawn_capsule_radius_cm: 40.0,
        scale_x: 1.0,
        scale_y: 1.0,
        scale_z: 1.0,
        family_type: 0,
        npc_title: 0,
        is_target_select_disabled: false,
        box_life: RawBoxLife(0.0),
    }
}

/// The layers of every cell: the terrain, and the bridge over its columns.
fn grid() -> LayeredGrid {
    grid_over(None)
}

/// [`grid`] with a floor at `deep` under every cell, as L_Dorion has one far below its terrain.
fn grid_over(deep: Option<i32>) -> LayeredGrid {
    let spec = GridSpec::new(ORIGIN_X, ORIGIN_Y, CELL_CM, WIDTH, HEIGHT).unwrap();
    let cells: Vec<Vec<i32>> = (0..WIDTH * HEIGHT)
        .map(|i| {
            let gx = i32::try_from(i % WIDTH).unwrap();
            let mut layers: Vec<i32> = deep.into_iter().collect();
            layers.push(terrain(gx));
            if BRIDGE_COLUMNS.contains(&gx) {
                layers.push(terrain(gx) + BRIDGE_CM);
            }
            layers
        })
        .collect();
    LayeredGrid::from_cells(spec, &cells).unwrap()
}

/// The ground of the Dorion level: [`grid`].
fn ground() -> GroundGrids {
    let mut grids = GroundGrids::new();
    grids.insert(common::DORION_LEVEL, grid(), STEP_CM).unwrap();
    grids
}

/// A world of `points` with the Beast (its template's capsules) on the synthetic ground, spawned.
fn on_ground(points: Vec<SpawnPointDef>, profile: AiProfile) -> World {
    World::spawned(
        content(points, vec![(MONSTER, profile)])
            .npc(template())
            .ground(ground()),
    )
}

/// Point 0 moved to `at`.
fn point_0_at(at: Vec3, radius_cm: f32) -> SpawnPointDef {
    point_at(0, at, MONSTER, 1, radius_cm)
}

#[test]
fn the_synthetic_grid_holds_what_the_tests_expect() {
    let grid = grid();
    let home = position(0);
    let layers: Vec<i32> = grid
        .layers_at(f64::from(home.x), f64::from(home.y))
        .unwrap()
        .iter()
        .collect();
    assert_eq!(layers, vec![HOME_TERRAIN_CM]);
    assert_eq!(column(home.x), HOME_COLUMN);
    let bridge = east(home, 1100.0);
    assert_eq!(column(bridge.x), 25);
    let layers: Vec<i32> = grid
        .layers_at(f64::from(bridge.x), f64::from(bridge.y))
        .unwrap()
        .iter()
        .collect();
    assert_eq!(layers, vec![terrain(25), terrain(25) + BRIDGE_CM]);
}

#[test]
fn a_spawn_above_the_ground_stands_on_it() {
    // Point 0's slot is 200 cm above its terrain (the slot Z is a marker; the official spawner
    // traces down to the surface, Q4-1).
    let w = on_ground(vec![point(0, MONSTER, 1, 0.0)], beast());
    let npc = w.the_npc();
    let at = w.npc(npc).unit.position;
    assert_eq!(at.truncate(), position(0).truncate());
    assert_eq!(at.z, standing(at));
    assert_eq!(at.z, -1500.0 + 90.0);
    assert_ne!(
        at.z,
        position(0).z,
        "vacuum guard: the slot is not on the ground"
    );
    // Its home, where it walks back to, is the floored spot.
    assert_eq!(w.npc(npc).memory.home, at);
}

#[test]
fn a_spawn_under_every_layer_takes_the_nearest_one() {
    let slot = Vec3::new(position(0).x, position(0).y, -5000.0);
    let w = on_ground(vec![point_0_at(slot, 0.0)], beast());
    let at = w.npc(w.the_npc()).unit.position;
    assert_eq!(at.z, -1500.0 + HALF_HEIGHT_CM);
}

#[test]
fn a_body_without_a_template_capsule_has_its_location_on_the_surface() {
    let w = World::spawned(
        content(vec![point(0, MONSTER, 1, 0.0)], vec![(MONSTER, beast())]).ground(ground()),
    );
    let at = w.npc(w.the_npc()).unit.position;
    assert_eq!(at.z, terrain_under(at));
}

#[test]
fn a_spawn_near_a_bridge_takes_the_layer_it_stands_on_or_steps_onto() {
    let over = east(position(0), 1100.0);
    let bridge = terrain(25) + BRIDGE_CM;
    #[allow(clippy::cast_precision_loss, reason = "whole cm")]
    let (bridge_z, terrain_z) = (bridge as f32, terrain(25) as f32);
    // On the bridge, and one step under it: the bridge.
    for slot_z in [bridge_z, bridge_z - 35.0, bridge_z + 400.0] {
        let w = on_ground(vec![point_0_at(over.with_z(slot_z), 0.0)], beast());
        assert_eq!(
            w.npc(w.the_npc()).unit.position.z,
            bridge_z + HALF_HEIGHT_CM,
            "slot {slot_z}"
        );
    }
    // More than one step under the bridge: the terrain.
    for slot_z in [bridge_z - 35.5, terrain_z + 100.0, terrain_z] {
        let w = on_ground(vec![point_0_at(over.with_z(slot_z), 0.0)], beast());
        assert_eq!(
            w.npc(w.the_npc()).unit.position.z,
            terrain_z + HALF_HEIGHT_CM,
            "slot {slot_z}"
        );
    }
}

#[test]
fn without_ground_data_a_spawn_keeps_its_height() {
    // No grid for the level.
    let w = World::spawned(content(
        vec![point(0, MONSTER, 1, 0.0)],
        vec![(MONSTER, beast())],
    ));
    assert_eq!(w.npc(w.the_npc()).unit.position, position(0));
    // A grid that does not reach the point.
    let far = Vec3::new(position(0).x - 10_000.0, position(0).y, -1300.0);
    let w = on_ground(vec![point_0_at(far, 0.0)], beast());
    // The slot's Z still marks the surface: the location is the half height above it, as on a grid.
    assert_eq!(
        w.npc(w.the_npc()).unit.position,
        far + Vec3::Z * HALF_HEIGHT_CM
    );
    // A grid of another level.
    let mut other = GroundGrids::new();
    other
        .insert("/Game/Maps/Other/L_Other", grid(), STEP_CM)
        .unwrap();
    let w = World::spawned(
        content(vec![point(0, MONSTER, 1, 0.0)], vec![(MONSTER, beast())]).ground(other),
    );
    assert_eq!(w.npc(w.the_npc()).unit.position, position(0));
}

/// The moving state and the settled state of `npc`'s s2c 0x02/0x02.
fn moving_and_settled(
    npc: &Npc,
) -> (
    ro_protocol::tcp::PositionSmoothsyncBroadcast,
    ro_protocol::tcp::PositionSmoothsyncBroadcast,
) {
    let parts = SyncParts {
        position: true,
        rotation: true,
        velocity: true,
        movement_mode: true,
        at_position_rest: false,
        at_rotation_rest: false,
    };
    let times = StateTimes {
        owner: 1.0,
        world: 1.0,
    };
    let settled = SyncParts {
        at_position_rest: true,
        at_rotation_rest: true,
        ..parts
    };
    (
        npc.position_broadcast(parts, times),
        npc.position_broadcast(settled, times),
    )
}

#[test]
fn a_chase_follows_the_slope_and_stays_under_a_bridge() {
    let mut w = on_ground(vec![point(0, MONSTER, 1, 0.0)], beast());
    let npc = w.the_npc();
    let start = w.npc(npc).unit.position;
    // The player stands on the bridge, 15 m east (a player's Z is its capsule's centre, above the
    // surface; it is never corrected).
    #[allow(clippy::cast_precision_loss, reason = "whole cm")]
    let on_bridge = (terrain(27) + BRIDGE_CM + 94) as f32;
    let player = w.add_player(1, east(start, 1500.0).with_z(on_bridge));
    w.strike(npc, player, 1);
    let mut heights = std::collections::BTreeSet::new();
    let mut steps = 0;
    let mut wire_checked = false;
    let mut reached = false;
    for _ in 0..200 {
        w.step();
        let body = w.npc(npc);
        let at = body.unit.position;
        assert_eq!(at.z, standing(at), "at {at}: the step left the terrain");
        heights.insert(at.z.to_bits());
        if body.unit.motion.velocity.is_some() {
            steps += 1;
            // A moving NPC is sent walking with a velocity, so the client's proxy floors it.
            let (moving, settled) = moving_and_settled(body);
            let state = &moving.smooth_sync_state;
            assert_eq!(state.movement_mode, Some(EMovementMode::MoveWalking));
            assert_eq!(state.position_z, Some(at.z));
            let velocity = (
                state.velocity_x_byte,
                state.velocity_y_byte,
                state.velocity_z_byte,
            );
            let rest = (
                settled.smooth_sync_state.velocity_x_byte,
                settled.smooth_sync_state.velocity_y_byte,
                settled.smooth_sync_state.velocity_z_byte,
            );
            assert_ne!(velocity, rest, "a moving state carries a velocity");
            wire_checked = true;
        }
        if matches!(body.ai, AiState::Attack { .. }) {
            reached = true;
            break;
        }
    }
    assert!(reached, "the chase reached its target");
    let end = w.npc(npc).unit.position;
    // Vacuum guards: it walked into the bridge's columns and up several cells.
    assert!(
        BRIDGE_COLUMNS.contains(&column(end.x)),
        "ends at column {}",
        column(end.x)
    );
    assert!(end.z > start.z);
    assert!(heights.len() >= 5, "{} heights", heights.len());
    assert!(steps >= 10, "{steps} moving steps");
    assert!(wire_checked);
}

#[test]
fn a_wander_follows_the_ground() {
    let wanderer = AiProfile {
        aggro: None,
        wander: ro_content::Wander {
            kind: EnumIdleType::RandomLocation,
            radius_cm: 800.0,
            delay: RawAiDelay(1.0),
        },
        ..beast()
    };
    let mut w = on_ground(vec![point(0, MONSTER, 1, 0.0)], wanderer);
    let npc = w.the_npc();
    let home = w.npc(npc).unit.position;
    w.add_player(1, east(home, 3000.0));
    let mut heights = std::collections::BTreeSet::new();
    let mut farthest = 0.0_f32;
    for _ in 0..400 {
        w.step();
        let at = w.npc(npc).unit.position;
        assert_eq!(at.z, standing(at), "at {at}");
        heights.insert(at.z.to_bits());
        farthest = farthest.max(horizontal(at, home));
    }
    // Vacuum guards: it wandered over several cells of different heights.
    assert!(farthest > 200.0, "farthest {farthest}");
    assert!(heights.len() >= 2, "{} heights", heights.len());
}

#[test]
fn the_walk_home_follows_the_ground_and_ends_on_the_floored_home() {
    let mut w = on_ground(vec![point(0, MONSTER, 1, 0.0)], beast());
    let npc = w.the_npc();
    let home = w.npc(npc).unit.position;
    let player = w.add_player(1, east(home, 1000.0));
    w.strike(npc, player, 1);
    assert!(w.run_until(secs(10), |w| matches!(
        w.npc(npc).ai,
        AiState::Attack { .. }
    )));
    let engaged_at = w.npc(npc).unit.position;
    assert!(
        horizontal(engaged_at, home) > 300.0,
        "vacuum guard: it left home"
    );
    // The player goes beyond the give-up distance: the body walks home.
    w.move_player(player, east(home, 9000.0));
    let mut walked_home = false;
    for _ in 0..600 {
        w.step();
        let body = w.npc(npc);
        let at = body.unit.position;
        assert_eq!(at.z, standing(at), "at {at}");
        if matches!(body.ai, AiState::Return { .. }) {
            walked_home = true;
        }
        if walked_home && matches!(body.ai, AiState::Idle { .. }) {
            break;
        }
    }
    assert!(walked_home, "the body gave up and walked home");
    assert!(matches!(w.npc(npc).ai, AiState::Idle { .. }));
    assert_eq!(w.npc(npc).unit.position, home);
}

#[test]
fn a_respawn_stands_on_the_ground_of_its_new_spot() {
    let mut w = on_ground(vec![point(0, MONSTER, 1, 900.0)], beast());
    let npc = w.the_npc();
    let mut spots = Vec::new();
    for _ in 0..3 {
        let at = w.npc(npc).unit.position;
        assert_eq!(at.z, standing(at), "at {at}");
        spots.push(at);
        w.instance.apply(&mut vec![Effect::Kill {
            unit: UnitRef::Npc(npc),
            killer: None,
        }]);
        assert!(!w.npc(npc).is_alive());
        assert!(w.run_until(secs(40), |w| w.npc(npc).is_alive()));
    }
    spots.push(w.npc(npc).unit.position);
    let last = spots[spots.len() - 1];
    assert_eq!(last.z, standing(last));
    // Vacuum guard: the radius drew spots in more than one column.
    let columns: std::collections::BTreeSet<i32> = spots.iter().map(|s| column(s.x)).collect();
    assert!(columns.len() >= 2, "{spots:?}");
}

#[test]
fn without_ground_data_a_chase_keeps_the_blended_height() {
    // The pre-Task-4b behaviour (M-6, registered): the height moves toward the target's.
    let mut w = World::spawned(content(
        vec![point(0, MONSTER, 1, 0.0)],
        vec![(MONSTER, beast())],
    ));
    let npc = w.the_npc();
    let start = w.npc(npc).unit.position;
    let player = w.add_player(1, east(start, 1500.0).with_z(start.z + 600.0));
    w.strike(npc, player, 1);
    assert!(w.run_until(secs(10), |w| matches!(
        w.npc(npc).ai,
        AiState::Attack { .. }
    )));
    assert!(w.npc(npc).unit.position.z > start.z);
}

/// The defect of fix round 1: the terrain rises more than one step (40 cm) per cell and a floor lies
/// far below, so "the highest layer within one step" is that floor. A walking body takes the layer
/// nearest to its feet and stays on the terrain, uphill (the chase) and downhill (the walk home).
#[test]
fn a_walk_over_a_deep_floor_stays_on_the_terrain() {
    let mut grids = GroundGrids::new();
    let deep = -19_632;
    grids
        .insert(common::DORION_LEVEL, grid_over(Some(deep)), STEP_CM)
        .unwrap();
    let mut w = World::spawned(
        content(vec![point(0, MONSTER, 1, 0.0)], vec![(MONSTER, beast())])
            .npc(template())
            .ground(grids),
    );
    let npc = w.the_npc();
    let home = w.npc(npc).unit.position;
    assert_eq!(home.z, standing(home));
    let player = w.add_player(1, east(home, 1500.0));
    w.strike(npc, player, 1);
    let mut columns = std::collections::BTreeSet::new();
    let (mut engaged, mut returned) = (false, false);
    for _ in 0..800 {
        w.step();
        let body = w.npc(npc);
        let at = body.unit.position;
        assert_eq!(at.z, standing(at), "at {at}: the body left the terrain");
        columns.insert(column(at.x));
        match body.ai {
            AiState::Attack { .. } if !engaged => {
                engaged = true;
                w.move_player(player, east(home, 9000.0));
            }
            AiState::Return { .. } => returned = true,
            AiState::Idle { .. } if returned => break,
            _ => {}
        }
    }
    assert!(engaged && returned, "vacuum guard: up the slope and back");
    assert!(columns.len() >= 5, "vacuum guard: {columns:?}");
    assert_eq!(w.npc(npc).unit.position, home);
}

/// The far floor of L_Dorion under the synthetic terrain.
const DEEP_FLOOR_CM: i32 = -19_632;

/// A world of one point of `count` bodies within `radius_cm` of `slot`, over the terrain with the
/// far floor under it.
fn over_the_deep_floor(slot: Vec3, count: u16, radius_cm: f32) -> World {
    let mut grids = GroundGrids::new();
    let deep = grid_over(Some(DEEP_FLOOR_CM));
    grids.insert(common::DORION_LEVEL, deep, STEP_CM).unwrap();
    World::spawned(
        content(
            vec![point_at(0, slot, MONSTER, count, radius_cm)],
            vec![(MONSTER, beast())],
        )
        .npc(template())
        .ground(grids),
    )
}

/// Fix round 2: a spot of the slot's radius takes the layer nearest to the slot's own ground. Uphill
/// the terrain is more than one step above the slot's Z, where the placement rule at the spot itself
/// would take the far floor. The bodies stay on the terrain at their spawn and at their respawn.
#[test]
fn a_spawn_and_a_respawn_in_a_radius_keep_the_slots_surface() {
    let slot = position(0).with_z(-1500.0);
    let mut w = over_the_deep_floor(slot, 40, 900.0);
    let keys = w.keys();
    assert_eq!(keys.len(), 40);
    for round in ["spawn", "respawn"] {
        let mut uphill = 0;
        for key in &keys {
            let at = w.npc(*key).unit.position;
            assert_eq!(at.z, standing(at), "{round} at {at}");
            if terrain_under(at) > slot.z + 35.0 {
                uphill += 1;
            }
        }
        assert!(uphill >= 5, "vacuum guard: {uphill} uphill at the {round}");
        let mut kills: Vec<Effect> = keys
            .iter()
            .map(|npc| Effect::Kill {
                unit: UnitRef::Npc(*npc),
                killer: None,
            })
            .collect();
        w.instance.apply(&mut kills);
        assert!(w.run_until(secs(40), |w| keys.iter().all(|k| w.npc(*k).is_alive())));
    }
}

/// A slot whose own point has no ground data: its Z is the height its spots are picked from, and a
/// spot without ground data stands at that height.
#[test]
fn a_slot_outside_the_grid_places_its_spots_from_its_own_z() {
    // 100 cm west of the grid, at the height of the first column's terrain.
    let slot = Vec3::new(
        -204_100.0,
        position(0).y,
        terrain_under(Vec3::X * -203_900.0),
    );
    let w = over_the_deep_floor(slot, 40, 900.0);
    let (mut inside, mut outside) = (0, 0);
    for key in w.keys() {
        let at = w.npc(key).unit.position;
        if column(at.x) < 0 {
            outside += 1;
            assert_eq!(at.z, slot.z + HALF_HEIGHT_CM, "at {at}");
        } else {
            inside += 1;
            assert_eq!(at.z, standing(at), "at {at}");
        }
    }
    assert!(
        inside >= 5 && outside >= 5,
        "vacuum guard: {inside} in, {outside} out"
    );
}

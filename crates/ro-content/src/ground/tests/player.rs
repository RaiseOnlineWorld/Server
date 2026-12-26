//! Where the server puts a player (K306, `docs/phase-4/ground-height.md` section 9): the three rules
//! on synthetic cells, then on the committed grid of `L_Dorion` of build 2026-12-17 (client 17.0.0),
//! the grids the server loads when it runs that build.

use glam::Vec3;

use super::*;

/// The level of the synthetic grids.
const LEVEL: &str = "/Game/Maps/Test/L_Test";
/// The step (`mergeDistance`) of every navmesh level of builds 2026-12-04 and 2026-12-17.
const STEP_CM: f64 = 35.0;
/// The half height the location keeps above its surface.
const HALF: f32 = PLAYER_HALF_HEIGHT_CM;

/// A row of three cells (x 0..600): terrain at 100 with a floor at 600, terrain at 140, no layer.
fn row_grids() -> GroundGrids {
    let spec = GridSpec::new(0.0, 0.0, 200.0, 3, 1).unwrap();
    let grid = LayeredGrid::from_cells(spec, &[vec![100, 600], vec![140], vec![]]).unwrap();
    let mut grids = GroundGrids::new();
    grids.insert(LEVEL, grid, STEP_CM).unwrap();
    grids
}

#[test]
fn the_player_half_height_is_the_observed_95_cm() {
    assert_eq!(PLAYER_HALF_HEIGHT_CM, 95.0);
}

#[test]
fn a_point_stands_its_half_height_above_the_layer_the_placement_rule_picks() {
    let grids = row_grids();
    // Above the floor: the floor; between the two: the terrain; within one step under the floor: the floor.
    for (z, surface) in [
        (900.0, 600.0),
        (300.0, 100.0),
        (570.0, 600.0),
        (50.0, 100.0),
    ] {
        let at = Vec3::new(100.0, 100.0, z);
        assert_eq!(
            grids.player_placed(Some(LEVEL), at),
            Some(Vec3::new(100.0, 100.0, surface + HALF)),
            "{z}"
        );
    }
}

#[test]
fn a_point_over_a_cell_without_a_layer_or_outside_the_grid_has_no_ground() {
    let grids = row_grids();
    for at in [
        Vec3::new(500.0, 100.0, 140.0),
        Vec3::new(-1.0, 100.0, 140.0),
        Vec3::new(100.0, 200.0, 140.0),
        Vec3::new(f32::NAN, 100.0, 140.0),
    ] {
        assert_eq!(grids.player_placed(Some(LEVEL), at), None, "{at}");
        assert_eq!(grids.player_landing(Some(LEVEL), at, 0.0, at), None, "{at}");
        assert_eq!(
            grids.player_stepped(Some(LEVEL), at, 140.0, 1000.0),
            None,
            "{at}"
        );
    }
}

#[test]
fn a_level_without_ground_data_keeps_every_position() {
    let grids = row_grids();
    let at = Vec3::new(500.0, 100.0, 777.0);
    let spot = Vec3::new(520.0, 90.0, 777.0);
    for level in [None, Some("/Game/Maps/Other/L_Other")] {
        assert_eq!(grids.player_placed(level, at), Some(at));
        assert_eq!(grids.player_landing(level, at, 50.0, spot), Some(spot));
        assert_eq!(grids.player_stepped(level, at, 0.0, 0.0), Some(at));
    }
}

#[test]
fn a_spot_lands_on_its_layer_nearest_to_the_points_own_ground() {
    let grids = row_grids();
    // The point stands on the terrain of cell 0 (100); the spot in cell 1 lands on its 140.
    let center = Vec3::new(100.0, 100.0, 300.0);
    let spot = Vec3::new(300.0, 120.0, 300.0);
    assert_eq!(
        grids.player_landing(Some(LEVEL), center, 200.0, spot),
        Some(Vec3::new(300.0, 120.0, 140.0 + HALF))
    );
    // The point on the floor (600): the spot's 140 is 460 cm away, within a radius of 460 ...
    let high = Vec3::new(100.0, 100.0, 700.0);
    assert_eq!(
        grids.player_landing(Some(LEVEL), high, 460.0, spot),
        Some(Vec3::new(300.0, 120.0, 140.0 + HALF))
    );
    // ... but not within 459: the spot is not in the point's sphere, so the point's own ground.
    assert_eq!(
        grids.player_landing(Some(LEVEL), high, 459.0, spot),
        Some(Vec3::new(100.0, 100.0, 600.0 + HALF))
    );
}

#[test]
fn a_spot_over_a_cell_without_a_layer_lands_on_the_points_own_ground() {
    let grids = row_grids();
    let center = Vec3::new(300.0, 100.0, 200.0);
    for spot in [
        Vec3::new(500.0, 100.0, 200.0),
        Vec3::new(700.0, 100.0, 200.0),
    ] {
        assert_eq!(
            grids.player_landing(Some(LEVEL), center, 400.0, spot),
            Some(Vec3::new(300.0, 100.0, 140.0 + HALF)),
            "{spot}"
        );
    }
}

#[test]
fn a_step_takes_the_layer_nearest_its_feet_within_its_reach() {
    let grids = row_grids();
    let at = Vec3::new(100.0, 100.0, 0.0);
    // Feet at 500: the floor (600) is nearer than the terrain (100).
    assert_eq!(
        grids.player_stepped(Some(LEVEL), at, 500.0, 100.0),
        Some(at.with_z(600.0 + HALF))
    );
    assert_eq!(
        grids.player_stepped(Some(LEVEL), at, 200.0, 100.0),
        Some(at.with_z(100.0 + HALF))
    );
    // Beyond the reach: refused, never a fall.
    assert_eq!(grids.player_stepped(Some(LEVEL), at, 200.0, 99.0), None);
}

// The committed grid of L_Dorion, build 2026-12-17 (client 17.0.0).

const BUILD_17: &str = "2026-12-17";
const DORION: &str = "/Game/Maps/Dorion/L_Dorion";
/// `LunaskarCastleTown1_0`, the Karus town point of L_Dorion (`PlayerTown_C`, unchanged in build
/// 2026-12-17), and its `RandomRadius`.
const KARUS_TOWN: Vec3 = Vec3::new(-103_610.45, -2891.3936, -56.871857);
const KARUS_RADIUS: f32 = 1880.2515;
/// The terrain the placement rule picks under the Karus point (read independently, section 9a).
const KARUS_GROUND: f32 = -289.0;
/// The deep floor under the Dorion map (section 9a).
const DEEP_FLOOR: f32 = -19_632.0;

fn zones_17() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../data/zones")
        .join(BUILD_17)
}

fn grids_17() -> GroundGrids {
    let (grids, report) =
        GroundGrids::load_dir(&zones_17(), &ClientBuild::new(BUILD_17).unwrap()).unwrap();
    assert!(report.refused.is_empty(), "{:#?}", report.refused);
    grids
}

/// The heights of the cell under `(x, y)`.
fn layers_17(grids: &GroundGrids, x: f32, y: f32) -> Vec<i32> {
    heights(
        grids
            .level(DORION)
            .unwrap()
            .grid()
            .layers_at(f64::from(x), f64::from(y)),
    )
    .unwrap()
}

/// The server runs build 2026-12-17 from `data/zones/2026-12-17`: its manifest names that build,
/// every grid loads, and the 2026-12-04 folder is refused for it.
#[test]
fn the_17_0_0_grids_load_for_build_2026_12_17_only() {
    let build = ClientBuild::new(BUILD_17).unwrap();
    let (grids, report) = GroundGrids::load_dir(&zones_17(), &build).unwrap();
    assert!(report.refused.is_empty(), "{:#?}", report.refused);
    assert!(
        report.loaded.len() >= 30,
        "vacuum guard: {}",
        report.loaded.len()
    );
    assert!(grids.level(DORION).is_some());
    let old = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/zones/2026-12-04");
    assert!(matches!(
        GroundGrids::load_dir(&old, &build),
        Err(ManifestError::Build { .. })
    ));
}

#[test]
fn the_karus_town_point_of_dorion_17_lands_on_its_terrain() {
    let grids = grids_17();
    assert_eq!(
        layers_17(&grids, KARUS_TOWN.x, KARUS_TOWN.y),
        vec![-19_632, -289]
    );
    assert_eq!(
        grids.player_placed(Some(DORION), KARUS_TOWN),
        Some(KARUS_TOWN.with_z(KARUS_GROUND + HALF))
    );
    // Spots on the terrain land on their own cell's layer nearest the point's ground.
    for (dx, dy, surface) in [
        (500.0, 0.0, -289.0),
        (0.0, 500.0, -276.0),
        (-1200.0, 800.0, -280.0),
    ] {
        let spot = KARUS_TOWN + Vec3::new(dx, dy, 0.0);
        assert_eq!(
            grids.player_landing(Some(DORION), KARUS_TOWN, KARUS_RADIUS, spot),
            Some(spot.with_z(surface + HALF)),
            "{spot}"
        );
    }
}

/// Two cells inside the Karus town's radius hold only the deep floor 193 m below the terrain: a
/// spot there lands on the point's own ground, never on the deep floor.
#[test]
fn a_dorion_17_spot_over_the_deep_floor_lands_on_the_town_points_ground() {
    let grids = grids_17();
    let spot = KARUS_TOWN + Vec3::new(-693.55, -808.6, 0.0);
    assert_eq!(layers_17(&grids, spot.x, spot.y), vec![-19_632]);
    assert_eq!(
        grids.player_landing(Some(DORION), KARUS_TOWN, KARUS_RADIUS, spot),
        Some(KARUS_TOWN.with_z(KARUS_GROUND + HALF))
    );
    // A dash onto it is refused rather than a 193 m fall.
    let feet = KARUS_GROUND;
    assert_eq!(grids.player_stepped(Some(DORION), spot, feet, 1000.0), None);
    assert_eq!(
        grids.player_stepped(Some(DORION), spot, feet, feet - DEEP_FLOOR),
        Some(spot.with_z(DEEP_FLOOR + HALF))
    );
}

/// Every spot of a 100 cm lattice over the Karus town's disc lands on a layer of its own cell (or,
/// for the deep-floor cells, on the point's ground), its half height above it, and never more than
/// the radius from the point's ground. The counts were read independently from the `.rozh` file
/// (section 9a): 1109 spots, 8 of them over the deep floor.
#[test]
fn every_spot_of_the_dorion_17_karus_town_lands_on_the_ground() {
    let grids = grids_17();
    let (mut spots, mut on_own_cell, mut at_point) = (0_u32, 0_u32, 0_u32);
    let step = 100.0_f64;
    let reach = f64::from(KARUS_RADIUS);
    // floor(1880.2515 / 100) lattice steps each way
    let k = 18_i32;
    assert!(f64::from(k) * step <= reach && f64::from(k + 1) * step > reach);
    for i in -k..=k {
        for j in -k..=k {
            let (dx, dy) = (f64::from(i) * step, f64::from(j) * step);
            if dx * dx + dy * dy > reach * reach {
                continue;
            }
            spots += 1;
            #[allow(clippy::cast_possible_truncation, reason = "a world coordinate")]
            let spot = Vec3::new(
                (f64::from(KARUS_TOWN.x) + dx) as f32,
                (f64::from(KARUS_TOWN.y) + dy) as f32,
                KARUS_TOWN.z,
            );
            let landed = grids
                .player_landing(Some(DORION), KARUS_TOWN, KARUS_RADIUS, spot)
                .unwrap();
            let surface = landed.z - HALF;
            assert!(
                (surface - KARUS_GROUND).abs() <= KARUS_RADIUS,
                "{spot}: {landed}"
            );
            if landed.truncate() == spot.truncate() {
                #[allow(clippy::cast_possible_truncation, reason = "whole cm")]
                let layer = surface as i32;
                assert!(
                    layers_17(&grids, spot.x, spot.y).contains(&layer),
                    "{spot}: {landed}"
                );
                on_own_cell += 1;
            } else {
                assert_eq!(landed, KARUS_TOWN.with_z(KARUS_GROUND + HALF), "{spot}");
                at_point += 1;
            }
        }
    }
    assert_eq!((spots, at_point), (1109, 8));
    assert_eq!(on_own_cell, 1101, "vacuum guard");
}

/// P9-311: a level that holds start points (town, revive or gate arrival points) and that a zone
/// loads, without a grid, is named with its points; a level with a grid, and one no zone loads, are
/// not.
#[test]
fn the_levels_players_land_in_without_ground_are_named() {
    use crate::{LevelSelection, Nation, StartPoint, ValueStatus, ZoneLevel, ZoneTable};
    const BARE: &str = "/Game/Maps/Test/L_Bare";
    const UNLOADED: &str = "/Game/Maps/Test/L_Unloaded";
    let level = |zone: i32, path: &str| ZoneLevel {
        zone_id: ro_util::ZoneId(zone),
        level_path: path.to_owned(),
        map_name: None,
        level_selection: LevelSelection::Only,
        is_default: true,
        landing_level_number: None,
        row_status: ValueStatus::Observed,
    };
    let point = |path: &str, name: &str| StartPoint {
        level_path: path.to_owned(),
        actor_name: name.to_owned(),
        location_cm: Vec3::ZERO,
        rotation_pitch_deg: 0.0,
        rotation_yaw_deg: 0.0,
        rotation_roll_deg: 0.0,
        town_nation: Nation::Karus,
        random_radius_cm: 100.0,
        nation: Nation::Karus,
        minimum_level: 1,
        maximum_level: 85,
        level_number: 0,
        gate_name: String::new(),
        player_level_cap: 0,
    };
    // Ordered by level path and actor name (`ZoneTable::new`).
    let zones = ZoneTable::new(
        Vec::new(),
        vec![level(1, LEVEL), level(2, BARE)],
        vec![
            point(BARE, "A"),
            point(BARE, "B"),
            point(LEVEL, "C"),
            point(UNLOADED, "D"),
        ],
    );
    assert_eq!(
        row_grids().player_levels_without_ground(&zones),
        [LevelWithoutGround {
            level: BARE.to_owned(),
            points: 2,
        }]
    );
    // Vacuum guard: without any grid both loaded levels with points are named.
    let none = GroundGrids::new().player_levels_without_ground(&zones);
    assert_eq!(
        none.iter().map(|l| l.level.as_str()).collect::<Vec<_>>(),
        [BARE, LEVEL]
    );
}

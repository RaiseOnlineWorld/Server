//! The committed grids of build 2026-12-04.

use super::*;

fn zones_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/zones/2026-12-04")
}

/// Every committed grid of build 2026-12-04 loads, and each one matches its manifest entry (size,
/// layers, cells with ground): 37 levels with a grid, 28 without (section 6a).
#[test]
fn the_committed_grids_load_and_match_their_manifest() {
    let (grids, report) = GroundGrids::load_dir(&zones_dir(), &build()).unwrap();
    assert!(report.refused.is_empty(), "{:#?}", report.refused);
    assert_eq!(report.loaded.len(), 37);
    assert_eq!(report.without_file.len(), 28);
    let text = std::fs::read_to_string(zones_dir().join("manifest.json")).unwrap();
    let manifest: serde_json::Value = serde_json::from_str(&text).unwrap();
    let mut checked = 0;
    for level in manifest["levels"].as_array().unwrap() {
        if level["file"].is_null() {
            continue;
        }
        let path = level["level"].as_str().unwrap();
        let ground = grids.level(path).unwrap();
        let grid = ground.grid();
        assert_eq!(
            u64::from(grid.spec().width()),
            level["width"].as_u64().unwrap(),
            "{path}"
        );
        assert_eq!(
            u64::from(grid.spec().height()),
            level["height"].as_u64().unwrap(),
            "{path}"
        );
        assert_eq!(
            grid.layer_total() as u64,
            level["layers"].as_u64().unwrap(),
            "{path}"
        );
        assert_eq!(
            grid.cells_with_ground(),
            level["cellsWithGround"].as_u64().unwrap(),
            "{path}"
        );
        assert_eq!(
            ground.merge_distance_cm(),
            level["mergeDistance"].as_f64().unwrap(),
            "{path}"
        );
        checked += 1;
    }
    assert_eq!(checked, 37);
}

/// The Dorion login point of the 2026-12-04 capture (`C:/riseonlinepoc/docs/spawn-position-fix.md`,
/// s2c 0x05 frame 47: the player at -104668.70, -3132.21, -197.79) lies over two layers, read
/// independently of this reader: a floor far below and the terrain at -292 cm.
#[test]
fn the_dorion_login_point_lies_over_its_terrain() {
    let (grids, _) = GroundGrids::load_dir(&zones_dir(), &build()).unwrap();
    let dorion = grids.level("/Game/Maps/Dorion/L_Dorion").unwrap();
    let layers: Vec<i32> = dorion
        .grid()
        .layers_at(-104_668.70, -3132.21)
        .unwrap()
        .iter()
        .collect();
    assert_eq!(layers, vec![-19_632, -292]);
    assert_eq!(dorion.ground_at(-104_668.70, -3132.21, -197.79), Some(-292));
}

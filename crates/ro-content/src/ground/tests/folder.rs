//! A folder with its manifest, and the decode fuzz (R-PROTO-7).

use super::*;

/// A manifest of `levels` (level path, file, merge distance) for `build`.
fn manifest(build: &str, levels: &[(&str, Option<&str>, f64)]) -> String {
    let levels: Vec<serde_json::Value> = levels
        .iter()
        .map(|(level, file, step)| {
            serde_json::json!({ "level": level, "file": file, "mergeDistance": step, "spanCm": 1 })
        })
        .collect();
    serde_json::json!({ "format": "rozh", "version": 1, "build": build, "tool": "ro-uexport", "levels": levels })
        .to_string()
}

fn write(dir: &Path, name: &str, bytes: &[u8]) {
    let path = dir.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

#[test]
fn a_folder_loads_every_good_grid_and_refuses_the_bad_ones() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("zones");
    let good = file(3, 2, &sample_cells());
    let mut damaged = good.clone();
    let last = damaged.len() - 1;
    damaged.truncate(last);
    write(&dir, "A/L_A.rozh", &good);
    write(&dir, "B/L_B.rozh", &damaged);
    // A good grid next to the folder: only the path check refuses it.
    write(root.path(), "outside.rozh", &good);
    write(
        &dir,
        "manifest.json",
        manifest(
            BUILD,
            &[
                ("/Game/Maps/A/L_A", Some("A/L_A.rozh"), 35.0),
                ("/Game/Maps/B/L_B", Some("B/L_B.rozh"), 35.0),
                ("/Game/Maps/C/L_C", Some("C/L_C.rozh"), 35.0),
                ("/Game/Maps/D/L_D", Some("../outside.rozh"), 35.0),
                ("/Game/Maps/E/L_E", Some("A/L_A.rozh"), -1.0),
                ("/Game/Maps/Start", None, 0.0),
            ],
        )
        .as_bytes(),
    );
    let (grids, report) = GroundGrids::load_dir(&dir, &build()).unwrap();
    assert_eq!(report.loaded, vec!["/Game/Maps/A/L_A".to_owned()]);
    assert_eq!(report.without_file, vec!["/Game/Maps/Start".to_owned()]);
    let refused: Vec<&str> = report.refused.iter().map(|r| r.level.as_str()).collect();
    assert_eq!(
        refused,
        [
            "/Game/Maps/B/L_B",
            "/Game/Maps/C/L_C",
            "/Game/Maps/D/L_D",
            "/Game/Maps/E/L_E"
        ]
    );
    assert_eq!(grids.len(), 1);
    let (x, y) = centre(1, 0);
    assert_eq!(grids.ground_at("/Game/Maps/A/L_A", x, y, 0.0), Some(120));
    // A refused level has no ground data.
    assert_eq!(grids.ground_at("/Game/Maps/B/L_B", x, y, 0.0), None);
}

#[test]
fn a_manifest_of_another_build_or_format_loads_nothing() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "manifest.json",
        manifest("2026-11-01", &[]).as_bytes(),
    );
    assert!(matches!(
        GroundGrids::load_dir(dir.path(), &build()),
        Err(ManifestError::Build { .. })
    ));
    let other = manifest(BUILD, &[]).replace("\"rozh\"", "\"npy\"");
    write(dir.path(), "manifest.json", other.as_bytes());
    assert!(matches!(
        GroundGrids::load_dir(dir.path(), &build()),
        Err(ManifestError::Format { .. })
    ));
    write(dir.path(), "manifest.json", b"{");
    assert!(matches!(
        GroundGrids::load_dir(dir.path(), &build()),
        Err(ManifestError::Json { .. })
    ));
    let missing = dir.path().join("nothing");
    assert!(matches!(
        GroundGrids::load_dir(&missing, &build()),
        Err(ManifestError::Read { .. })
    ));
}

proptest! {
    /// Decode fuzz (R-PROTO-7): any byte changed, any truncation, any appended bytes of a valid
    /// file is read without a panic; whatever is refused gives no ground data in a folder.
    #[test]
    fn a_damaged_file_never_panics_and_a_refused_one_gives_no_data(
        at in any::<prop::sample::Index>(),
        flip in 1_u8..=255,
        cut in any::<prop::sample::Index>(),
        tail in proptest::collection::vec(any::<u8>(), 0..8),
    ) {
        let good = file(3, 2, &sample_cells());
        let mut flipped = good.clone();
        let index = at.index(flipped.len());
        flipped[index] ^= flip;
        let _ = decode(&flipped);
        let cut_len = cut.index(good.len());
        prop_assert!(decode(&good[..cut_len]).is_err());
        let mut longer = good.clone();
        longer.extend_from_slice(&tail);
        prop_assert_eq!(decode(&longer).is_ok(), tail.is_empty());

        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "L.rozh", &flipped);
        write(
            dir.path(),
            "manifest.json",
            manifest(BUILD, &[("/Game/Maps/L", Some("L.rozh"), 35.0)]).as_bytes(),
        );
        let (grids, report) = GroundGrids::load_dir(dir.path(), &build()).unwrap();
        match decode(&flipped) {
            Ok(_) => prop_assert_eq!(report.loaded.len(), 1),
            Err(_) => {
                prop_assert_eq!(report.refused.len(), 1);
                prop_assert!(grids.is_empty());
                let (x, y) = centre(1, 0);
                prop_assert_eq!(grids.ground_at("/Game/Maps/L", x, y, 0.0), None);
            }
        }
    }

    /// Random grids round-trip cell by cell through the file.
    #[test]
    fn random_grids_read_back(
        width in 1_u32..30,
        height in 1_u32..30,
        seed in any::<u64>(),
    ) {
        let mut state = seed | 1;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let cells: Vec<Vec<i32>> = (0..width * height)
            .map(|_| {
                let n = next() % 4;
                let mut h = i32::try_from(next() % 2000).unwrap() - 1000;
                (0..n).map(|_| { h += 36 + i32::try_from(next() % 500).unwrap(); h }).collect()
            })
            .collect();
        let grid = decode(&file_at(1000.0, -3000.0, width, height, &cells)).unwrap();
        for gy in 0..height {
            for gx in 0..width {
                let got: Vec<i32> = grid.cell_layers(gx as usize, gy as usize).iter().collect();
                prop_assert_eq!(&got, &cells[(gy * width + gx) as usize]);
            }
        }
    }
}

//! A folder with its manifest.

use super::*;

const BUILD: &str = "2026-12-04";

fn build() -> ClientBuild {
    ClientBuild::new(BUILD).unwrap()
}

fn write(dir: &Path, name: &str, bytes: &[u8]) {
    let path = dir.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

/// A manifest of `levels` (level path and file) for `build`.
fn manifest(build: &str, levels: &[(&str, Option<&str>)]) -> String {
    let levels: Vec<serde_json::Value> = levels
        .iter()
        .map(|(level, file)| match file {
            Some(file) => serde_json::json!({ "level": level, "file": file, "polygons": 2 }),
            None => serde_json::json!({ "level": level, "file": null, "reason": "no navmesh" }),
        })
        .collect();
    serde_json::json!({ "format": "ronm", "version": 1, "build": build, "levels": levels })
        .to_string()
}

#[test]
fn a_folder_loads_every_good_mesh_and_names_the_bad_ones() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("navmesh");
    let good = file(&pair().parts());
    let mut damaged = good.clone();
    damaged[HEADER_LEN] ^= 1;
    write(&dir, "A/L_A.ronm", &good);
    write(&dir, "B/L_B.ronm", &damaged);
    write(&dir, "F/L_F.ronm", &good);
    // A good mesh next to the folder: only the path check refuses it.
    write(root.path(), "outside.ronm", &good);
    let text = manifest(
        BUILD,
        &[
            ("/Game/Maps/A/L_A", Some("A/L_A.ronm")),
            ("/Game/Maps/B/L_B", Some("B/L_B.ronm")),
            ("/Game/Maps/C/L_C", Some("C/L_C.ronm")),
            ("/Game/Maps/D/L_D", Some("../outside.ronm")),
            ("/Game/Maps/JailIsland/L_JailIsland", None),
            ("/Game/Maps/F/L_F", Some("F/L_F.ronm")),
        ],
    );
    write(&dir, "manifest.json", text.as_bytes());

    let wanted = |level: &str| level != "/Game/Maps/F/L_F";
    let (meshes, report) = NavMeshes::load_dir(&dir, &build(), wanted).unwrap();
    assert_eq!(report.loaded, ["/Game/Maps/A/L_A"]);
    assert_eq!(report.skipped, ["/Game/Maps/F/L_F"]);
    assert_eq!(
        report.without_mesh,
        [NavLevelWithoutMesh {
            level: "/Game/Maps/JailIsland/L_JailIsland".to_owned(),
            reason: "no navmesh".to_owned(),
        }]
    );
    let refused: Vec<(&str, &str)> = report
        .refused
        .iter()
        .map(|r| (r.level.as_str(), r.reason.split(':').next().unwrap()))
        .collect();
    assert_eq!(
        refused,
        [
            ("/Game/Maps/B/L_B", "B/L_B.ronm"),
            ("/Game/Maps/C/L_C", "C/L_C.ronm"),
            ("/Game/Maps/D/L_D", "../outside.ronm"),
        ]
    );
    assert!(
        report.refused[0].reason.contains("checksum"),
        "{}",
        report.refused[0].reason
    );
    assert_eq!(meshes.len(), 1);
    let mesh = meshes.level("/Game/Maps/A/L_A").unwrap();
    assert_eq!(mesh.polygon_count(), 2);
    assert_eq!(report.memory_bytes, mesh.memory_bytes());
    // A refused level has no navmesh.
    assert!(meshes.level("/Game/Maps/B/L_B").is_none());
}

#[test]
fn a_manifest_of_another_build_or_format_loads_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let load = || NavMeshes::load_dir(dir.path(), &build(), |_| true);
    assert!(matches!(load(), Err(NavManifestError::Read { .. })));
    write(dir.path(), "manifest.json", b"{");
    assert!(matches!(load(), Err(NavManifestError::Json { .. })));
    write(
        dir.path(),
        "manifest.json",
        manifest("2026-11-01", &[]).as_bytes(),
    );
    assert!(matches!(load(), Err(NavManifestError::Build { .. })));
    let other = manifest(BUILD, &[]).replace("\"ronm\"", "\"rozh\"");
    write(dir.path(), "manifest.json", other.as_bytes());
    assert!(matches!(load(), Err(NavManifestError::Format { .. })));
    let good = manifest(BUILD, &[]);
    write(dir.path(), "manifest.json", good.as_bytes());
    assert!(load().unwrap().0.is_empty(), "vacuum guard");
}

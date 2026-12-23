//! The path guard: captures and session keys never enter a snapshot.

use super::*;

#[test]
fn snapshot_refuses_captures_paths() {
    for path in [
        "captures/session-keys-20261206.md",
        "captures/x.jsonl",
        "C:/riseonlinepoc/captures/x.jsonl",
        r"C:\riseonlinepoc\captures\x.jsonl",
        r"data\CAPTURES/x.jsonl",
        "Captures-old/x.jsonl",
        "data/../captures/x.jsonl",
        "captures/../captures/x.jsonl",
        "data/session-keys-20261206.md",
        "data/My-SESSION-KEYS.jsonl",
        "data/session-keys/x.jsonl",
        // the brief: every path that contains `captures`
        "data/captures.jsonl",
        "data/recaptures/x.jsonl",
        "data/old_CAPTURES_2026.json",
    ] {
        assert!(
            matches!(
                snapshot_file_allowed(Path::new(path)),
                Err(SnapshotError::Forbidden { .. })
            ),
            "{path}"
        );
    }
    for path in [
        "data/worldmap/worldmap-pois.jsonl",
        "dump_ram_LEVEL_UP.jsonl",
        "data/capture.jsonl",
    ] {
        snapshot_file_allowed(Path::new(path)).unwrap_or_else(|e| panic!("{path}: {e}"));
    }
}

#[test]
fn snapshot_refuses_the_captures_directory_itself() {
    let dir = tempfile::tempdir().unwrap();
    let captures = dir.path().join("Captures");
    fs::create_dir(&captures).unwrap();
    assert!(snapshot_file_allowed(&captures).is_err());
}

#[cfg(windows)]
fn link_directory(link: &Path, target: &Path) {
    // A junction needs no privilege, unlike a symbolic link.
    let status = std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .stdout(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(status.success());
}

#[cfg(unix)]
fn link_directory(link: &Path, target: &Path) {
    std::os::unix::fs::symlink(target, link).unwrap();
}

#[test]
fn snapshot_refuses_links_that_lead_into_captures() {
    let pipeline = Pipeline::new();
    let captures = pipeline.root().join("captures");
    fs::create_dir(&captures).unwrap();
    fs::write(captures.join("pak_quest_assets.jsonl"), "{}\n").unwrap();
    let link = pipeline.root().join("data").join("quests");
    fs::remove_dir_all(&link).unwrap();
    link_directory(&link, &captures);
    // the link itself looks innocent
    assert!(link.join("pak_quest_assets.jsonl").is_file());
    assert!(matches!(
        snapshot_file_allowed(&link.join("pak_quest_assets.jsonl")),
        Err(SnapshotError::Forbidden { .. })
    ));
    assert!(matches!(
        pipeline.take(),
        Err(SnapshotError::Forbidden { .. })
    ));
    assert!(pipeline.builds_entries().is_empty());
}

#[test]
fn snapshot_refuses_links_that_leave_the_source_root() {
    let pipeline = Pipeline::new();
    let outside = pipeline.dir.path().join("elsewhere");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("pak_quest_assets.jsonl"), "{}\n").unwrap();
    let link = pipeline.root().join("data").join("quests");
    fs::remove_dir_all(&link).unwrap();
    link_directory(&link, &outside);
    assert!(matches!(
        pipeline.take(),
        Err(SnapshotError::Forbidden { .. })
    ));
}

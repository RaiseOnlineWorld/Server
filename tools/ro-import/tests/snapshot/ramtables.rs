//! The `ramtables` origin: which dump is taken, and what stops the snapshot.

use super::*;

#[test]
fn ramtables_files_come_from_the_first_dump_by_name_and_only_the_listed_tables() {
    let pipeline = Pipeline::new();
    // not on the list: another table, the page cache, the inventory
    pipeline.write_dump(DUMPS[0], "TB_SHARED_SETTINGS.jsonl", "{}\n");
    pipeline.write_dump(DUMPS[0], "pages/ITEMBASE.jsonl", "{}\n");
    pipeline.write_dump(DUMPS[0], "pages/ITEMEXT_15.unmatched.jsonl", "{}\n");
    let summary = pipeline.take().unwrap();
    assert!(
        summary.matched.contains(&("ITEMEXT_*.jsonl", 2)),
        "{:?}",
        summary.matched
    );
    let manifest = pipeline.manifest();
    let ram: Vec<&str> = manifest
        .files
        .iter()
        .filter(|f| f.origin == RAMTABLES_ORIGIN)
        .map(|f| f.path.as_str())
        .collect();
    let mut expected: Vec<String> = RAM_LISTED.iter().map(|f| format!("dump_ram_{f}")).collect();
    expected.push(SCHEMA.1.to_owned());
    expected.sort();
    assert_eq!(ram, expected);
    assert_eq!(manifest.source_root[RAMTABLES_ORIGIN], DUMPS[0]);
    assert_eq!(
        manifest.generated_by,
        "ro-import snapshot --from gamedb=<gamedb> --from ramtables=<ramtables> --from uexport=<uexport> --build 2026-12-04"
    );
}

#[test]
fn a_dump_directory_can_be_given_directly() {
    let pipeline = Pipeline::new();
    let mut options = pipeline.options(false);
    let dump = pipeline.ram_root().join(DUMPS[1]);
    options.roots.insert(RAMTABLES_ORIGIN.to_owned(), dump);
    // the other dump is not looked at
    pipeline.write_dump(DUMPS[0], "ITEMBASE.jsonl", "{\"Num\":9}\n");
    take_snapshot(&options, &ManualClock::new(NOW_MILLIS)).unwrap();
    assert_eq!(pipeline.manifest().source_root[RAMTABLES_ORIGIN], DUMPS[1]);
}

#[test]
fn dumps_that_differ_in_a_listed_file_stop_the_snapshot() {
    let pipeline = Pipeline::new();
    pipeline.write_dump(DUMPS[1], "ITEMEXT_10.jsonl", "{\"Num\":1}\n");
    match pipeline.take() {
        Err(SnapshotError::DumpsDiffer { file, dump }) => {
            assert_eq!(
                (file.as_str(), dump.as_str()),
                ("ITEMEXT_10.jsonl", DUMPS[1])
            );
        }
        other => panic!("{other:?}"),
    }
    assert!(pipeline.builds_entries().is_empty());

    let pipeline = Pipeline::new();
    fs::remove_file(pipeline.ram_root().join(DUMPS[1]).join("MAGIC.jsonl")).unwrap();
    assert!(matches!(
        pipeline.take(),
        Err(SnapshotError::DumpsDiffer { file, .. }) if file == "MAGIC.jsonl"
    ));

    // a table that is not on the list may differ
    let pipeline = Pipeline::new();
    pipeline.write_dump(DUMPS[1], "TB_SHARED_SETTINGS.jsonl", "{}\n");
    pipeline.take().unwrap();
}

#[test]
fn a_dump_of_another_build_or_no_dump_stops_the_snapshot() {
    let pipeline = Pipeline::new();
    pipeline.write_dump(DUMPS[0], "inventory.json", "{\"build\": \"2026-11-01\"}");
    assert!(matches!(
        pipeline.take(),
        Err(SnapshotError::DumpBuild { found, .. }) if found == "2026-11-01"
    ));

    let pipeline = Pipeline::new();
    pipeline.write_dump(DUMPS[1], "inventory.json", "not json");
    assert!(matches!(
        pipeline.take(),
        Err(SnapshotError::DumpBuild { .. })
    ));

    let pipeline = Pipeline::new();
    for dump in DUMPS {
        fs::remove_file(pipeline.ram_root().join(dump).join("inventory.json")).unwrap();
    }
    assert!(matches!(pipeline.take(), Err(SnapshotError::NoDump(_))));
}

#[test]
fn a_ramtables_table_whose_check_failed_stops_the_snapshot() {
    // `ITEMEXT_*.jsonl` would match it; an exact name would only be missing
    for file in [
        "ITEMEXT_7.check_failed.jsonl",
        "MAGIC_TYPE5.check_failed.jsonl",
    ] {
        let pipeline = Pipeline::new();
        if file.starts_with("MAGIC") {
            for dump in DUMPS {
                fs::remove_file(pipeline.ram_root().join(dump).join("MAGIC_TYPE5.jsonl")).unwrap();
            }
        }
        pipeline.write_dump(DUMPS[0], file, "{}\n");
        assert!(
            matches!(pipeline.take(), Err(SnapshotError::CheckFailed(name)) if name == file),
            "{file}"
        );
    }
    let pipeline = Pipeline::new();
    pipeline.write_dump(DUMPS[0], "ITEMEXT_7.unmatched.jsonl", "{}\n");
    assert!(matches!(pipeline.take(), Err(SnapshotError::NotATable(_))));
}

#[test]
fn the_uexport_origin_needs_its_own_root() {
    let pipeline = Pipeline::new();
    let mut options = pipeline.options(false);
    options.roots.remove(UEXPORT_ORIGIN);
    assert!(matches!(
        take_snapshot(&options, &ManualClock::new(NOW_MILLIS)),
        Err(SnapshotError::MissingRoot(name)) if name == UEXPORT_ORIGIN
    ));
}

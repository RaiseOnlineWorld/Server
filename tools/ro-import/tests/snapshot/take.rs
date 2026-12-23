//! Taking a snapshot: the listed files, the manifest, credentials, replacing.

use super::*;

#[test]
fn snapshot_copies_the_listed_files_byte_for_byte_and_describes_them() {
    let pipeline = Pipeline::new();
    for dump in DUMPS {
        pipeline.write_dump(dump, "ITEMEXT_42.jsonl", "");
        let no_line_end = "{\"a\":1}\n{\"a\":2}\n{\"a\":3}\n{\"a\":4}";
        pipeline.write_dump(dump, "ITEMEXT_5.jsonl", no_line_end);
    }
    // not on the list
    pipeline.write("ro-uexport-report.json", "{}");
    pipeline.write("data/other.jsonl", "{}");

    let summary = pipeline.take().unwrap();
    assert_eq!(summary.dir, pipeline.target());
    assert!(summary.matched.contains(&("ITEMEXT_*.jsonl", 4)));
    assert_eq!(
        summary.matched.len(),
        EXPORTED.len() + RAM_LISTED_ENTRIES + GAMEDB_LISTED.len()
    );
    assert!(summary.findings.is_empty() && !summary.manifest_kept);
    // K265: the table both origins hold was compared (another row order, equal)
    assert_eq!(summary.cross_checked, [(GAMEDB_SHARED.to_owned(), 3)]);

    let manifest = pipeline.manifest();
    assert_eq!(manifest.client_build, build("2026-12-04"));
    assert_eq!(manifest.created_at, "2026-12-07T00:00:00Z");
    assert_eq!(
        manifest.source_root,
        BTreeMap::from([
            (GAMEDB_ORIGIN.to_owned(), "game-db".to_owned()),
            (RAMTABLES_ORIGIN.to_owned(), DUMPS[0].to_owned()),
            (UEXPORT_ORIGIN.to_owned(), "pipeline".to_owned()),
        ])
    );
    let of = |origin: &str| manifest.files.iter().filter(|f| f.origin == origin).count();
    assert_eq!(of(UEXPORT_ORIGIN), EXPORTED.len());
    // the tables, the two written above and the schema
    assert_eq!(of(RAMTABLES_ORIGIN), RAM_LISTED.len() + 2 + 1);
    assert_eq!(
        manifest.files.len(),
        EXPORTED.len() + RAM_LISTED.len() + 2 + 1 + GAMEDB_LISTED.len()
    );
    for file in GAMEDB_LISTED {
        let target = format!("game_db_{file}");
        let entry = manifest.files.iter().find(|f| f.path == target).unwrap();
        assert_eq!(
            (entry.origin.as_str(), entry.rows),
            (GAMEDB_ORIGIN, Some(2))
        );
        let original = fs::read(pipeline.game_db_root().join(file)).unwrap();
        assert_eq!(fs::read(pipeline.target().join(&target)).unwrap(), original);
    }
    assert!(manifest.files.is_sorted_by(|a, b| a.path < b.path));
    for path in EXPORTED {
        let original = fs::read(pipeline.root().join(path)).unwrap();
        assert_eq!(fs::read(pipeline.target().join(path)).unwrap(), original);
        let entry = manifest.files.iter().find(|f| f.path == path).unwrap();
        assert_eq!(entry.sha256, sha256(&original));
        let rows = path.ends_with(".jsonl").then_some(2);
        assert_eq!(entry.rows, rows, "{path}");
    }
    for file in RAM_LISTED {
        let target = format!("dump_ram_{file}");
        let entry = manifest.files.iter().find(|f| f.path == target).unwrap();
        assert_eq!(
            (entry.origin.as_str(), entry.rows),
            (RAMTABLES_ORIGIN, Some(3))
        );
        let original = fs::read(pipeline.ram_root().join(DUMPS[0]).join(file)).unwrap();
        assert_eq!(fs::read(pipeline.target().join(&target)).unwrap(), original);
    }
    let rows = |path: &str| manifest.files.iter().find(|f| f.path == path).unwrap().rows;
    assert_eq!(rows("dump_ram_ITEMEXT_42.jsonl"), Some(0));
    assert_eq!(rows("dump_ram_ITEMEXT_5.jsonl"), Some(4));
    assert_eq!(rows(SCHEMA.1), None);
    assert_eq!(pipeline.builds_entries(), ["2026-12-04"]);
    Snapshot::open(&pipeline.target(), &build("2026-12-04")).unwrap();
}

#[test]
fn a_missing_listed_file_stops_the_snapshot() {
    for path in EXPORTED {
        let pipeline = Pipeline::new();
        fs::remove_file(pipeline.root().join(path)).unwrap();
        assert!(
            matches!(pipeline.take(), Err(SnapshotError::NoMatch(_))),
            "{path}"
        );
        assert!(pipeline.builds_entries().is_empty());
    }
}

#[test]
fn every_origin_of_the_list_needs_a_root_and_no_other_is_accepted() {
    let pipeline = Pipeline::new();
    let mut options = pipeline.options(false);
    options.roots.insert("typo".to_owned(), pipeline.root());
    let clock = ManualClock::new(NOW_MILLIS);
    assert!(matches!(
        take_snapshot(&options, &clock),
        Err(SnapshotError::UnknownOrigin(name)) if name == "typo"
    ));
    options.roots.clear();
    assert!(matches!(
        take_snapshot(&options, &clock),
        Err(SnapshotError::MissingRoot(name)) if name == UEXPORT_ORIGIN
    ));
}

#[test]
fn a_blank_line_stops_the_snapshot() {
    let pipeline = Pipeline::new();
    pipeline.write(EXPORTED[0], "{}\r\n\r\n{}\r\n");
    assert!(matches!(
        pipeline.take(),
        Err(SnapshotError::BlankLine { line: 2, .. })
    ));
}

#[test]
fn credentials_stop_the_snapshot_and_are_never_shown() {
    for (content, kind, count) in [
        ("{\"t\":\"eyJhbGciOi.eyJzdWIi.abc\"}\n", FindingKind::Jwt, 2),
        (
            "{\"Session_Key\":\"f00dcafe\"}\n{\"session-key\":\"f00dcafe\"}\n{\"sessionkey\":1}\n",
            FindingKind::SessionKey,
            3,
        ),
    ] {
        let pipeline = Pipeline::new();
        pipeline.write(EXPORTED[4], content);
        let error = pipeline.take().unwrap_err();
        let text = format!("{error} {error:?}");
        let SnapshotError::Credentials(findings) = error else {
            panic!("{error:?}");
        };
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].file, EXPORTED[4]);
        assert_eq!((findings[0].kind, findings[0].count), (kind, count));
        assert!(
            !text.contains("f00dcafe") && !text.contains("eyJ"),
            "{text}"
        );
        assert!(pipeline.builds_entries().is_empty());
    }
}

#[test]
fn email_addresses_are_counted_but_do_not_stop_the_snapshot() {
    let pipeline = Pipeline::new();
    pipeline.write(
        EXPORTED[0],
        "{\"m\":\"write to first.last@example.com or b@c.org\"}\n{\"m\":\"@nobody, a@b, 5 @ 3.5\"}\n",
    );
    let summary = pipeline.take().unwrap();
    assert_eq!(summary.findings.len(), 1);
    assert_eq!(
        (summary.findings[0].kind, summary.findings[0].count),
        (FindingKind::Email, 2)
    );
    assert!(!summary.findings[0].to_string().contains("example"));
}

#[test]
fn an_existing_snapshot_is_only_replaced_with_the_flag() {
    let pipeline = Pipeline::new();
    pipeline.take().unwrap();
    pipeline.write(EXPORTED[0], "{\"a\":9}\n");
    assert!(matches!(
        pipeline.take(),
        Err(SnapshotError::AlreadyExists(_))
    ));
    let file = pipeline.target().join(EXPORTED[0]);
    assert_ne!(fs::read_to_string(&file).unwrap(), "{\"a\":9}\n");

    // a file of the old snapshot that is no longer produced disappears
    fs::write(pipeline.target().join("live_ram_OLD.jsonl"), "{}\n").unwrap();
    take_snapshot(&pipeline.options(true), &ManualClock::new(NOW_MILLIS)).unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), "{\"a\":9}\n");
    assert!(!pipeline.target().join("live_ram_OLD.jsonl").exists());
    assert_eq!(pipeline.builds_entries(), ["2026-12-04"]);
    Snapshot::open(&pipeline.target(), &build("2026-12-04")).unwrap();
}

#[test]
fn a_fresh_clone_is_filled_only_with_the_files_of_its_manifest() {
    let pipeline = Pipeline::new();
    pipeline.take().unwrap();
    let manifest_file = pipeline.target().join("manifest.toml");
    let committed = fs::read_to_string(&manifest_file).unwrap() + "# a comment\n";
    let clone_again = || {
        fs::remove_dir_all(pipeline.target()).unwrap();
        fs::create_dir(pipeline.target()).unwrap();
        fs::write(&manifest_file, &committed).unwrap();
    };

    clone_again();
    let later = ManualClock::new(NOW_MILLIS + 1_000);
    let summary = take_snapshot(&pipeline.options(false), &later).unwrap();
    assert!(summary.manifest_kept);
    assert_eq!(fs::read_to_string(&manifest_file).unwrap(), committed);
    Snapshot::open(&pipeline.target(), &build("2026-12-04")).unwrap();

    clone_again();
    pipeline.write(EXPORTED[0], "{\"a\":9}\n");
    for dump in DUMPS {
        pipeline.write_dump(dump, "ITEMEXT_44.jsonl", "{}\n");
    }
    match take_snapshot(&pipeline.options(false), &later) {
        Err(SnapshotError::DiffersFromManifest(differences)) => {
            let text = differences.join("\n");
            assert_eq!(differences.len(), 2, "{text}");
            assert!(text.contains("dump_ram_ITEMEXT_44.jsonl") && text.contains(EXPORTED[0]));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(fs::read_to_string(&manifest_file).unwrap(), committed);
    let summary = take_snapshot(&pipeline.options(true), &later).unwrap();
    assert!(!summary.manifest_kept);
    assert_eq!(pipeline.manifest().created_at, "2026-12-07T00:00:01Z");
}

/// K265: the database file and the RAM dump are two readings of the same tables; a difference stops the
/// snapshot before anything is copied.
#[test]
fn a_gamedb_table_that_differs_from_the_ram_dump_stops_the_snapshot() {
    let pipeline = Pipeline::new();
    pipeline.write_game_db(
        &format!("{GAMEDB_SHARED}.jsonl"),
        "{\"Num\":3}\n{\"Num\":2}\n{\"Num\":4}\n",
    );
    assert!(matches!(
        pipeline.take(),
        Err(SnapshotError::OriginsDiffer { table, .. }) if table == GAMEDB_SHARED
    ));
    assert!(pipeline.builds_entries().is_empty());
}

#[test]
fn the_gamedb_origin_needs_its_own_root_of_the_build() {
    let pipeline = Pipeline::new();
    let mut options = pipeline.options(false);
    options.roots.remove(GAMEDB_ORIGIN);
    let clock = ManualClock::new(NOW_MILLIS);
    assert!(matches!(
        take_snapshot(&options, &clock),
        Err(SnapshotError::MissingRoot(name)) if name == GAMEDB_ORIGIN
    ));
    // the RAM dump's directory given as the gamedb root
    options
        .roots
        .insert(GAMEDB_ORIGIN.to_owned(), pipeline.ram_root().join(DUMPS[0]));
    assert!(matches!(
        take_snapshot(&options, &clock),
        Err(SnapshotError::GameDbExport { .. })
    ));
    assert!(pipeline.builds_entries().is_empty());
}

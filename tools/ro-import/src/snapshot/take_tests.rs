//! Unit tests of taking a snapshot: interruption, several roots, the root label.

use super::*;
use crate::snapshot::list::{GAMEDB_ORIGIN, PROTOTYPE_ORIGIN, UEXPORT_ORIGIN};
use ro_util::ManualClock;

#[test]
fn an_interrupted_copy_never_shows_a_directory_that_looks_complete() {
    let temp = tempfile::tempdir().unwrap();
    let roots: BTreeMap<String, PathBuf> = [GAMEDB_ORIGIN, RAMTABLES_ORIGIN, UEXPORT_ORIGIN]
        .map(|origin| (origin.to_owned(), temp.path().join(origin)))
        .into();
    fake_dumps(&roots, "b");
    for listed in LISTED {
        let path = roots[listed.origin].join(listed.source.replace('*', "X"));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "{}\n").unwrap();
    }
    shared_table(&roots, "{\"a\":1}\n", "{\"a\":1}\n");
    let options = SnapshotOptions {
        roots,
        builds_dir: temp.path().join("builds"),
        build: ClientBuild::new("b").unwrap(),
        overwrite: false,
    };
    let clock = ManualClock::new(0);
    let finished = options.builds_dir.join("b");
    let has_manifest = || {
        fs::read_dir(&options.builds_dir)
            .unwrap()
            .any(|e| e.unwrap().path().join(MANIFEST_FILE).exists())
    };

    for fail_at in 0..LISTED.len() {
        let mut copied = 0;
        let result = take_with(LISTED, &options, &clock, &mut |from, to, name| {
            // what a killed process would leave behind at this point
            assert!(!finished.exists() && !has_manifest());
            if copied == fail_at {
                return Err(SnapshotError::SourceChanged(name.to_owned()));
            }
            copied += 1;
            copy(from, to, name)
        });
        assert!(result.is_err());
        assert_eq!(fs::read_dir(&options.builds_dir).unwrap().count(), 0);
    }

    // a file that differs from what was scanned is refused
    let result = take_with(LISTED, &options, &clock, &mut |from, to, name| {
        let mut facts = copy(from, to, name)?;
        facts.sha256 = "0".repeat(64);
        Ok(facts)
    });
    assert!(matches!(result, Err(SnapshotError::SourceChanged(_))));
    take_snapshot(&options, &clock).unwrap();
    assert!(finished.join(MANIFEST_FILE).exists());
}

/// The inventories of a `ramtables` dump and a `gamedb` export of `build`.
fn fake_dumps(roots: &BTreeMap<String, PathBuf>, build: &str) {
    for origin in [RAMTABLES_ORIGIN, GAMEDB_ORIGIN] {
        fs::create_dir_all(&roots[origin]).unwrap();
    }
    fs::write(
        roots[RAMTABLES_ORIGIN].join("inventory.json"),
        format!("{{\"build\": \"{build}\"}}"),
    )
    .unwrap();
    fs::write(
        roots[GAMEDB_ORIGIN].join("inventory.json"),
        format!(
            "{{\"tool\": \"ro-gamedb\", \"build\": \"{build}\", \"tables\": [{{\"name\": \"SHARED\", \"file\": \"SHARED.jsonl\"}}]}}"
        ),
    )
    .unwrap();
}

/// A table that both origins hold (and the list does not take).
fn shared_table(roots: &BTreeMap<String, PathBuf>, gamedb: &str, ramtables: &str) {
    fs::write(roots[GAMEDB_ORIGIN].join("SHARED.jsonl"), gamedb).unwrap();
    fs::write(roots[RAMTABLES_ORIGIN].join("SHARED.jsonl"), ramtables).unwrap();
}

/// K265: the database file and the RAM dump disagree, so nothing is copied; when they agree, the summary
/// names the compared table.
#[test]
fn the_gamedb_export_and_the_ram_dump_must_agree_before_anything_is_copied() {
    let temp = tempfile::tempdir().unwrap();
    let roots: BTreeMap<String, PathBuf> = [GAMEDB_ORIGIN, RAMTABLES_ORIGIN, UEXPORT_ORIGIN]
        .map(|origin| (origin.to_owned(), temp.path().join(origin)))
        .into();
    fake_dumps(&roots, "b");
    for listed in LISTED {
        let path = roots[listed.origin].join(listed.source.replace('*', "X"));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "{}\n").unwrap();
    }
    shared_table(&roots, "{\"a\":1}\n{\"a\":2}\n", "{\"a\":2}\n{\"a\":3}\n");
    let options = SnapshotOptions {
        roots: roots.clone(),
        builds_dir: temp.path().join("builds"),
        build: ClientBuild::new("b").unwrap(),
        overwrite: false,
    };
    let clock = ManualClock::new(0);
    let result = take_with(LISTED, &options, &clock, &mut |_, _, _| {
        panic!("nothing may be copied when the origins differ")
    });
    assert!(
        matches!(&result, Err(SnapshotError::OriginsDiffer { table, .. }) if table == "SHARED"),
        "{result:?}"
    );
    assert!(!options.builds_dir.exists());

    shared_table(&roots, "{\"a\":1}\n{\"a\":2}\n", "{\"a\":2}\n{\"a\":1}\n");
    let summary = take_snapshot(&options, &clock).unwrap();
    assert_eq!(summary.cross_checked, [("SHARED".to_owned(), 2)]);
    let text = fs::read_to_string(summary.dir.join(MANIFEST_FILE)).unwrap();
    let manifest = Manifest::parse(&text).unwrap();
    let game_db: Vec<&str> = manifest
        .files
        .iter()
        .filter(|f| f.origin == GAMEDB_ORIGIN)
        .map(|f| f.path.as_str())
        .collect();
    assert_eq!(game_db, ["game_db_GATHERING_TOOLBONUS.jsonl"]);

    // an export of another build is refused
    fake_dumps(&roots, "b");
    fs::write(
        roots[GAMEDB_ORIGIN].join("inventory.json"),
        "{\"tool\": \"ro-gamedb\", \"build\": \"c\", \"tables\": []}",
    )
    .unwrap();
    let again = SnapshotOptions {
        overwrite: true,
        ..options
    };
    assert!(matches!(
        take_with(LISTED, &again, &clock, &mut copy),
        Err(SnapshotError::GameDbExport { .. })
    ));
}

#[test]
fn files_of_several_roots_keep_their_origin() {
    let temp = tempfile::tempdir().unwrap();
    let listed = |origin, source| Listed {
        origin,
        source,
        target_dir: "",
        target_prefix: "",
    };
    let write = |path: &str| {
        let path = temp.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "{}\n").unwrap();
    };
    write("first/data/a_1.jsonl");
    write("second/out/b.jsonl");
    let options = SnapshotOptions {
        roots: ["first", "second"]
            .map(|name| (name.to_owned(), temp.path().join(name)))
            .into(),
        builds_dir: temp.path().join("builds"),
        build: ClientBuild::new("b").unwrap(),
        overwrite: false,
    };
    let list = [
        listed("first", "data/a_*.jsonl"),
        listed("second", "out/b.jsonl"),
    ];
    take_with(&list, &options, &ManualClock::new(0), &mut copy).unwrap();
    let text = fs::read_to_string(options.builds_dir.join("b").join(MANIFEST_FILE)).unwrap();
    let manifest = Manifest::parse(&text).unwrap();
    let origins: Vec<(&str, &str)> = manifest
        .files
        .iter()
        .map(|f| (f.path.as_str(), f.origin.as_str()))
        .collect();
    assert_eq!(origins, [("a_1.jsonl", "first"), ("b.jsonl", "second")]);
    assert_eq!(manifest.source_root["second"], "second");

    // the same name from two roots would lose one file
    write("second/out/A_1.jsonl");
    let list = [
        listed("first", "data/a_*.jsonl"),
        listed("second", "out/A_1.jsonl"),
    ];
    let again = SnapshotOptions {
        overwrite: true,
        ..options
    };
    assert!(matches!(
        take_with(&list, &again, &ManualClock::new(0), &mut copy),
        Err(SnapshotError::SameTarget(_))
    ));
}

#[test]
fn the_root_label_shows_no_path_and_no_user() {
    let users = ["Alice".to_owned()];
    for (root, label) in [
        ("/srv/riseonlinepoc", "riseonlinepoc"),
        ("/home/bob/riseonlinepoc", "riseonlinepoc"),
        ("/home/bob", "source"),
        ("/Users/bob", "source"),
        ("/srv/alice", "source"),
        ("/srv/alice-data", "source"),
        ("/srv/data_alice", "source"),
        ("/", "source"),
    ] {
        assert_eq!(label_without_user(Path::new(root), &users), label, "{root}");
    }
    // a short user name only counts as a whole word
    let short = ["po".to_owned(), "al".to_owned()];
    for (root, label) in [
        ("/srv/riseonlinepoc", "riseonlinepoc"),
        ("/srv/rise-po", "source"),
        ("/srv/AL", "source"),
        ("/srv/alpha", "alpha"),
    ] {
        assert_eq!(label_without_user(Path::new(root), &short), label, "{root}");
    }
}

#[test]
fn a_root_for_a_known_origin_without_listed_files_is_refused() {
    let temp = tempfile::tempdir().unwrap();
    let options = SnapshotOptions {
        roots: [PROTOTYPE_ORIGIN, UEXPORT_ORIGIN]
            .map(|origin| (origin.to_owned(), temp.path().join(origin)))
            .into(),
        builds_dir: temp.path().join("builds"),
        build: ClientBuild::new("b").unwrap(),
        overwrite: false,
    };
    // a list that has files of `prototype` only
    let list = [Listed {
        origin: PROTOTYPE_ORIGIN,
        source: "a.jsonl",
        target_dir: "",
        target_prefix: "",
    }];
    assert!(matches!(
        take_with(&list, &options, &ManualClock::new(0), &mut copy),
        Err(SnapshotError::NoFilesYet(name)) if name == UEXPORT_ORIGIN
    ));
}

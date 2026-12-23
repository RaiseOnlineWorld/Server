//! Opening a snapshot against its manifest.

use super::*;

fn manifest_error<T: std::fmt::Debug>(result: Result<T, ImportError>) -> String {
    match result {
        Err(ImportError::Manifest(message)) => message,
        other => panic!("expected a manifest error, got {other:?}"),
    }
}

#[test]
fn the_manifest_of_another_build_is_refused() {
    let pipeline = Pipeline::new();
    pipeline.take().unwrap();
    let message = manifest_error(Snapshot::open(&pipeline.target(), &build("2027-01-01")));
    assert!(
        message.contains("2026-12-04") && message.contains("2027-01-01"),
        "{message}"
    );
}

#[test]
fn a_snapshot_without_manifest_is_refused() {
    let pipeline = Pipeline::new();
    pipeline.take().unwrap();
    fs::remove_file(pipeline.target().join("manifest.toml")).unwrap();
    manifest_error(Snapshot::open(&pipeline.target(), &build("2026-12-04")));
}

#[test]
fn files_outside_the_manifest_and_missing_files_are_refused() {
    let pipeline = Pipeline::new();
    pipeline.take().unwrap();
    let extra = pipeline.target().join("data/dump_ram_EXTRA.jsonl");
    fs::write(&extra, "{}\n").unwrap();
    let message = manifest_error(Snapshot::open(&pipeline.target(), &build("2026-12-04")));
    assert!(message.contains("data/dump_ram_EXTRA.jsonl"), "{message}");
    fs::remove_file(extra).unwrap();

    fs::remove_file(pipeline.target().join("dump_ram_LEVEL_UP.jsonl")).unwrap();
    let message = manifest_error(Snapshot::open(&pipeline.target(), &build("2026-12-04")));
    assert!(message.contains("dump_ram_LEVEL_UP.jsonl"), "{message}");
}

#[test]
fn malformed_manifests_are_refused() {
    let sha = "0".repeat(64);
    let head = "client_build = \"b\"\ncreated_at = \"t\"\nsource_root = { o = \"r\" }\ngenerated_by = \"g\"\n";
    let file = |path: &str, sha: &str, rows: &str| {
        format!("[[file]]\npath = \"{path}\"\norigin = \"o\"\nsha256 = \"{sha}\"\n{rows}\n")
    };
    let good = format!("{head}{}", file("a.jsonl", &sha, "rows = 1"));
    Manifest::parse(&good).unwrap();
    for bad in [
        String::new(),
        good.replace("rows", "lines"),
        good.replace("origin = \"o\"", "origin = \"other\""),
        head.to_owned(),
        format!("{head}{}", file("a.jsonl", &sha, "")),
        format!("{head}{}", file("a.sql", &sha, "rows = 1")),
        format!("{head}{}", file("a.jsonl", "abc", "rows = 1")),
        format!("{head}{}", file("a.jsonl", &"A".repeat(64), "rows = 1")),
        format!("{head}{}", file("../a.jsonl", &sha, "rows = 1")),
        format!("{head}{}", file("/a.jsonl", &sha, "rows = 1")),
        format!("{head}{}", file("captures/a.jsonl", &sha, "rows = 1")),
        format!("{good}{}", file("a.jsonl", &sha, "rows = 1")),
        format!("{good}{}", file("A.jsonl", &sha, "rows = 1")),
    ] {
        assert!(Manifest::parse(&bad).is_err(), "{bad}");
    }
}

#[test]
fn changed_content_and_wrong_row_counts_are_found() {
    let pipeline = Pipeline::new();
    pipeline.take().unwrap();
    let open = || Snapshot::open(&pipeline.target(), &build("2026-12-04")).unwrap();
    let files = open()
        .resolve(&["dump_ram_LEVEL*.jsonl".to_owned()])
        .unwrap();
    assert_eq!(files.len(), 1);
    open().verify(&files).unwrap();

    let data = pipeline.target().join("dump_ram_LEVEL_UP.jsonl");
    let original = fs::read(&data).unwrap();
    fs::write(&data, "{\"a\":1}\r\n{\"a\":3}\r\n").unwrap();
    let message = manifest_error(open().verify(&files));
    assert!(
        message.contains("dump_ram_LEVEL_UP.jsonl") && message.contains("sha256"),
        "{message}"
    );
    fs::write(&data, original).unwrap();

    let manifest_file = pipeline.target().join("manifest.toml");
    let text = fs::read_to_string(&manifest_file).unwrap();
    fs::write(&manifest_file, text.replace("rows = 3", "rows = 4")).unwrap();
    let files = open()
        .resolve(&["dump_ram_LEVEL*.jsonl".to_owned()])
        .unwrap();
    let message = manifest_error(open().verify(&files));
    assert!(message.contains("rows"), "{message}");
}

#[test]
fn patterns_resolve_in_byte_order_and_must_match_exactly_once() {
    let pipeline = Pipeline::new();
    for n in ["2", "10", "0", "a", "B"] {
        for dump in DUMPS {
            pipeline.write_dump(dump, &format!("ITEMEXT_{n}.jsonl"), "{}\n");
        }
    }
    pipeline.take().unwrap();
    let snapshot = Snapshot::open(&pipeline.target(), &build("2026-12-04")).unwrap();
    let resolve = |patterns: &[&str]| {
        snapshot
            .resolve(&patterns.iter().map(|p| (*p).to_owned()).collect::<Vec<_>>())
            .map(|files| files.into_iter().map(|f| f.path).collect::<Vec<_>>())
    };
    // one order for the whole block, whatever the order of the patterns
    assert_eq!(
        resolve(&["dump_ram_MAGIC.jsonl", "dump_ram_ITEMEXT_*.jsonl"]).unwrap(),
        [
            "dump_ram_ITEMEXT_0.jsonl",
            "dump_ram_ITEMEXT_10.jsonl",
            "dump_ram_ITEMEXT_2.jsonl",
            "dump_ram_ITEMEXT_B.jsonl",
            "dump_ram_ITEMEXT_a.jsonl",
            "dump_ram_MAGIC.jsonl"
        ]
    );
    let message = manifest_error(resolve(&["dump_ram_NOPE*.jsonl"]));
    assert!(message.contains("dump_ram_NOPE*.jsonl"), "{message}");
    let message = manifest_error(resolve(&[
        "dump_ram_ITEMEXT_*.jsonl",
        "dump_ram_ITEMEXT_2.jsonl",
    ]));
    assert!(message.contains("dump_ram_ITEMEXT_2.jsonl"), "{message}");
}

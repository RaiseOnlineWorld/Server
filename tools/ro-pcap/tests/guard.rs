//! Path guard: `captures` directories and `session-keys` files are never read (R-SEC-1).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ro_pcap::{ConvertError, check_input_path};
use std::path::Path;

fn touch(dir: &Path, rel: &str) {
    let p = dir.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, b"{}\n").unwrap();
}

fn refused(p: &Path) -> bool {
    matches!(
        check_input_path(p),
        Err(ConvertError::ForbiddenInput { .. })
    )
}

#[test]
fn accepts_the_pcap_golden_directory_and_ordinary_paths() {
    let d = tempfile::tempdir().unwrap();
    touch(d.path(), "tests/pcap-golden/frames.jsonl");
    touch(d.path(), "data/nmt-corpus.jsonl");
    assert!(check_input_path(&d.path().join("tests/pcap-golden/frames.jsonl")).is_ok());
    assert!(check_input_path(&d.path().join("data/nmt-corpus.jsonl")).is_ok());
}

#[test]
fn refuses_captures_in_any_case_and_with_either_slash() {
    let d = tempfile::tempdir().unwrap();
    touch(d.path(), "captures/a.jsonl");
    touch(d.path(), "ok/b.jsonl");
    let base = d.path().to_str().unwrap().to_owned();
    for rel in [
        "captures/a.jsonl",
        "CAPTURES/a.jsonl",
        "Captures\\a.jsonl",
        "ok/../captures/a.jsonl",
        "ok\\..\\CaPtUrEs\\a.jsonl",
        "ok/../captures/../ok/b.jsonl",
    ] {
        let p = format!("{base}/{rel}");
        assert!(refused(Path::new(&p)), "not refused: {rel}");
    }
}

#[test]
fn refuses_a_relative_path_with_parent_components() {
    let d = tempfile::tempdir().unwrap();
    touch(d.path(), "captures/a.jsonl");
    let prev = std::env::current_dir().unwrap();
    // Relative to the temp dir, through a sibling and `..`.
    let rel = pathdiff(&d.path().join("captures/a.jsonl"), &prev);
    assert!(refused(Path::new(&rel)), "relative path was not refused");
}

fn pathdiff(target: &Path, from: &Path) -> String {
    let ups = from.components().count();
    let mut parts = vec![".."; ups];
    let t = target.to_str().unwrap().replace('\\', "/");
    let tail: Vec<&str> = t
        .split('/')
        .filter(|s| !s.is_empty() && !s.ends_with(':'))
        .collect();
    parts.extend(tail);
    parts.join("/")
}

#[test]
fn refuses_session_key_files_wherever_they_are() {
    let d = tempfile::tempdir().unwrap();
    touch(d.path(), "x/session-keys-20261204.txt");
    touch(d.path(), "x/SESSION-KEYS-1.json");
    for f in ["x/session-keys-20261204.txt", "x/SESSION-KEYS-1.json"] {
        assert!(refused(&d.path().join(f)), "{f}");
    }
}

#[test]
fn a_symlink_or_junction_free_missing_file_is_an_io_error_not_a_pass() {
    let d = tempfile::tempdir().unwrap();
    let err = check_input_path(&d.path().join("missing.jsonl")).unwrap_err();
    assert!(matches!(err, ConvertError::Io { .. }), "{err}");
}

#[test]
fn refuses_directories_whose_name_starts_with_captures() {
    let d = tempfile::tempdir().unwrap();
    touch(d.path(), "captures-old/a.jsonl");
    touch(d.path(), "CapturesBackup/b.jsonl");
    touch(d.path(), "ok/captures.jsonl");
    assert!(refused(&d.path().join("captures-old/a.jsonl")));
    assert!(refused(&d.path().join("CapturesBackup/b.jsonl")));
    // A file name is not a directory name.
    assert!(check_input_path(&d.path().join("ok/captures.jsonl")).is_ok());
}

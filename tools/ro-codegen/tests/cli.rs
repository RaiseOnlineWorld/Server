#![allow(clippy::unwrap_used, reason = "test helpers outside #[test] functions")]

mod common;

use std::path::Path;
use std::process::{Command, Output};

use common::{class, fx, write};

fn run(args: &[&str], catalog: &Path) -> (Option<i32>, String, String) {
    let Output {
        status,
        stdout,
        stderr,
    } = Command::new(env!("CARGO_BIN_EXE_ro-codegen"))
        .args(args)
        .arg("--catalog")
        .arg(catalog)
        .output()
        .unwrap();
    let text = |b| String::from_utf8(b).unwrap();
    (status.code(), text(stdout), text(stderr))
}

fn validate(catalog: &Path, build: &str) -> (Option<i32>, String, String) {
    run(&["validate", "--build", build], catalog)
}

#[test]
fn validate_succeeds_with_warnings_and_prints_counts() {
    let (code, out, err) = validate(&fx("mini"), "2026-12-04");
    assert_eq!(code, Some(0), "{out}{err}");
    for line in [
        "tcp_opcode: 8",
        "tcp_message: 14",
        "rpc: 5",
        "warning UnresolvedType: 3",
        "warning MissingUnitOrRange: 4",
    ] {
        assert!(out.lines().any(|l| l.trim() == line), "{line} not in {out}");
    }
    assert!(out.contains("0 errors, 11 warnings"), "{out}");
    assert!(err.contains("InventoryList"), "{err}");
}

#[test]
fn validate_fails_on_errors() {
    let (code, out, err) = validate(&fx("dup-opcode"), "x");
    assert_eq!(code, Some(1), "{out}{err}");
    assert!(
        out.lines().any(|l| l.trim() == "error Duplicate: 1"),
        "{out}"
    );
    assert!(
        err.contains("tcp/a.toml:1") && err.contains("tcp/b.toml:1"),
        "{err}"
    );
}

#[test]
fn validate_fails_when_the_catalog_cannot_be_loaded() {
    let dir = write(&[("a.toml", "[[enum]]\nname = 1\n")]);
    let (code, _, err) = validate(dir.path(), "x");
    assert_eq!(code, Some(1));
    assert!(err.contains("a.toml:2"), "{err}");
    let (code, _, err) = validate(&dir.path().join("nope"), "x");
    assert_eq!(code, Some(1));
    assert!(err.contains("nope"), "{err}");
}

#[test]
fn bad_arguments_are_a_usage_error() {
    let (code, _, err) = validate(&fx("mini"), "a/b");
    assert_eq!(code, Some(2), "{err}");
}

#[test]
fn validate_says_that_an_empty_catalog_proves_nothing() {
    let dir = write(&[]);
    let (code, out, err) = validate(dir.path(), "x");
    assert_eq!(code, Some(0));
    assert!(err.contains("nothing was checked"), "{err}");
    assert!(out.contains("warning EmptyCatalog: 1"), "{out}");
}

#[test]
fn schema_subcommand_writes_the_schema_file() {
    let dir = write(&[("a.toml", &class("", ""))]);
    let (code, _, err) = run(&["schema"], dir.path());
    assert_eq!(code, Some(0), "{err}");
    let written = std::fs::read_to_string(dir.path().join("schema.json")).unwrap();
    assert_eq!(written, ro_codegen::schema::schema_json().unwrap());
}

fn run_in(root: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let Output {
        status,
        stdout,
        stderr,
    } = Command::new(env!("CARGO_BIN_EXE_ro-codegen"))
        .args(args)
        .arg("--root")
        .arg(root)
        .output()
        .unwrap();
    let text = |b| String::from_utf8(b).unwrap();
    (status.code(), text(stdout), text(stderr))
}

#[test]
fn generate_then_check_is_clean_and_check_lists_differences() {
    let root = tempfile::tempdir().unwrap();
    let catalog = fx("mini");
    let catalog = catalog.to_str().unwrap();
    let args = ["--catalog", catalog, "--build", "2026-12-04"];
    let (code, out, err) = run_in(root.path(), &[&["generate"][..], &args].concat());
    assert_eq!(code, Some(0), "{out}{err}");
    let (code, out, err) = run_in(root.path(), &[&["check"][..], &args].concat());
    assert_eq!(code, Some(0), "{out}{err}");

    let edited = root.path().join("docs/protocol/tcp.md");
    std::fs::write(&edited, "edited").unwrap();
    let stale = root.path().join("crates/ro-protocol/src/generated/old.rs");
    std::fs::write(&stale, "// old").unwrap();
    let (code, out, err) = run_in(root.path(), &[&["check"][..], &args].concat());
    assert_eq!(code, Some(1), "{out}{err}");
    assert!(err.contains("differs: docs/protocol/tcp.md"), "{err}");
    assert!(
        err.contains("stale: crates/ro-protocol/src/generated/old.rs"),
        "{err}"
    );

    let (code, out, err) = run_in(root.path(), &[&["generate"][..], &args].concat());
    assert_eq!(code, Some(0), "{out}{err}");
    assert!(!stale.exists());
    let (code, _, _) = run_in(root.path(), &[&["check"][..], &args].concat());
    assert_eq!(code, Some(0));
}

#[test]
fn generate_and_check_refuse_a_catalog_with_errors() {
    let root = tempfile::tempdir().unwrap();
    let catalog = fx("dup-opcode");
    let catalog = catalog.to_str().unwrap();
    for command in ["generate", "check"] {
        let (code, out, err) = run_in(
            root.path(),
            &[command, "--catalog", catalog, "--build", "x"],
        );
        assert_eq!(code, Some(1), "{command}: {out}{err}");
        assert!(
            err.contains("Duplicate") || err.contains("duplicate"),
            "{err}"
        );
    }
    assert!(!root.path().join("crates").exists(), "nothing is written");
}

//! Helpers shared by the integration tests.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    dead_code,
    reason = "test helpers; not every test binary uses all of them"
)]

pub mod legacy;

use std::path::{Path, PathBuf};

use ro_codegen::{Catalog, LoadError, Severity, ValidationError, load, validate};
use ro_util::ClientBuild;
use tempfile::TempDir;

/// Path of a committed fixture catalog.
pub fn fx(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

/// The Node prototype checkout the full-data tests read (read-only, K2): the environment variable
/// `RO_LEGACY_ROOT`, by default `C:/riseonlinepoc` (G-P8-04: the Linux `full` scope sets it). A
/// missing checkout fails the reading test (R-TEST-2: never skipped).
pub fn legacy_root() -> PathBuf {
    std::env::var_os("RO_LEGACY_ROOT")
        .filter(|v| !v.is_empty())
        .map_or_else(|| PathBuf::from("C:/riseonlinepoc"), PathBuf::from)
}

pub fn b(build: &str) -> ClientBuild {
    ClientBuild::new(build).unwrap()
}

/// The committed example catalog with the layer of build 2026-12-04.
pub fn mini() -> Catalog {
    load(&fx("mini"), &b("2026-12-04")).unwrap()
}

/// Writes a catalog from (relative path, content) pairs.
pub fn write(files: &[(&str, &str)]) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (path, content) in files {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
    dir
}

/// Writes a catalog and loads it for build `x`.
pub fn load_files(files: &[(&str, &str)]) -> Result<Catalog, LoadError> {
    load(write(files).path(), &b("x"))
}

/// Errors (not warnings) of a catalog written from `files`.
pub fn errors(files: &[(&str, &str)]) -> Vec<ValidationError> {
    of_severity(Severity::Error, files)
}

/// Warnings of a catalog written from `files`, without the one about the missing build layer.
pub fn warnings(files: &[(&str, &str)]) -> Vec<ValidationError> {
    let mut found = of_severity(Severity::Warning, files);
    found.retain(|e| !matches!(e, ValidationError::NoBuildLayer { .. }));
    found
}

fn of_severity(severity: Severity, files: &[(&str, &str)]) -> Vec<ValidationError> {
    let mut found = validate(&load_files(files).unwrap());
    found.retain(|e| e.severity() == severity);
    found
}

/// `source` and `status` lines of a verified record.
pub const META: &str = "source = \"test\"\nstatus = \"verified\"\n";

/// One opcode 0x10 with one s2c message without sub-opcode; `fields` is the content of its field
/// list, `message` further keys of the message.
pub fn opcode(message: &str, fields: &str) -> String {
    format!(
        "[[opcode]]\nid = 0x10\nname = \"op\"\ngroup = \"g\"\n{META}\
         [[opcode.sub_opcodes]]\ndirection = \"s2c\"\nname = \"msg\"\n{META}{message}\n\
         fields = [{fields}]\n"
    )
}

/// A class `C`; `class` is further keys, `fields` the content of its field list.
pub fn class(class: &str, fields: &str) -> String {
    format!("[[class]]\nname = \"C\"\npath = \"/C\"\n{META}{class}\nfields = [{fields}]\n")
}

/// A build layer that gives the fields of class `C` the handles 1, 2, 3, ….
pub fn handles(fields: &[&str]) -> String {
    let entries: Vec<_> = fields
        .iter()
        .zip(1..)
        .map(|(name, handle)| format!("{{ name = \"{name}\", handle = {handle} }}"))
        .collect();
    format!(
        "[[class]]\nname = \"C\"\n{META}fields = [{}]\n",
        entries.join(", ")
    )
}

/// Checks that `file` has exactly one error, an invalid layout at `want_field`.
#[track_caller]
pub fn assert_invalid(file: &str, want_field: &str, want_reason: &str) {
    let found = errors(&[("a.toml", file)]);
    assert!(
        matches!(&found[..], [ValidationError::InvalidLayout { field, reason, .. }]
            if field == want_field && reason.contains(want_reason)),
        "want {want_field}: {want_reason}, got {found:?}"
    );
}

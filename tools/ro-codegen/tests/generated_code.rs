//! The code generated from the mini catalog is compiled, linted and tested as a crate of its own:
//! snapshots alone do not prove that it works (decision 8 of Task 7).
//!
//! The crate is assembled under `CARGO_TARGET_TMPDIR`: the hand-written sources of `ro-protocol`,
//! the generated mini code in `src/generated/`, and the tests in `tests/mini_protocol/`, which are
//! compiled only there. It has its own target folder, so later runs are incremental, and it builds
//! offline from the workspace lock file.
#![allow(clippy::unwrap_used, clippy::expect_used, reason = "test harness")]

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

use tempfile::TempDir;

use common::mini;
use ro_codegen::generate::{Generated, generate_to_string};

/// Fewer passing tests than this in the generated crate means that tests were lost.
const MIN_TESTS: usize = 30;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn copy_tree(from: &Path, to: &Path, skip: &str) {
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if entry.file_name() == skip {
            continue;
        }
        let target = to.join(entry.file_name());
        if path.is_dir() {
            std::fs::create_dir_all(&target).unwrap();
            copy_tree(&path, &target, skip);
        } else {
            std::fs::copy(&path, &target).unwrap();
        }
    }
}

/// The `[lints]` of the workspace, so that the generated crate is held to the same rules.
fn workspace_lints() -> String {
    let manifest = std::fs::read_to_string(repo_root().join("Cargo.toml")).unwrap();
    let manifest: toml::Table = manifest.parse().unwrap();
    let lints = &manifest["workspace"]["lints"];
    let mut out = String::new();
    for group in ["rust", "clippy"] {
        let table = lints[group].as_table().unwrap();
        out.push_str(&format!("[lints.{group}]\n"));
        for (name, level) in table {
            out.push_str(&format!("{name} = {level}\n"));
        }
    }
    out
}

fn manifest(root: &Path) -> String {
    let path = |crate_dir: &str| {
        let p = root.join(crate_dir).canonicalize().unwrap();
        p.to_string_lossy()
            .trim_start_matches(r"\\?\")
            .replace('\\', "/")
    };
    format!(
        "[package]\nname = \"ro-protocol\"\nversion = \"0.0.0\"\nedition = \"2024\"\npublish = false\n\n\
         [workspace]\n\n\
         [dependencies]\nro-bitstream = {{ path = \"{}\" }}\nro-zlib = {{ path = \"{}\" }}\nthiserror = \"2\"\nserde = {{ version = \"1\", features = [\"derive\"] }}\nserde_json = \"1\"\n\n\
         [dev-dependencies]\nproptest = \"1\"\n\n{}",
        path("crates/ro-bitstream"),
        path("crates/ro-zlib"),
        workspace_lints()
    )
}

fn cargo(krate: &Path, target: &Path, args: &[&str]) -> (bool, String) {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let output = Command::new(cargo)
        .args(args)
        .current_dir(krate)
        .env("CARGO_TARGET_DIR", target)
        .env_remove("RUSTFLAGS")
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (output.status.success(), text)
}

/// Sum of the passed tests over all `test result:` lines.
fn passed(output: &str) -> usize {
    output
        .lines()
        .filter_map(|l| l.trim().strip_prefix("test result: ok. "))
        .filter_map(|rest| rest.split_whitespace().next()?.parse::<usize>().ok())
        .sum()
}

/// Assembles a crate from the hand-written `ro-protocol` sources and generated code under
/// `CARGO_TARGET_TMPDIR/<name>`; returns the crate folder and its target folder.
fn assemble(name: &str, generated: &Generated, tests: Option<&Path>) -> (PathBuf, PathBuf) {
    let root = repo_root();
    let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let krate = tmp.join(name);
    let target = tmp.join(format!("{name}-target"));
    for dir in ["src", "tests"] {
        let _ = std::fs::remove_dir_all(krate.join(dir));
    }
    std::fs::create_dir_all(krate.join("src/generated")).unwrap();
    std::fs::create_dir_all(krate.join("tests")).unwrap();
    copy_tree(
        &root.join("crates/ro-protocol/src"),
        &krate.join("src"),
        "generated",
    );
    for (file, text) in &generated.rust {
        let path = krate.join("src/generated").join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    if let Some(tests) = tests {
        copy_tree(tests, &krate.join("tests"), "");
    }
    std::fs::write(krate.join("Cargo.toml"), manifest(&root)).unwrap();
    std::fs::copy(root.join("Cargo.lock"), krate.join("Cargo.lock")).unwrap();
    (krate, target)
}

#[test]
fn mini_catalog_code_builds_passes_lints_and_its_tests() {
    let tests = repo_root().join("tools/ro-codegen/tests/mini_protocol");
    let generated = generate_to_string(&mini()).unwrap();
    let (krate, target) = assemble("mini-protocol", &generated, Some(&tests));

    let (ok, out) = cargo(&krate, &target, &["fmt", "--check"]);
    assert!(ok, "rustfmt does not hold:\n{out}");
    let (ok, out) = cargo(
        &krate,
        &target,
        &[
            "clippy",
            "--offline",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ],
    );
    assert!(ok, "clippy does not hold:\n{out}");
    let (ok, out) = cargo(&krate, &target, &["test", "--offline", "--no-fail-fast"]);
    assert!(ok, "the tests of the generated crate fail:\n{out}");
    let count = passed(&out);
    assert!(
        count >= MIN_TESTS,
        "only {count} tests passed, expected at least {MIN_TESTS}:\n{out}"
    );
    eprintln!("generated crate: {count} tests passed");
}

/// A catalog shaped like the real one: 2677 enums with 2 to 41 values and a `_MAX` entry, some with
/// a second name for a value, 300 used by TCP fields and 300 by RPC parameters.
fn synthetic_catalog() -> TempDir {
    let mut enums = String::new();
    for i in 0..2677usize {
        let mut values = Vec::new();
        let count = 2 + i % 40;
        for v in 0..count {
            values.push(format!("{{ name = \"E{i}::Value{v}\", value = {v} }}"));
        }
        if i % 16 == 0 {
            values.push(format!("{{ name = \"E{i}::Alias\", value = 0 }}"));
        }
        values.push(format!("{{ name = \"E{i}::E{i}_MAX\", value = {count} }}"));
        enums.push_str(&format!(
            "[[enum]]
name = \"ESynthetic{i}\"
source = \"synthetic\"
status = \"verified\"
values = [{}]

",
            values.join(", ")
        ));
    }
    let fields: Vec<String> = (0..300)
        .map(|i| format!("{{ name = \"f{i}\", type = \"u8\", enum = \"ESynthetic{i}\" }}"))
        .collect();
    let tcp = format!(
        "[[opcode]]
id = 1
name = \"o\"
group = \"g\"
source = \"s\"
status = \"verified\"
         [[opcode.sub_opcodes]]
direction = \"s2c\"
name = \"m\"
source = \"s\"
status = \"verified\"
fields = [{}]
",
        fields.join(", ")
    );
    let params: Vec<String> = (300..600)
        .map(|i| format!("{{ name = \"P{i}\", type = \"enum:ESynthetic{i}\", bits = 6 }}"))
        .collect();
    let rpc = format!(
        "[[rpc]]
class = \"C\"
name = \"R\"
direction = \"s2c\"
source = \"s\"
status = \"verified\"
params = [{}]
",
        params.join(", ")
    );
    common::write(&[
        ("enums/all.toml", &enums),
        ("tcp/o.toml", &tcp),
        ("udp/r.toml", &rpc),
    ])
}

/// A catalog of the real size must generate, build and pass clippy; prints timings and file sizes
/// for the enum file split.
#[test]
#[ignore = "long (about a minute cold): run by scripts/phase0-acceptance.ps1 through `cargo nextest run --workspace --run-ignored all` (Task 22)"]
fn synthetic_catalog_of_2677_enums_compiles() {
    let catalog = synthetic_catalog();
    let catalog = ro_codegen::load(catalog.path(), &common::b("x")).unwrap();
    let started = std::time::Instant::now();
    let generated = generate_to_string(&catalog).unwrap();
    let generate_time = started.elapsed();
    let mut sizes: Vec<(String, usize)> = generated
        .rust
        .iter()
        .map(|(file, text)| (file.clone(), text.len()))
        .collect();
    sizes.sort_by_key(|(_, size)| std::cmp::Reverse(*size));
    let (krate, target) = assemble("synthetic-protocol", &generated, None);
    // Dependencies are built once; the timing covers this crate (its sources were just rewritten).
    let (ok, out) = cargo(&krate, &target, &["build", "--offline", "-p", "ro-zlib"]);
    assert!(ok, "{out}");
    let started = std::time::Instant::now();
    let (ok, out) = cargo(&krate, &target, &["build", "--offline"]);
    let build_time = started.elapsed();
    assert!(ok, "{out}");
    let started = std::time::Instant::now();
    let (ok, out) = cargo(
        &krate,
        &target,
        &["clippy", "--offline", "--", "-D", "warnings"],
    );
    let clippy_time = started.elapsed();
    assert!(ok, "{out}");
    eprintln!("generate: {generate_time:?}, build: {build_time:?}, clippy: {clippy_time:?}");
    for (file, size) in sizes.iter().take(20) {
        eprintln!("{size:>10} {file}");
    }
    eprintln!(
        "total: {} bytes in {} files",
        sizes.iter().map(|(_, s)| s).sum::<usize>(),
        sizes.len()
    );
}

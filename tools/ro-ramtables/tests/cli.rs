//! The command line: exit codes of `compare`.
#![allow(clippy::unwrap_used, clippy::expect_used, reason = "tests")]

use std::process::Command;

fn compare(a: &std::path::Path, b: &std::path::Path) -> i32 {
    Command::new(env!("CARGO_BIN_EXE_ro-ramtables"))
        .arg("compare")
        .arg(a)
        .arg(b)
        .status()
        .unwrap()
        .code()
        .unwrap()
}

#[test]
fn compare_exits_zero_for_identical_extractions_and_one_otherwise() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (dir.path().join("a"), dir.path().join("b"));
    for d in [&a, &b] {
        std::fs::create_dir(d).unwrap();
        std::fs::write(d.join("T.jsonl"), "{\"Id\":1}\n").unwrap();
    }
    assert_eq!(compare(&a, &b), 0);
    std::fs::write(b.join("T.jsonl"), "{\"Id\":2}\n").unwrap();
    assert_eq!(compare(&a, &b), 1);
    std::fs::write(b.join("T.jsonl"), "{\"Id\":1}\n").unwrap();
    std::fs::write(b.join("U.jsonl"), "").unwrap();
    assert_eq!(
        compare(&a, &b),
        1,
        "a table present on one side only is a difference"
    );
}

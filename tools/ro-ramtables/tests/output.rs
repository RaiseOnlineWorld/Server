//! Writing an extraction: errored tables leave no file, failed checks are not written under the normal name.
#![allow(clippy::unwrap_used, clippy::expect_used, reason = "tests")]

use ro_ramtables::extract::Extracted;
use ro_ramtables::inventory::{Checks, Entry, Inventory, Status};
use ro_ramtables::value::Value;

fn table(name: &str, status: Status) -> Extracted {
    Extracted {
        entry: Entry {
            name: name.into(),
            sqlite: true,
            status,
            rows: 1,
            container: None,
            containers: Vec::new(),
            element: None,
            key: Vec::new(),
            query: None,
            columns: Vec::new(),
            columns_not_loaded: Vec::new(),
            members_without_column: Vec::new(),
            checks: Checks::default(),
            error: (status == Status::Error).then(|| "boom".to_owned()),
            note: None,
        },
        rows: vec![Value::Object(vec![("Id".into(), Value::Int(1))])],
    }
}

#[test]
fn stale_files_are_removed_and_failed_tables_get_a_separate_name() {
    let dir = tempfile::tempdir().unwrap();
    for n in ["A", "B", "C"] {
        std::fs::write(dir.path().join(format!("{n}.jsonl")), "stale\n").unwrap();
    }
    let inv = Inventory {
        build: "t".into(),
        dump: "d".into(),
        tables: Vec::new(),
        null_note: String::new(),
    };
    let tables = [
        table("A", Status::Extracted),
        table("B", Status::Error),
        table("C", Status::CheckFailed),
    ];
    ro_ramtables::output::write(dir.path(), &inv, &tables).unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.path().join("A.jsonl")).unwrap(),
        "{\"Id\":1}\n"
    );
    assert!(
        !dir.path().join("B.jsonl").exists(),
        "an errored table leaves no file"
    );
    assert!(
        !dir.path().join("C.jsonl").exists(),
        "a failed table is not written under the normal name"
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("C.check_failed.jsonl")).unwrap(),
        "{\"Id\":1}\n"
    );
}

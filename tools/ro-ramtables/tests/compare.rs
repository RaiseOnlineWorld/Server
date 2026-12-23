//! Comparison of extractions.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests"
)]

use ro_ramtables::compare::{compare_files, compare_rows, values_equal};
use serde_json::{Map, Value, json};

fn rows(v: Value) -> Vec<Map<String, Value>> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|r| r.as_object().unwrap().clone())
        .collect()
}

#[test]
fn floats_are_equal_only_at_the_stored_32_bit_width() {
    assert!(values_equal(&json!(0.1), &json!(0.10000000149011612)));
    assert!(!values_equal(&json!(0.1), &json!(0.1000001)));
    assert!(values_equal(&json!(3), &json!(3.0)));
    assert!(!values_equal(&json!(16777217), &json!(16777216)));
    assert!(!values_equal(&json!("1"), &json!(1)));
}

#[test]
fn reports_extra_missing_and_differing_rows_and_case_renamed_columns() {
    let a =
        rows(json!([{"Num": 1, "Name": "a"}, {"Num": 2, "Name": "b"}, {"Num": 3, "Name": "c"}]));
    let b =
        rows(json!([{"num": 1, "Name": "a"}, {"num": 2, "Name": "B"}, {"num": 4, "Name": "d"}]));
    let d = compare_rows("T", &a, &b, &["Num".into()]);
    assert_eq!(
        (d.equal_rows, d.differing_rows, d.only_a, d.only_b),
        (1, 1, 1, 1)
    );
    assert_eq!(d.differing_columns.get("Name"), Some(&1));
    assert_eq!(d.renamed_columns, [("Num".to_owned(), "num".to_owned())]);
    assert!(!d.same());
}

#[test]
fn identical_files_are_the_same_and_byte_identical() {
    let dir = tempfile::tempdir().unwrap();
    let (p, q) = (dir.path().join("a.jsonl"), dir.path().join("b.jsonl"));
    std::fs::write(&p, "{\"Num\":1}\n{\"Num\":2}\n").unwrap();
    std::fs::write(&q, "{\"Num\":1}\n{\"Num\":2}\n").unwrap();
    let d = compare_files("T", &p, &q, &["Num".into()]).unwrap();
    assert!(d.same() && d.identical_bytes);
    std::fs::write(&q, "{\"Num\":1}\n").unwrap();
    let d = compare_files("T", &p, &q, &["Num".into()]).unwrap();
    assert_eq!(d.only_a, 1);
    assert!(!d.same());
}

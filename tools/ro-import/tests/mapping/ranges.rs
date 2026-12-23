//! `[[range]]` blocks: declared value ranges whose outliers the report lists (`_format.md` section 5b).

use ro_import::mapping::{Range, ReferenceCondition, ReferenceValue};

use super::*;

/// `BASE` with a `smallint` `effect_type`, a `real` `rate`, an `integer` `item_id` and a text
/// `label` column and the given range text.
fn with_range(range: &str) -> String {
    format!(
        "{BASE}\n[[column]]\ntarget = \"effect_type\"\nsource = \"Type\"\nty = \"smallint\"\n\n[[column]]\ntarget = \"rate\"\nsource = \"Rate\"\nty = \"real\"\n\n[[column]]\ntarget = \"item_id\"\nsource = \"Item\"\nty = \"integer\"\n\n[[range]]\n{range}\n"
    )
}

#[test]
fn a_range_is_read_completely() {
    let mapping = parse(&with_range(
        "column = \"rate\"\nmin = 0\nmax = 1.5\nwhen = { column = \"effect_type\", equals = 4 }\nexpected_outliers = 2",
    ))
    .unwrap();
    assert_eq!(
        mapping.ranges,
        [Range {
            column: s("rate"),
            min: 0.0,
            max: 1.5,
            when: Some(ReferenceCondition {
                column: s("effect_type"),
                equals: ReferenceValue::Integer(4),
            }),
            expected_outliers: Some(2),
        }]
    );
    assert_eq!(
        mapping.ranges[0].to_string(),
        "rate in [0, 1.5] when effect_type = 4"
    );
    let minimal = parse(&with_range("column = \"item_id\"\nmin = -5\nmax = 9")).unwrap();
    assert_eq!(minimal.ranges[0].to_string(), "item_id in [-5, 9]");
    assert_eq!(minimal.ranges[0].expected_outliers, None);
    // every kind may have ranges
    let schema_only =
        format!("{SCHEMA_ONLY}\n[[range]]\ncolumn = \"zone_id\"\nmin = 1\nmax = 20\n");
    assert_eq!(parse(&schema_only).unwrap().ranges.len(), 1);
}

#[test]
fn unknown_keys_and_missing_keys_are_toml_errors() {
    assert_toml_error(&with_range("column = \"rate\"\nmin = 0"), "max");
    assert_toml_error(&with_range("column = \"rate\"\nmax = 0"), "min");
    assert_toml_error(&with_range("min = 0\nmax = 1"), "column");
    assert_toml_error(
        &with_range("column = \"rate\"\nmin = 0\nmax = 1\nnote = \"x\""),
        "note",
    );
}

#[test]
fn the_column_must_exist_and_be_numeric() {
    assert_only_error(
        &with_range("column = \"nope\"\nmin = 0\nmax = 1"),
        &E::RangeColumnUnknown {
            range: 1,
            column: s("nope"),
        },
    );
    assert_only_error(
        &with_range(
            "column = \"rate\"\nmin = 0\nmax = 1\nwhen = { column = \"nope\", equals = 1 }",
        ),
        &E::RangeColumnUnknown {
            range: 1,
            column: s("nope"),
        },
    );
    let errors = parse(&with_range("column = \"label\"\nmin = 0\nmax = 1")).unwrap_err();
    assert!(
        matches!(errors.as_slice(), [E::RangeMismatch { range: 1, reason }] if reason.contains("numeric")),
        "{errors:?}"
    );
}

#[test]
fn the_bounds_must_fit_the_column_and_be_ordered() {
    for (text, part) in [
        ("column = \"item_id\"\nmin = 0.5\nmax = 1", "`min`"),
        ("column = \"item_id\"\nmin = 0\nmax = \"x\"", "`max`"),
        ("column = \"effect_type\"\nmin = 0\nmax = 40000", "`max`"),
        ("column = \"rate\"\nmin = nan\nmax = 1", "`min`"),
        ("column = \"rate\"\nmin = 0\nmax = inf", "`max`"),
        ("column = \"rate\"\nmin = 2\nmax = 1", "above"),
        (
            "column = \"rate\"\nmin = 0\nmax = 1\nexpected_outliers = -1",
            "negative",
        ),
        (
            "column = \"rate\"\nmin = 0\nmax = 1\nwhen = { column = \"effect_type\", equals = \"x\" }",
            "when.equals",
        ),
    ] {
        let errors = parse(&with_range(text)).unwrap_err();
        assert!(
            matches!(errors.as_slice(), [E::RangeMismatch { range: 1, reason }] if reason.contains(part)),
            "{text}: {errors:?}"
        );
    }
    // equal bounds are a valid range
    assert!(parse(&with_range("column = \"rate\"\nmin = 1\nmax = 1")).is_ok());
}

#[test]
fn the_same_column_and_condition_twice_is_an_error() {
    let two = with_range("column = \"rate\"\nmin = 0\nmax = 1")
        + "\n[[range]]\ncolumn = \"rate\"\nmin = 0\nmax = 2\n";
    assert_only_error(&two, &E::RangeRepeated { range: 2, first: 1 });
    let different = with_range("column = \"rate\"\nmin = 0\nmax = 1")
        + "\n[[range]]\ncolumn = \"rate\"\nmin = 0\nmax = 2\nwhen = { column = \"effect_type\", equals = 1 }\n";
    assert_eq!(parse(&different).unwrap().ranges.len(), 2);
}

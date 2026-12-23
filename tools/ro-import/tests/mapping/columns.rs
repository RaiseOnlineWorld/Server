//! Columns, key, value sources, coverage keys of the blocks and texts.

use super::*;

// --- 4: columns and key ---------------------------------------------------------------------------

#[test]
fn column_names_are_strict_and_unique() {
    for bad in ["Label", "x int); drop table y; --"] {
        assert_error(
            &base_with("target = \"label\"", &format!("target = \"{bad}\"")),
            &E::ColumnName { target: s(bad) },
        );
    }
    assert_only_error(
        &base_plus_column("target = \"label\"\nsource = \"X\"\nty = \"text\""),
        &E::DuplicateColumn { target: s("label") },
    );
}

#[test]
fn key_entries_are_known_distinct_not_nullable_and_not_constant() {
    let key = |entries: &str| base_with("[\"thing_id\"]", &format!("[{entries}]"));
    assert_only_error(&key("\"nope\""), &E::KeyUnknown { entry: s("nope") });
    assert_only_error(
        &key("\"thing_id\", \"thing_id\""),
        &E::KeyRepeated {
            entry: s("thing_id"),
        },
    );
    assert_only_error(&key("\"label\""), &E::KeyNullable { entry: s("label") });
    let constant = key("\"thing_id\", \"region\"")
        + "\n[[column]]\ntarget = \"region\"\nconst = 1\nty = \"integer\"\n";
    assert_only_error(&constant, &E::KeyConst { entry: s("region") });
}

#[test]
fn two_blocks_cannot_both_key_on_line() {
    let one = base_with("source = \"Num\"", "source = \"$line\"");
    parse(&one).unwrap();
    let two = one.replacen(
        "[[column]]",
        "[[source]]\nfile = \"b.jsonl\"\ntable = \"B\"\n\n[[column]]",
        1,
    );
    assert_only_error(
        &two,
        &E::LineKeyInSeveralBlocks {
            entry: s("thing_id"),
        },
    );
}

// --- 5: types, convert, enum, unit, const, null_reason --------------------------------------------

#[test]
fn types_are_checked_per_kind() {
    for ty in ["timestamptz", "uuid", "bytea", "jsonb", "varchar", "int"] {
        assert_error(
            &base_with("ty = \"text\"", &format!("ty = \"{ty}\"")),
            &E::TypeNotAllowed {
                column: s("label"),
                ty: s(ty),
                kind: Kind::Imported,
            },
        );
    }
    assert_only_error(
        &SCHEMA_ONLY.replace("\"smallint\"", "\"money\""),
        &E::TypeNotAllowed {
            column: s("zone_id"),
            ty: s("money"),
            kind: Kind::SchemaOnly,
        },
    );
}

#[test]
fn convert_fits_the_type_and_needs_a_source() {
    for rest in [
        "source = \"X\"\nty = \"text\"\nconvert = \"str_to_int\"",
        "source = \"X\"\nty = \"integer\"\nconvert = \"int_to_bool\"",
        "source = \"$line\"\nty = \"integer\"\nconvert = \"str_to_int\"",
        "const = 1\nty = \"integer\"\nconvert = \"str_to_int\"",
        "null_reason = \"later\"\nnullable = true\nty = \"integer\"\nconvert = \"none\"",
    ] {
        let errors = parse(&base_plus_column(&format!("target = \"x\"\n{rest}"))).unwrap_err();
        assert!(
            matches!(errors.as_slice(), [E::ConvertMismatch { column, .. }] if column == "x"),
            "{rest}: {errors:?}"
        );
    }
    parse(&base_plus_column(
        "target = \"x\"\nsource = \"X\"\nty = \"text\"\nconvert = \"none\"",
    ))
    .unwrap();
}

#[test]
fn enum_needs_an_integer_type_and_a_name() {
    for rest in [
        "ty = \"text\"\nenum = \"Kinds\"",
        "ty = \"integer\"\nenum = \"\"",
    ] {
        assert_only_error(
            &base_plus_column(&format!("target = \"x\"\nsource = \"X\"\n{rest}")),
            &E::EnumMismatch { column: s("x") },
        );
    }
}

fn column_with_unit(name: &str, ty: &str, unit: &str) -> Result<Mapping, Vec<E>> {
    let unit = if unit.is_empty() {
        String::new()
    } else {
        format!("unit = \"{unit}\"")
    };
    parse(&base_plus_column(&format!(
        "target = \"{name}\"\nsource = \"X\"\nty = \"{ty}\"\n{unit}"
    )))
}

#[test]
fn unit_is_required_by_the_name_and_must_match_it() {
    for (name, unit) in [
        ("experience_percent", "percent_x1"),
        ("percent", "percent_x1"),
        ("gathering_experience_percent_bonus", "percent_x1"),
        ("success_rate_basis_points", "basis_points"),
        ("total_seconds", "sec"),
        ("cast_milliseconds", "ms"),
        ("expiration_hours", "hours"),
    ] {
        column_with_unit(name, "integer", unit).unwrap();
        let errors = column_with_unit(name, "integer", "").unwrap_err();
        assert!(
            matches!(errors.as_slice(), [E::UnitRequired { .. }]),
            "{name}: {errors:?}"
        );
        for wrong in ["unresolved", if unit == "ms" { "sec" } else { "ms" }] {
            let errors = column_with_unit(name, "integer", wrong).unwrap_err();
            assert!(
                matches!(errors.as_slice(), [E::UnitMismatch { .. }]),
                "{name} {wrong}: {errors:?}"
            );
        }
    }
    // a name with two unit words satisfies two rules, either unit is right
    column_with_unit("percent_bonus_duration_seconds", "integer", "percent_x1").unwrap();
    column_with_unit("percent_bonus_duration_seconds", "integer", "sec").unwrap();
    assert!(column_with_unit("percent_bonus_duration_seconds", "integer", "hours").is_err());
    // only the whole word counts
    column_with_unit("percentile", "integer", "").unwrap();
    column_with_unit("items", "integer", "").unwrap();
    column_with_unit("milliseconds_total", "integer", "").unwrap();
}

#[test]
fn plural_minutes_are_a_duration_and_singular_clock_parts_have_no_unit() {
    // K60: `_minutes` is a duration with unit `minutes`, like `_seconds` and `_hours`
    column_with_unit("reset_minutes", "integer", "minutes").unwrap();
    let errors = column_with_unit("reset_minutes", "integer", "").unwrap_err();
    assert_eq!(
        errors,
        [E::UnitRequired {
            column: s("reset_minutes"),
            expected: "minutes"
        }]
    );
    for wrong in ["hours", "unresolved"] {
        let errors = column_with_unit("reset_minutes", "integer", wrong).unwrap_err();
        assert!(
            matches!(errors.as_slice(), [E::UnitMismatch { .. }]),
            "{wrong}: {errors:?}"
        );
    }
    assert!(column_with_unit("cooldown_seconds", "integer", "minutes").is_err());
    // a singular clock or calendar part names no duration and carries no unit
    for name in [
        "event_hour",
        "start_minute_of_day",
        "reset_day",
        "start_minute",
    ] {
        column_with_unit(name, "smallint", "").unwrap();
        for unit in ["minutes", "hours"] {
            let errors = column_with_unit(name, "smallint", unit).unwrap_err();
            assert!(
                matches!(errors.as_slice(), [E::UnitMismatch { .. }]),
                "{name} {unit}: {errors:?}"
            );
        }
    }
}

#[test]
fn only_a_number_needs_the_unit_its_name_shows() {
    // a flag or a text whose name has a unit word has no unit (14e `is_percent`)
    column_with_unit("is_percent", "boolean", "").unwrap();
    column_with_unit("duration_seconds", "text", "").unwrap();
    let errors = column_with_unit("is_percent", "boolean", "percent_x1").unwrap_err();
    assert!(
        matches!(errors.as_slice(), [E::UnitMismatch { .. }]),
        "{errors:?}"
    );
    // abbreviations are rejected whatever the type
    let errors = column_with_unit("is_pct", "boolean", "").unwrap_err();
    assert!(
        matches!(errors.as_slice(), [E::UnitAbbreviated { .. }]),
        "{errors:?}"
    );
}

#[test]
fn abbreviated_unit_words_are_rejected() {
    // K53: column names are fully written English words
    for (name, abbreviation, word) in [
        ("exp_pct", "pct", "percent"),
        ("ac_pct_bonus", "pct", "percent"),
        ("success_bp", "bp", "basis_points"),
        ("total_sec", "sec", "seconds"),
        ("cast_ms", "ms", "milliseconds"),
    ] {
        for unit in ["", "percent_x1", "sec"] {
            let errors = column_with_unit(name, "integer", unit).unwrap_err();
            assert_eq!(
                errors,
                [E::UnitAbbreviated {
                    column: s(name),
                    abbreviation,
                    word
                }],
                "{name} {unit}"
            );
        }
    }
    let message = E::UnitAbbreviated {
        column: s("exp_pct"),
        abbreviation: "pct",
        word: "percent",
    }
    .to_string();
    assert!(
        message.contains("`pct`") && message.contains("`percent`") && message.contains("K53"),
        "{message}"
    );
    // the abbreviation inside a longer word is no abbreviation
    column_with_unit("second_count", "integer", "").unwrap();
    column_with_unit("bpm", "integer", "").unwrap();
}

#[test]
fn a_known_unit_is_visible_in_the_name_and_belongs_to_a_number() {
    column_with_unit("duration", "integer", "unresolved").unwrap();
    column_with_unit("cast_seconds", "real", "sec").unwrap();
    for (name, ty, unit) in [
        ("duration", "integer", "sec"),
        ("duration", "text", "unresolved"),
        ("experience_percent", "real", "percent_x1"),
        ("success_basis_points", "real", "basis_points"),
    ] {
        let errors = column_with_unit(name, ty, unit).unwrap_err();
        assert!(
            matches!(errors.as_slice(), [E::UnitMismatch { .. }]),
            "{name} {ty} {unit}: {errors:?}"
        );
    }
}

#[test]
fn const_fits_the_type() {
    let column = |value: &str, ty: &str| {
        parse(&base_plus_column(&format!(
            "target = \"x\"\nconst = {value}\nty = \"{ty}\""
        )))
        .map(|m| m.columns.last().unwrap().value.clone())
    };
    for (value, ty, cell) in [
        ("32767", "smallint", Cell::SmallInt(i16::MAX)),
        ("-1", "integer", Cell::Integer(-1)),
        (
            "9007199254740993",
            "bigint",
            Cell::BigInt(9_007_199_254_740_993),
        ),
        ("0.5", "real", Cell::Real(0.5)),
        ("5736.9683", "real", Cell::Real(5736.9683)),
        ("2", "double precision", Cell::Double(2.0)),
        ("true", "boolean", Cell::Boolean(true)),
        ("\"\"", "text", Cell::Text(String::new())),
    ] {
        assert_eq!(
            column(value, ty),
            Ok(ValueSource::Const(cell)),
            "{value} {ty}"
        );
    }
    for (value, ty) in [
        ("32768", "smallint"),
        ("1.0", "integer"),
        ("\"1\"", "integer"),
        ("0.123456789012", "real"),
        ("inf", "double precision"),
        ("nan", "real"),
        ("9007199254740993", "double precision"),
        ("1", "boolean"),
        ("1", "text"),
        (r#""a\u0000b""#, "text"),
        ("2026-12-07T00:00:00Z", "text"),
        ("[1]", "integer"),
    ] {
        let errors = column(value, ty).unwrap_err();
        assert!(
            matches!(errors.as_slice(), [E::ConstMismatch { .. }]),
            "{value} {ty}: {errors:?}"
        );
    }
}

#[test]
fn null_reason_needs_a_nullable_column_and_a_text() {
    assert_only_error(
        &base_plus_column("target = \"x\"\nnull_reason = \"later\"\nty = \"integer\""),
        &E::NullReasonNotNullable { column: s("x") },
    );
    assert_only_error(
        &base_plus_column("target = \"x\"\nnull_reason = \" \"\nnullable = true\nty = \"integer\""),
        &E::Empty {
            what: s("column x: null_reason"),
        },
    );
}

// --- 6: exactly one value source, pseudo-sources ---------------------------------------------------

#[test]
fn exactly_one_value_source_is_needed() {
    for (rest, found) in [
        ("", 0),
        ("source = \"X\"\nconst = 1", 2),
        ("source = \"X\"\nnull_reason = \"y\"", 2),
        ("source = \"X\"\nconst = 1\nnull_reason = \"y\"", 3),
    ] {
        assert_only_error(
            &base_plus_column(&format!(
                "target = \"x\"\nty = \"integer\"\nnullable = true\n{rest}"
            )),
            &E::ValueSourceCount {
                column: s("x"),
                found,
            },
        );
    }
}

#[test]
fn pseudo_sources_are_known_and_typed() {
    let column = |ty: &str, source: &str| {
        base_plus_column(&format!(
            "target = \"x\"\nty = \"{ty}\"\nsource = \"{source}\""
        ))
    };
    assert_only_error(
        &column("text", "$file"),
        &E::UnknownPseudoSource {
            column: s("x"),
            source_name: s("$file"),
        },
    );
    assert_only_error(
        &column("text", "$line"),
        &E::PseudoSourceType {
            column: s("x"),
            source_name: "$line",
            needed: "smallint, integer or bigint",
        },
    );
    assert_only_error(
        &column("integer", "$status"),
        &E::PseudoSourceType {
            column: s("x"),
            source_name: "$status",
            needed: "text",
        },
    );
}

// --- 7: ignored, absent, block status ---------------------------------------------------------------

#[test]
fn ignored_keys_are_consistent() {
    for (ignored, expected) in [
        (
            "{ source = \"Num\", reason = \"x\" }",
            E::MappedAndIgnored {
                block: 1,
                key: s("Num"),
            },
        ),
        (
            "{ source = \"A\", reason = \"x\" }, { source = \"A\", reason = \"y\" }",
            E::KeyListedTwice {
                block: 1,
                key: s("A"),
            },
        ),
        (
            "{ source = \"$line\", reason = \"x\" }",
            E::ReservedSourceKey {
                block: 1,
                key: s("$line"),
            },
        ),
        (
            "{ source = \"A\", reason = \"\" }",
            E::Empty {
                what: s("source block 1: ignored A: reason"),
            },
        ),
    ] {
        assert_only_error(
            &base_with_block(&format!("ignored = [{ignored}]")),
            &expected,
        );
    }
}

#[test]
fn absent_keys_are_mapped_and_feed_only_nullable_columns() {
    for (absent, expected) in [
        (
            "\"Nope\"",
            E::AbsentNotMapped {
                block: 1,
                key: s("Nope"),
            },
        ),
        (
            "\"$status\"",
            E::ReservedSourceKey {
                block: 1,
                key: s("$status"),
            },
        ),
        (
            "\"strName\", \"strName\"",
            E::KeyListedTwice {
                block: 1,
                key: s("strName"),
            },
        ),
        (
            "\"Num\"",
            E::AbsentNotNullable {
                block: 1,
                key: s("Num"),
                column: s("thing_id"),
            },
        ),
    ] {
        assert_only_error(&base_with_block(&format!("absent = [{absent}]")), &expected);
    }
    let absent = base_with_block("absent = [\"strName\"]");
    parse(&absent).unwrap();
    // every column that reads the key must be nullable, not only one of them
    assert_only_error(
        &(absent + "\n[[column]]\ntarget = \"label2\"\nsource = \"strName\"\nty = \"text\"\n"),
        &E::AbsentNotNullable {
            block: 1,
            key: s("strName"),
            column: s("label2"),
        },
    );
}

#[test]
fn a_block_status_that_differs_needs_a_status_column_and_a_basis() {
    let observed = base_with_block("status = \"observed\"\nbasis = \"cache\"");
    assert_only_error(&observed, &E::StatusColumnMissing { block: 1 });
    let status_column =
        "\n[[column]]\ntarget = \"row_status\"\nsource = \"$status\"\nty = \"text\"\n";
    parse(&(observed.clone() + status_column)).unwrap();
    assert_only_error(
        &(observed.replace("\nbasis = \"cache\"", "") + status_column),
        &E::BasisMissing {
            what: s("source block 1"),
        },
    );
    // the same status needs neither
    parse(&base_with_block("status = \"verified\"")).unwrap();
}

// --- 8: texts -----------------------------------------------------------------------------------------

#[test]
fn empty_texts_and_missing_basis_are_rejected() {
    let empty = |what: &str| E::Empty { what: s(what) };
    assert_only_error(&base_with("\"RAM rows\"", "\"  \""), &empty("basis"));
    assert_only_error(
        &SCHEMA_ONLY.replace("SQLite ZONE_BONUS", ""),
        &empty("origin"),
    );
    assert_only_error(
        &base_with("\"THING\"", "\"\""),
        &empty("source block 1: table"),
    );
    assert_only_error(
        &base_with("\"Num\"", "\"\""),
        &empty("column thing_id: source"),
    );
    assert_only_error(
        &base_plus_column("target = \"x\"\nsource = \"X\"\nty = \"text\"\nstatus = \"guessed\""),
        &E::BasisMissing {
            what: s("column x"),
        },
    );
    assert_only_error(
        &base_plus_column("target = \"x\"\nsource = \"X\"\nty = \"text\"\nbasis = \"\""),
        &empty("column x: basis"),
    );
}

#[test]
fn all_errors_of_a_file_are_reported_together() {
    let text = base_with("[\"thing_id\"]", "[\"nope\"]").replace("\"THING\"", "\"\"");
    assert_eq!(parse(&text).unwrap_err().len(), 2);
}

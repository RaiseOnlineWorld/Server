//! Every static rule of `docs/data/mapping/_format.md` (section 8), each with its named error.
//! `table`: sections 1 to 3 and the directory; `columns`: sections 4 to 8.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]

use std::fs;
use std::path::Path;

use ro_import::ImportError;
use ro_import::extract::{ExtractContext, Extractor, ExtractorRegistry, ParamSpec};
use ro_import::mapping::{
    Duplicates, Kind, Mapping, MappingError as E, Param, SourceTable, Status, Unit, ValueSource,
    load_mappings, parse_mapping,
};
use ro_import::value::{Cell, ColumnType, Convert};

fn no_rows(_: &mut ExtractContext<'_>) -> Result<(), ImportError> {
    Ok(())
}

fn registry() -> ExtractorRegistry {
    ExtractorRegistry::builtin().with(Extractor {
        name: "test_explode",
        params: &[
            ParamSpec {
                name: "part",
                required: true,
            },
            ParamSpec {
                name: "depth",
                required: false,
            },
        ],
        run: no_rows,
    })
}

const BASE: &str = r#"
target = "content.thing"
kind = "imported"
status = "verified"
basis = "RAM rows"
key = ["thing_id"]

[[source]]
file = "live_ram_THING.jsonl"
table = "THING"

[[column]]
target = "thing_id"
source = "Num"
ty = "integer"

[[column]]
target = "label"
source = "strName"
ty = "text"
nullable = true
"#;

const SCHEMA_ONLY: &str = r#"
target = "content.zone_perk"
kind = "schema_only"
status = "verified"
basis = "structure only"
origin = "SQLite ZONE_BONUS"

[[column]]
target = "zone_id"
original = "nZoneNo"
ty = "smallint"
"#;

fn parse(text: &str) -> Result<Mapping, Vec<E>> {
    let stem = if text.contains("zone_perk") {
        "zone_perk"
    } else {
        "thing"
    };
    parse_mapping(stem, text, &registry())
}

/// `BASE` with one replacement; the replaced text must exist.
fn base_with(from: &str, to: &str) -> String {
    assert!(BASE.contains(from), "nothing to replace: {from}");
    BASE.replacen(from, to, 1)
}

/// `BASE` with more keys in its source block.
fn base_with_block(lines: &str) -> String {
    base_with("table = \"THING\"", &format!("table = \"THING\"\n{lines}"))
}

/// `BASE` with another column (appended at the end).
fn base_plus_column(column: &str) -> String {
    format!("{BASE}\n[[column]]\n{column}\n")
}

#[track_caller]
fn assert_error(text: &str, expected: &E) {
    let errors = parse(text).expect_err("the mapping must be rejected");
    assert!(
        errors.contains(expected),
        "expected {expected:?}, got {errors:?}"
    );
}

#[track_caller]
fn assert_only_error(text: &str, expected: &E) {
    let errors = parse(text).expect_err("the mapping must be rejected");
    assert_eq!(errors, std::slice::from_ref(expected));
}

#[track_caller]
fn assert_toml_error(text: &str, contains: &str) {
    let errors = parse(text).expect_err("the mapping must be rejected");
    match errors.as_slice() {
        [E::Toml(message)] => assert!(message.contains(contains), "{message}"),
        other => panic!("expected one Toml error, got {other:?}"),
    }
}

fn s(text: &str) -> String {
    text.to_owned()
}

mod columns;
mod ranges;
mod references;
mod registry;
mod table;

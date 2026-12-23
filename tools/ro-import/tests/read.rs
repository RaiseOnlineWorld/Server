//! Reading source rows: values, coverage, duplicates and pseudo-sources. No database is needed.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]

mod common;

use common::{Fixture, parse};
use ro_import::extract::ExtractorRegistry;
use ro_import::ident::TableName;
use ro_import::source::{IdMaps, SourceFacts, read_table};
use ro_import::value::Cell;
use ro_import::{CoverageProblem, ImportError};

const THING: &str = r#"
target = "content.thing"
kind = "imported"
status = "verified"
basis = "test"
key = ["thing_id"]

[[source]]
file = "thing.jsonl"
table = "THING"

[[column]]
target = "thing_id"
source = "Num"
ty = "integer"

[[column]]
target = "label"
source = "Name"
ty = "text"
nullable = true
"#;

type Rows = Vec<Vec<Cell>>;

fn read(fixture: &Fixture, mapping: &str) -> Result<(Rows, SourceFacts), ImportError> {
    read_with(fixture, mapping, &IdMaps::default())
}

fn read_with(
    fixture: &Fixture,
    mapping: &str,
    id_maps: &IdMaps,
) -> Result<(Rows, SourceFacts), ImportError> {
    let registry = ExtractorRegistry::builtin();
    let mut rows = Vec::new();
    let facts = read_table(
        &parse(mapping, &registry),
        &fixture.snapshot(),
        &registry,
        id_maps,
        &mut |row| {
            rows.push(row);
            Ok(())
        },
    )?;
    Ok((rows, facts))
}

fn read_thing(content: impl AsRef<[u8]>) -> Result<(Rows, SourceFacts), ImportError> {
    read(Fixture::new().file("thing.jsonl", content), THING)
}

fn with_block(lines: &str) -> String {
    THING.replace("table = \"THING\"", &format!("table = \"THING\"\n{lines}"))
}

fn text(t: &str) -> Cell {
    Cell::Text(t.to_owned())
}

#[track_caller]
fn row_error(result: Result<(Rows, SourceFacts), ImportError>) -> (String, usize, String, String) {
    match result {
        Err(ImportError::Row {
            file,
            line,
            path,
            msg,
            location: None,
        }) => (file, line, path, msg),
        other => panic!("expected a row error, got {other:?}"),
    }
}

#[track_caller]
fn coverage(result: Result<(Rows, SourceFacts), ImportError>) -> Vec<CoverageProblem> {
    match result {
        Err(ImportError::Coverage {
            table,
            block: 1,
            problems,
        }) if table == "content.thing" => problems,
        other => panic!("expected a coverage error, got {other:?}"),
    }
}

// --- values --------------------------------------------------------------------------------------

#[test]
fn rows_are_read_in_file_order_with_either_line_ending() {
    let (rows, facts) = read_thing(
        "{\"Num\":2,\"Name\":\"b\"}\r\n{\"Name\":\"\",\"Num\":1}\n{\"Num\":3,\"Name\":null}",
    )
    .unwrap();
    assert_eq!(
        rows,
        [
            [Cell::Integer(2), text("b")],
            [Cell::Integer(1), text("")],
            [Cell::Integer(3), Cell::Null],
        ]
    );
    assert_eq!((facts.rows, facts.collapsed), (3, 0));
}

#[test]
fn a_key_missing_in_one_row_is_null_only_for_a_nullable_column() {
    let (rows, _) = read_thing("{\"Num\":1,\"Name\":\"a\"}\n{\"Num\":2}\n").unwrap();
    assert_eq!(rows[1], [Cell::Integer(2), Cell::Null]);

    let error = row_error(read_thing("{\"Num\":1,\"Name\":\"a\"}\n{\"Name\":\"b\"}\n"));
    assert_eq!((error.1, error.2.as_str()), (2, "Num"));
    let error = row_error(read_thing("{\"Num\":null,\"Name\":\"a\"}\n"));
    assert_eq!((error.1, error.2.as_str()), (1, "Num"));
}

#[test]
fn a_bad_value_reports_file_line_key_and_message() {
    let (file, line, path, msg) = row_error(read_thing(
        "{\"Num\":1,\"Name\":\"a\"}\n{\"Num\":2,\"Name\":\"a\"}\n{\"Num\":2147483648,\"Name\":\"a\"}\n",
    ));
    assert_eq!(
        (file.as_str(), line, path.as_str()),
        ("thing.jsonl", 3, "Num")
    );
    assert!(
        msg.contains("2147483648") && msg.contains("out of range"),
        "{msg}"
    );
}

#[test]
fn broken_json_is_a_row_error() {
    for (content, line) in [
        ("{\"Num\":1,\"Name\":\"a\"}\n{\"Num\":1,\n", 2),
        ("[1]\n", 1),
        ("{\"Num\":1,\"Name\":\"a\"} x\n", 1),
        ("{\"Num\":01,\"Name\":\"a\"}\n", 1),
        ("{\"Num\":NaN,\"Name\":\"a\"}\n", 1),
    ] {
        assert_eq!(row_error(read_thing(content)).1, line, "{content}");
    }
}

#[test]
fn a_repeated_json_key_is_a_row_error_because_one_value_would_be_lost() {
    let (_, line, path, msg) = row_error(read_thing("{\"Num\":1,\"Name\":\"a\",\"Num\":2}\n"));
    assert_eq!((line, path.as_str()), (1, "Num"));
    assert!(msg.contains("twice"), "{msg}");
}

#[test]
fn invalid_utf8_is_reported_losslessly_with_its_key() {
    let (_, line, path, msg) = row_error(read_thing(
        b"{\"Num\":1,\"Name\":\"a\"}\n{\"Num\":2,\"Name\":\"k\xfd\xfel\"}\n",
    ));
    assert_eq!((line, path.as_str()), (2, "Name"));
    assert!(
        msg.contains(r"k\xfd\xfel") && msg.contains("UTF-8"),
        "{msg}"
    );
}

#[test]
fn nul_characters_and_lone_surrogates_are_row_errors() {
    for escape in [r"\u0000", r"\ud800", r"\udc00", r"\ud800\u0041"] {
        let (_, line, path, _) = row_error(read_thing(format!(
            "{{\"Num\":1,\"Name\":\"a{escape}\"}}\n"
        )));
        assert_eq!((line, path.as_str()), (1, "Name"), "{escape}");
    }
    let (rows, _) = read_thing(r#"{"Num":1,"Name":"\ud83d\ude00"}"#).unwrap();
    assert_eq!(rows[0][1], text("\u{1f600}"));
}

#[test]
fn a_nested_value_is_a_row_error_in_a_mapped_key_and_fine_in_an_ignored_one() {
    for nested in ["[1]", "{\"a\":1}", "[]"] {
        let (_, _, path, _) = row_error(read_thing(format!("{{\"Num\":1,\"Name\":{nested}}}\n")));
        assert_eq!(path, "Name");
    }
    let mut fixture = Fixture::new();
    fixture.file(
        "thing.jsonl",
        "{\"Num\":1,\"Name\":\"a\",\"_containers\":[1,{\"b\":2}]}\n",
    );
    let mapping = with_block("ignored = [{ source = \"_containers\", reason = \"list\" }]");
    assert_eq!(read(&fixture, &mapping).unwrap().0.len(), 1);
}

#[test]
fn two_columns_may_read_one_key_and_constants_fill_every_row() {
    let mapping = format!(
        "{THING}\n[[column]]\ntarget = \"num_again\"\nsource = \"Num\"\nty = \"bigint\"\n\
         [[column]]\ntarget = \"region\"\nconst = \"eu\"\nty = \"text\"\n\
         [[column]]\ntarget = \"max_hp\"\nnull_reason = \"later\"\nnullable = true\nty = \"integer\"\n"
    );
    let (rows, _) = read(
        Fixture::new().file("thing.jsonl", "{\"Num\":7,\"Name\":\"a\"}\n"),
        &mapping,
    )
    .unwrap();
    assert_eq!(
        rows,
        [[
            Cell::Integer(7),
            text("a"),
            Cell::BigInt(7),
            text("eu"),
            Cell::Null
        ]]
    );
}

// --- coverage --------------------------------------------------------------------------------------

#[test]
fn an_unmapped_key_in_any_row_is_a_coverage_error() {
    let problems = coverage(read_thing(
        "{\"Num\":1,\"Name\":\"a\"}\n{\"Num\":2,\"Name\":\"a\",\"Extra\":null}\n{\"Num\":3,\"Name\":\"a\",\"More\":1,\"Extra\":2}\n",
    ));
    let unmapped = |key: &str| CoverageProblem::UnmappedSourceColumn {
        file: "thing.jsonl".to_owned(),
        key: key.to_owned(),
    };
    assert_eq!(problems, [unmapped("Extra"), unmapped("More")]);
}

#[test]
fn a_mapped_key_in_no_row_is_a_coverage_error_not_a_column_of_nulls() {
    let missing = |key: &str| CoverageProblem::MissingSourceColumn {
        key: key.to_owned(),
    };
    assert_eq!(coverage(read_thing("{\"Num\":1}\n")), [missing("Name")]);
    // also for a column that is not nullable, where every row is a row error too
    assert_eq!(
        coverage(read_thing("{\"Name\":\"a\"}\n{\"Name\":\"b\"}\n")),
        [missing("Num")]
    );
    // a wrong spelling shows both sides
    assert_eq!(
        coverage(read_thing("{\"Num\":1,\"name\":\"a\"}\n")).len(),
        2
    );
}

#[test]
fn ignored_keys_may_be_missing_from_the_rows() {
    let mapping = with_block("ignored = [{ source = \"strNameYeni\", reason = \"never in RAM\" }]");
    let mut fixture = Fixture::new();
    read(
        fixture.file("thing.jsonl", "{\"Num\":1,\"Name\":\"a\"}\n"),
        &mapping,
    )
    .unwrap();
    read(
        fixture.file(
            "thing.jsonl",
            "{\"Num\":1,\"Name\":\"a\",\"strNameYeni\":\"x\"}\n",
        ),
        &mapping,
    )
    .unwrap();
}

#[test]
fn absent_keys_become_null_and_must_really_be_absent() {
    let mapping = with_block("absent = [\"Name\"]");
    let mut fixture = Fixture::new();
    let (rows, _) = read(fixture.file("thing.jsonl", "{\"Num\":1}\n"), &mapping).unwrap();
    assert_eq!(rows, [[Cell::Integer(1), Cell::Null]]);
    let problems = coverage(read(
        fixture.file("thing.jsonl", "{\"Num\":1}\n{\"Num\":2,\"Name\":null}\n"),
        &mapping,
    ));
    assert_eq!(
        problems,
        [CoverageProblem::AbsentKeyPresent {
            file: "thing.jsonl".to_owned(),
            key: "Name".to_owned()
        }]
    );
}

#[test]
fn a_source_key_with_a_dollar_sign_is_reserved() {
    let problems = coverage(read_thing("{\"Num\":1,\"Name\":\"a\",\"$line\":5}\n"));
    assert_eq!(
        problems,
        [CoverageProblem::ReservedSourceKey {
            file: "thing.jsonl".to_owned(),
            key: "$line".to_owned()
        }]
    );
}

#[test]
fn a_block_without_rows_is_an_error_even_next_to_a_full_one() {
    assert_eq!(coverage(read_thing("")), [CoverageProblem::EmptySource]);

    let mut fixture = Fixture::new();
    fixture
        .file("thing.jsonl", "{\"Num\":1,\"Name\":\"a\"}\n")
        .file("b.jsonl", "");
    let two = THING.replacen(
        "[[column]]",
        "[[source]]\nfile = \"b.jsonl\"\ntable = \"B\"\n\n[[column]]",
        1,
    );
    match read(&fixture, &two) {
        Err(ImportError::Coverage {
            block: 2, problems, ..
        }) => {
            assert_eq!(problems, [CoverageProblem::EmptySource]);
        }
        other => panic!("{other:?}"),
    }
    // an empty file within a block that has rows is fine
    let joined = THING.replace("\"thing.jsonl\"", "[\"thing.jsonl\", \"b.jsonl\"]");
    assert_eq!(read(&fixture, &joined).unwrap().0.len(), 1);
}

#[test]
fn coverage_is_checked_per_block() {
    // Name exists in the first block only and is not declared absent in the second.
    let mut fixture = Fixture::new();
    fixture
        .file("thing.jsonl", "{\"Num\":1,\"Name\":\"a\"}\n")
        .file("b.jsonl", "{\"Num\":2}\n");
    let block = "[[source]]\nfile = \"b.jsonl\"\ntable = \"B\"\n";
    let two = |extra: &str| THING.replacen("[[column]]", &format!("{block}{extra}\n[[column]]"), 1);
    assert!(matches!(
        read(&fixture, &two("")),
        Err(ImportError::Coverage { block: 2, .. })
    ));
    assert_eq!(
        read(&fixture, &two("absent = [\"Name\"]\n"))
            .unwrap()
            .0
            .len(),
        2
    );
}

#[test]
fn without_an_extractor_the_file_must_be_jsonl() {
    let mut fixture = Fixture::new();
    fixture.file("thing.json", "{\"Num\":1,\"Name\":\"a\"}");
    let result = read(&fixture, &THING.replace("thing.jsonl", "thing.json"));
    match result {
        Err(ImportError::Manifest(message)) => {
            assert!(
                message.contains("thing.json") && message.contains("extractor"),
                "{message}"
            );
        }
        other => panic!("{other:?}"),
    }
}

// --- pseudo-sources ----------------------------------------------------------------------------------

#[test]
fn line_numbers_continue_across_the_files_of_a_block_in_byte_order() {
    let mut fixture = Fixture::new();
    fixture
        .file("ext_2.jsonl", "{\"Name\":\"c\"}\n")
        .file("ext_10.jsonl", "{\"Name\":\"a\"}\n{\"Name\":\"b\"}\n");
    let mapping = THING
        .replace("\"thing.jsonl\"", "[\"ext_2.jsonl\", \"ext_1*.jsonl\"]")
        .replace("\"Num\"", "\"$line\"");
    assert_eq!(
        read(&fixture, &mapping).unwrap().0,
        [
            [Cell::Integer(1), text("a")],
            [Cell::Integer(2), text("b")],
            [Cell::Integer(3), text("c")],
        ]
    );
}

#[test]
fn status_is_the_status_of_the_block() {
    let mut fixture = Fixture::new();
    fixture
        .file("thing.jsonl", "{\"Num\":1,\"Name\":\"a\"}\n")
        .file("cache.jsonl", "{\"Num\":2,\"Name\":\"b\"}\n");
    let mapping = THING.replacen(
        "[[column]]",
        "[[source]]\nfile = \"cache.jsonl\"\ntable = \"THING\"\nstatus = \"observed\"\nbasis = \"page cache\"\n\n[[column]]",
        1,
    ) + "\n[[column]]\ntarget = \"row_status\"\nsource = \"$status\"\nty = \"text\"\n";
    let (rows, _) = read(&fixture, &mapping).unwrap();
    assert_eq!(rows[0][2], text("verified"));
    assert_eq!(rows[1][2], text("observed"));
}

#[test]
fn a_line_number_that_does_not_fit_its_column_is_a_row_error() {
    let content = "{\"Name\":\"a\"}\n".repeat(32_768);
    let mapping = THING
        .replace("\"Num\"", "\"$line\"")
        .replace("ty = \"integer\"", "ty = \"smallint\"");
    let (_, line, path, _) = row_error(read(Fixture::new().file("thing.jsonl", content), &mapping));
    assert_eq!((line, path.as_str()), (32_768, "$line"));
}

// --- duplicates --------------------------------------------------------------------------------------

const COLLAPSE: &str = "key = [\"thing_id\"]\nduplicates = \"collapse_identical\"";

fn collapsing(mapping: &str) -> String {
    mapping.replace("key = [\"thing_id\"]", COLLAPSE)
}

#[track_caller]
fn duplicate(result: Result<(Rows, SourceFacts), ImportError>) -> (String, String, String) {
    match result {
        Err(ImportError::DuplicateKey {
            key, first, second, ..
        }) => (key, first, second),
        other => panic!("expected a duplicate key, got {other:?}"),
    }
}

#[test]
fn a_repeated_key_is_an_error_by_default() {
    let (key, first, second) = duplicate(read_thing(
        "{\"Num\":5,\"Name\":\"a\"}\n{\"Num\":6,\"Name\":\"a\"}\n{\"Num\":5,\"Name\":\"a\"}\n",
    ));
    assert_eq!(key, "5");
    assert!(
        first.contains("thing.jsonl") && first.contains('1'),
        "{first}"
    );
    assert!(
        second.contains("thing.jsonl") && second.contains('3'),
        "{second}"
    );
}

#[test]
fn identical_rows_collapse_whatever_the_order_of_their_keys() {
    let (rows, facts) = read(
        Fixture::new().file(
            "thing.jsonl",
            "{\"Num\":5,\"Name\":\"a\"}\n{\"Name\":\"\\u0061\",\"Num\":5}\n{\"Num\":5,\"Name\":\"a\"}\n",
        ),
        &collapsing(THING),
    )
    .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!((facts.rows, facts.collapsed), (1, 2));
}

#[test]
fn rows_that_differ_anywhere_do_not_collapse() {
    let ignoring = collapsing(&with_block(
        "ignored = [{ source = \"X\", reason = \"r\" }, { source = \"_rowid\", reason = \"r\", may_differ = true }]",
    ));
    let pair = |a: &str, b: &str| {
        read(
            Fixture::new().file(
                "thing.jsonl",
                format!("{{\"Num\":5,{a}}}\n{{\"Num\":5,{b}}}\n"),
            ),
            &ignoring,
        )
    };
    // a mapped value
    duplicate(pair("\"Name\":\"a\"", "\"Name\":\"b\""));
    // an ignored value
    duplicate(pair("\"Name\":\"a\",\"X\":1", "\"Name\":\"a\",\"X\":2"));
    duplicate(pair("\"Name\":\"a\",\"X\":[1]", "\"Name\":\"a\",\"X\":[2]"));
    // a string is not the number, null is not a missing key
    duplicate(pair("\"Name\":\"a\",\"X\":1", "\"Name\":\"a\",\"X\":\"1\""));
    duplicate(pair("\"Name\":\"a\",\"X\":null", "\"Name\":\"a\""));
    duplicate(pair("\"Name\":\"a\"", "\"Name\":\"a\",\"X\":1"));
    // only a key marked may_differ is left out
    let (rows, _) = pair("\"Name\":\"a\",\"_rowid\":1", "\"Name\":\"a\",\"_rowid\":2").unwrap();
    assert_eq!(rows.len(), 1);
    let (rows, _) = pair("\"Name\":\"a\",\"_rowid\":1", "\"Name\":\"a\"").unwrap();
    assert_eq!(rows.len(), 1);
}

#[test]
fn the_same_key_in_two_blocks_is_always_an_error() {
    let mut fixture = Fixture::new();
    fixture
        .file("thing.jsonl", "{\"Num\":5,\"Name\":\"a\"}\n")
        .file("b.jsonl", "{\"Num\":5,\"Name\":\"a\"}\n");
    let two = collapsing(THING).replacen(
        "[[column]]",
        "[[source]]\nfile = \"b.jsonl\"\ntable = \"B\"\n\n[[column]]",
        1,
    );
    let (_, first, second) = duplicate(read(&fixture, &two));
    assert!(first.contains("thing.jsonl") && second.contains("b.jsonl"));
}

#[test]
fn a_composite_key_is_unique_as_a_whole() {
    let mapping = THING
        .replace("[\"thing_id\"]", "[\"thing_id\", \"label\"]")
        .replace("nullable = true", "");
    let mut fixture = Fixture::new();
    fixture.file(
        "thing.jsonl",
        "{\"Num\":1,\"Name\":\"a\"}\n{\"Num\":1,\"Name\":\"b\"}\n{\"Num\":11,\"Name\":\"\"}\n",
    );
    assert_eq!(read(&fixture, &mapping).unwrap().0.len(), 3);
    fixture.file(
        "thing.jsonl",
        "{\"Num\":1,\"Name\":\"a\"}\n{\"Num\":1,\"Name\":\"a\"}\n",
    );
    assert_eq!(duplicate(read(&fixture, &mapping)).0, "(1, a)");
}

#[test]
fn an_error_of_the_receiver_stops_the_reading() {
    let registry = ExtractorRegistry::builtin();
    let mut fixture = Fixture::new();
    fixture.file(
        "thing.jsonl",
        "{\"Num\":1,\"Name\":\"a\"}\n{\"Num\":2,\"Name\":\"a\"}\n",
    );
    let mut received = 0;
    let result = read_table(
        &parse(THING, &registry),
        &fixture.snapshot(),
        &registry,
        &IdMaps::default(),
        &mut |_| {
            received += 1;
            Err(ImportError::Internal("stop".to_owned()))
        },
    );
    assert!(matches!(result, Err(ImportError::Internal(_))));
    assert_eq!(received, 1);
}

// --- id_map ----------------------------------------------------------------------------------------

/// `THING` with a column `other_id` of type `ty` that resolves `Path` through `content.thing_map`.
fn with_id_map(ty: &str, nullable: bool) -> String {
    format!(
        "{THING}
[[column]]
target = \"other_id\"
source = \"Path\"
ty = \"{ty}\"
id_map = \"content.thing_map\"
nullable = {nullable}
"
    )
}

fn thing_map() -> IdMaps {
    IdMaps::default().with(
        &TableName::parse("content.thing_map").unwrap(),
        [
            ("/Game/A.A".to_owned(), 1),
            ("/Game/B.B".to_owned(), 70_000),
        ],
    )
}

#[test]
fn id_map_stores_the_id_of_the_exact_registry_value() {
    let mut fixture = Fixture::new();
    fixture.file(
        "thing.jsonl",
        "{\"Num\":1,\"Name\":\"a\",\"Path\":\"/Game/A.A\"}
{\"Num\":2,\"Name\":\"a\",\"Path\":\"/Game/B.B\"}
{\"Num\":3,\"Name\":\"a\",\"Path\":null}
",
    );
    let (rows, _) = read_with(&fixture, &with_id_map("integer", true), &thing_map()).unwrap();
    let ids: Vec<&Cell> = rows.iter().map(|r| &r[2]).collect();
    assert_eq!(
        ids,
        [&Cell::Integer(1), &Cell::Integer(70_000), &Cell::Null]
    );
}

#[test]
fn a_value_missing_from_the_registry_is_a_row_error() {
    for (path, line) in [
        ("\"/Game/C.C\"", 2),
        ("\"/game/a.a\"", 2),
        ("\" /Game/A.A\"", 2),
    ] {
        let mut fixture = Fixture::new();
        fixture.file(
            "thing.jsonl",
            format!(
                "{{\"Num\":1,\"Name\":\"a\",\"Path\":\"/Game/A.A\"}}
{{\"Num\":2,\"Name\":\"a\",\"Path\":{path}}}
"
            ),
        );
        let (file, at, key, msg) = row_error(read_with(
            &fixture,
            &with_id_map("integer", false),
            &thing_map(),
        ));
        assert_eq!(
            (file.as_str(), at, key.as_str()),
            ("thing.jsonl", line, "Path")
        );
        assert!(msg.contains("content.thing_map"), "{msg}");
    }
}

#[test]
fn id_map_needs_a_string_an_id_that_fits_and_a_loaded_registry() {
    let rows = |path: &str| {
        format!(
            "{{\"Num\":1,\"Name\":\"a\",\"Path\":{path}}}
"
        )
    };
    for (path, ty, nullable, needle) in [
        ("1", "integer", false, "string"),
        ("true", "integer", false, "string"),
        ("null", "integer", false, "not nullable"),
        ("\"/Game/B.B\"", "smallint", false, "70000"),
    ] {
        let mut fixture = Fixture::new();
        fixture.file("thing.jsonl", rows(path));
        let (_, _, key, msg) = row_error(read_with(
            &fixture,
            &with_id_map(ty, nullable),
            &thing_map(),
        ));
        assert_eq!(key, "Path");
        assert!(msg.contains(needle), "{path} {ty}: {msg}");
    }
    let mut fixture = Fixture::new();
    fixture.file("thing.jsonl", rows("\"/Game/A.A\""));
    match read_with(&fixture, &with_id_map("integer", false), &IdMaps::default()) {
        Err(ImportError::Internal(msg)) => assert!(msg.contains("content.thing_map"), "{msg}"),
        other => panic!("{other:?}"),
    }
}

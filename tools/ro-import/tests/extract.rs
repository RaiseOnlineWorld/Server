//! The extractor contract (`_format.md` section 4), proven with a small extractor of its own.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]

mod common;

use common::{Fixture, parse};
use ro_import::extract::{ExtractContext, Extractor, ExtractorRegistry, ParamSpec};
use ro_import::source::{IdMaps, SourceFacts, read_table};
use ro_import::value::{Cell, Scalar};
use ro_import::{CoverageProblem, ImportError};

/// One row per member of `Groups` of every line whose `Part` is the parameter. Names come from a second,
/// single-document file.
fn explode(ctx: &mut ExtractContext<'_>) -> Result<(), ImportError> {
    let part = ctx.text_param("part")?;
    ctx.drop_path("Look", "client-only appearance");
    ctx.drop_path("Groups[*].Debug.*", "developer notes");
    let names = ctx.document("names.json")?;
    for file in ctx.files() {
        if !file.ends_with(".jsonl") {
            continue;
        }
        ctx.for_each_line(&file, &mut |ctx, row| {
            if row.field("Part")?.scalar()? != Scalar::Text(part.clone()) {
                row.drop_with("belongs to another part");
                return Ok(());
            }
            let id = row.field("Id")?.scalar()?;
            for member in row.field("Groups")?.items()? {
                let member_id = member.field("Member")?.scalar()?;
                let name = match &member_id {
                    Scalar::Number(n) => match names.get(n)? {
                        Some(name) => name.scalar()?,
                        None => Scalar::Null,
                    },
                    _ => Scalar::Null,
                };
                ctx.emit(
                    member.place(),
                    vec![("Id", id.clone()), ("Member", member_id), ("Name", name)],
                )?;
            }
            Ok(())
        })?;
    }
    Ok(())
}

/// Reads only one of its files.
fn forgetful(ctx: &mut ExtractContext<'_>) -> Result<(), ImportError> {
    let names = ctx.document("names.json")?;
    for (key, value) in names.entries()? {
        let fields = vec![
            ("Id", Scalar::Text(key.clone())),
            ("Member", Scalar::integer(1)),
            ("Name", value.scalar()?),
        ];
        ctx.emit(value.place(), fields)?;
    }
    Ok(())
}

/// Emits the same field twice.
fn ambiguous(ctx: &mut ExtractContext<'_>) -> Result<(), ImportError> {
    let names = ctx.document("names.json")?;
    names.drop_with("not needed here");
    ctx.emit(
        names.place(),
        vec![("Id", Scalar::integer(1)), ("Id", Scalar::integer(2))],
    )
}

fn registry() -> ExtractorRegistry {
    const PART: &[ParamSpec] = &[ParamSpec {
        name: "part",
        required: true,
    }];
    ExtractorRegistry::builtin()
        .with(Extractor {
            name: "test_explode",
            params: PART,
            run: explode,
        })
        .with(Extractor {
            name: "test_forgetful",
            params: PART,
            run: forgetful,
        })
        .with(Extractor {
            name: "test_ambiguous",
            params: PART,
            run: ambiguous,
        })
}

const MAPPING: &str = r#"
target = "content.member"
kind = "imported"
status = "verified"
basis = "test"
key = ["group_id", "member_id"]

[[source]]
file = ["groups.jsonl", "names.json"]
no_table_reason = "nested document"
extractor = "test_explode"
params = { part = "a" }

[[column]]
target = "group_id"
source = "Id"
ty = "integer"

[[column]]
target = "member_id"
source = "Member"
ty = "bigint"

[[column]]
target = "label"
source = "Name"
ty = "text"
nullable = true

[[column]]
target = "source_row"
source = "$line"
ty = "integer"
"#;

const NAMES: &str = "{\n  \"9007199254740993\": \"x\",\n  \"2\": \"y\"\n}\n";
const GROUPS: &str = concat!(
    r#"{"Id":1,"Part":"a","Look":{"Mesh":"m","Deep":[1,{"z":2}]},"Groups":[{"Member":9007199254740993,"Debug":{"n":1}},{"Member":2}]}"#,
    "\n",
    r#"{"Id":7,"Part":"b","Whatever":[1,2]}"#,
    "\n",
    r#"{"Id":3,"Part":"a","Groups":[]}"#,
    "\n",
    r#"{"Id":4,"Part":"a","Groups":[{"Member":5}]}"#,
    "\n",
);

fn fixture(groups: &str) -> Fixture {
    let mut fixture = Fixture::new();
    fixture
        .file("groups.jsonl", groups)
        .file("names.json", NAMES);
    fixture
}

fn read(fixture: &Fixture, mapping: &str) -> Result<(Vec<Vec<Cell>>, SourceFacts), ImportError> {
    let registry = registry();
    let mut rows = Vec::new();
    let facts = read_table(
        &parse(mapping, &registry),
        &fixture.snapshot(),
        &registry,
        &IdMaps::default(),
        &mut |row| {
            rows.push(row);
            Ok(())
        },
    )?;
    Ok((rows, facts))
}

#[test]
fn extracted_rows_are_mapped_like_jsonl_rows_and_numbered() {
    let (rows, facts) = read(&fixture(GROUPS), MAPPING).unwrap();
    let row = |group, member, name: Option<&str>, line| {
        vec![
            Cell::Integer(group),
            Cell::BigInt(member),
            name.map_or(Cell::Null, |n| Cell::Text(n.to_owned())),
            Cell::Integer(line),
        ]
    };
    assert_eq!(
        rows,
        [
            row(1, 9_007_199_254_740_993, Some("x"), 1),
            row(1, 2, Some("y"), 2),
            row(4, 5, None, 3),
        ]
    );
    assert_eq!(facts.rows, 3);
    // the dropped list names every path with its reason and how often it was dropped
    let dropped: Vec<(&str, &str, u64)> = facts
        .dropped
        .iter()
        .map(|d| (d.path.as_str(), d.reason, d.count))
        .collect();
    assert_eq!(
        dropped,
        [
            ("$", "belongs to another part", 1),
            ("Groups[*].Debug.*", "developer notes", 1),
            ("Look", "client-only appearance", 1),
        ]
    );
}

#[test]
fn an_input_path_that_is_neither_used_nor_dropped_is_an_error() {
    for (addition, path) in [
        ("\"New\":1", "New"),
        ("\"New\":null", "New"),
        ("\"New\":{\"a\":[{\"b\":1},{\"b\":2}]}", "New.a[*].b"),
        ("\"New\":[]", "New"),
        ("\"New\":{}", "New"),
    ] {
        let groups = GROUPS.replacen("\"Id\":4,", &format!("\"Id\":4,{addition},"), 1);
        match read(&fixture(&groups), MAPPING) {
            Err(ImportError::UnknownInputPath {
                extractor,
                file,
                paths,
            }) => {
                assert_eq!(extractor, "test_explode");
                assert_eq!(file, "groups.jsonl");
                assert_eq!(paths, [path], "{addition}");
            }
            other => panic!("{addition}: {other:?}"),
        }
    }
    // inside a list member, next to used and dropped values
    let groups = GROUPS.replace("{\"Member\":2}", "{\"Member\":2,\"Weight\":3}");
    assert!(matches!(
        read(&fixture(&groups), MAPPING),
        Err(ImportError::UnknownInputPath { paths, .. }) if paths == ["Groups[*].Weight"]
    ));
}

#[test]
fn unused_values_of_a_single_document_are_found_at_the_end() {
    let mut fixture = fixture(GROUPS);
    fixture.file(
        "names.json",
        NAMES.replace("\"2\": \"y\"", "\"2\": \"y\", \"77\": \"z\""),
    );
    assert!(matches!(
        read(&fixture, MAPPING),
        Err(ImportError::UnknownInputPath { file, paths, .. }) if file == "names.json" && paths == ["77"]
    ));
}

#[test]
fn a_row_error_names_the_line_and_the_place_in_the_document() {
    let groups = GROUPS.replace("{\"Member\":5}", "{\"Member\":0},{\"Member\":\"five\"}");
    match read(&fixture(&groups), MAPPING) {
        Err(ImportError::Row {
            file,
            line,
            location,
            path,
            ..
        }) => {
            assert_eq!((file.as_str(), line), ("groups.jsonl", 4));
            assert_eq!(location.as_deref(), Some("$.Groups[1]"));
            assert_eq!(path, "Member");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn wrong_shapes_and_missing_fields_are_row_errors_of_the_extractor() {
    for (from, to, at) in [
        ("\"Groups\":[{\"Member\":5}]", "\"Groups\":5", "$.Groups"),
        (
            "\"Groups\":[{\"Member\":5}]",
            "\"Groups\":[5]",
            "$.Groups[0]",
        ),
        (
            "\"Groups\":[{\"Member\":5}]",
            "\"Groups\":[{}]",
            "$.Groups[0]",
        ),
        ("\"Id\":4", "\"Id\":[4]", "$.Id"),
        ("\"Id\":4", "\"Id\":\"\\ud800\"", "$.Id"),
        ("\"Id\":4", "\"Id\":4,\"Id\":5", "$"),
    ] {
        match read(&fixture(&GROUPS.replace(from, to)), MAPPING) {
            Err(ImportError::Row { line, location, .. }) => {
                assert_eq!((line, location.as_deref()), (4, Some(at)), "{to}");
            }
            other => panic!("{to}: {other:?}"),
        }
    }
}

#[test]
fn coverage_looks_at_the_output_fields_only() {
    let mapping = MAPPING.replace("source = \"Name\"", "source = \"Nam\"");
    match read(&fixture(GROUPS), &mapping) {
        Err(ImportError::Coverage { problems, .. }) => assert_eq!(
            problems,
            [
                CoverageProblem::UnmappedSourceColumn {
                    file: "groups.jsonl".to_owned(),
                    key: "Name".to_owned()
                },
                CoverageProblem::MissingSourceColumn {
                    key: "Nam".to_owned()
                },
            ]
        ),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_missing_input_file_is_an_error() {
    let mapping = MAPPING.replace("[\"groups.jsonl\", \"names.json\"]", "\"groups.jsonl\"");
    match read(&fixture(GROUPS), &mapping) {
        Err(ImportError::Extractor { extractor, problem }) => {
            assert_eq!(extractor, "test_explode");
            assert!(problem.contains("names.json"), "{problem}");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_input_file_that_was_not_read_is_an_error() {
    match read(
        &fixture(GROUPS),
        &MAPPING.replace("test_explode", "test_forgetful"),
    ) {
        Err(ImportError::Extractor { problem, .. }) => {
            assert!(problem.contains("groups.jsonl"), "{problem}");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_field_emitted_twice_is_an_error() {
    let mapping = MAPPING
        .replace("test_explode", "test_ambiguous")
        .replace("[\"groups.jsonl\", \"names.json\"]", "\"names.json\"");
    match read(&fixture(GROUPS), &mapping) {
        Err(ImportError::Extractor { problem, .. }) => assert!(problem.contains("Id"), "{problem}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_same_input_gives_the_same_rows_in_the_same_order() {
    let first = read(&fixture(GROUPS), MAPPING).unwrap();
    assert!(!first.0.is_empty());
    assert_eq!(first, read(&fixture(GROUPS), MAPPING).unwrap());
}

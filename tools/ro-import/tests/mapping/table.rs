//! The table, its kind and its source blocks; loading a directory.

use super::*;

#[test]
fn every_example_of_the_format_document_is_valid() {
    let doc = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/data/mapping/_format.md"),
    )
    .unwrap();
    let mut checked = 0;
    for block in doc.split("```toml\n").skip(1) {
        let text = block.split("```").next().unwrap();
        let target = text.split('"').nth(1).unwrap();
        let stem = target.split('.').nth(1).unwrap();
        let mapping =
            parse_mapping(stem, text, &registry()).unwrap_or_else(|e| panic!("{stem}: {e:?}"));
        assert_eq!(mapping.target.to_string(), target);
        checked += 1;
    }
    assert!(checked >= 3, "only {checked} examples found");
}

#[test]
fn a_minimal_mapping_is_read_completely() {
    let mapping = parse(BASE).unwrap();
    assert_eq!(mapping.kind, Kind::Imported);
    assert_eq!(mapping.key, ["thing_id"]);
    assert_eq!(mapping.duplicates, Duplicates::Error);
    assert_eq!(mapping.sources.len(), 1);
    assert_eq!(mapping.sources[0].files, ["live_ram_THING.jsonl"]);
    assert_eq!(mapping.sources[0].table, SourceTable::Client(s("THING")));
    assert_eq!(mapping.columns[0].ty, ColumnType::Integer);
    assert_eq!(
        mapping.columns[0].value,
        ValueSource::Key {
            name: s("Num"),
            convert: Convert::None
        }
    );
    assert!(!mapping.columns[0].nullable && mapping.columns[1].nullable);
}

#[test]
fn all_optional_keys_are_accepted_together() {
    let text = r#"
target = "content.thing"
kind = "imported"
status = "verified"
basis = "RAM rows"
key = ["thing_id", "ext_no"]
duplicates = "collapse_identical"

[[source]]
file = ["live_ram_A_*.jsonl", "live_ram_B.jsonl"]
no_table_reason = "not a client table"
absent = ["Weight"]

[[source.ignored]]
source = "_rowid"
reason = "page cache artefact"
may_differ = true

[[source]]
file = "pcache_A.jsonl"
table = "A"
extractor = "test_explode"
params = { part = "a", depth = 2 }
status = "observed"
basis = "page cache"

[[column]]
target = "thing_id"
source = "Num"
ty = "integer"

[[column]]
target = "ext_no"
source = "Ext"
ty = "smallint"
enum = "ExtKinds"

[[column]]
target = "weight"
source = "Weight"
ty = "real"
nullable = true

[[column]]
target = "drop_percent"
source = "DropPercent"
ty = "smallint"
unit = "percent_x1"
status = "guessed"
basis = "unit inferred"
note = "free text"

[[column]]
target = "delay_milliseconds"
source = "Delay"
ty = "bigint"
convert = "str_to_int"
unit = "ms"

[[column]]
target = "duration"
source = "Duration"
ty = "integer"
unit = "unresolved"

[[column]]
target = "is_rare"
source = "Rare"
ty = "boolean"
convert = "int_to_bool"

[[column]]
target = "row_status"
source = "$status"
ty = "text"

[[column]]
target = "source_row"
source = "$line"
ty = "integer"

[[column]]
target = "region"
const = "global"
ty = "text"

[[column]]
target = "max_hp"
null_reason = "observed from the official server later"
nullable = true
ty = "integer"
"#;
    let m = parse(text).unwrap();
    assert_eq!(m.duplicates, Duplicates::CollapseIdentical);
    assert_eq!(m.sources[0].files.len(), 2);
    assert_eq!(m.sources[0].status, Status::Verified);
    assert!(m.sources[0].ignored[0].may_differ);
    assert_eq!(m.sources[1].status, Status::Observed);
    assert_eq!(m.sources[1].params["depth"], Param::Integer(2));
    let column = |name: &str| m.columns.iter().find(|c| c.target == name).unwrap();
    assert_eq!(column("drop_percent").unit, Some(Unit::PercentX1));
    assert_eq!(column("drop_percent").status, Status::Guessed);
    assert_eq!(column("weight").status, Status::Verified);
    assert_eq!(column("row_status").value, ValueSource::Status);
    assert_eq!(column("source_row").value, ValueSource::Line);
    assert_eq!(
        column("region").value,
        ValueSource::Const(Cell::Text(s("global")))
    );
    assert!(matches!(
        column("max_hp").value,
        ValueSource::AlwaysNull { .. }
    ));
    // the status of the table in its document: the weakest of columns and source blocks
    assert_eq!(m.weakest_status(), Status::Guessed);
}

#[test]
fn weakest_status_also_looks_at_the_source_blocks() {
    let text = base_with_block("status = \"observed\"\nbasis = \"cache\"")
        + "\n[[column]]\ntarget = \"row_status\"\nsource = \"$status\"\nty = \"text\"\n";
    let m = parse(&text).unwrap();
    assert!(m.columns.iter().all(|c| c.status == Status::Verified));
    assert_eq!(m.weakest_status(), Status::Observed);
}

#[test]
fn non_imported_kinds_accept_the_wider_types_and_original_names() {
    let text = r#"
target = "game.thing"
kind = "dynamic"
status = "guessed"
basis = "design"
origin = "none"

[[column]]
target = "thing_id"
ty = "uuid"

[[column]]
target = "created_at"
ty = "timestamptz"

[[column]]
target = "payload"
original = "Blob"
ty = "bytea"

[[column]]
target = "extra"
ty = "jsonb"
nullable = true
"#;
    let m = parse(text).unwrap();
    assert_eq!(m.columns[1].ty, ColumnType::TimestampTz);
    assert_eq!(
        m.columns[2].value,
        ValueSource::NotImported {
            original: Some(s("Blob"))
        }
    );
    assert!(m.key.is_empty() && m.sources.is_empty());
}

// --- 1: TOML -------------------------------------------------------------------------------------

#[test]
fn toml_syntax_errors_unknown_keys_and_wrong_types_are_rejected() {
    assert_toml_error("target = ", "");
    assert_toml_error(&format!("colour = 1\n{BASE}"), "colour");
    assert_toml_error(&base_with("table = ", "tabel = "), "tabel");
    assert_toml_error(
        &base_plus_column("target = \"x\"\nsource = \"X\"\nty = \"text\"\nnulable = true"),
        "nulable",
    );
    assert_toml_error(
        &base_with_block("ignored = [{ source = \"a\", reason = \"b\", why = 1 }]"),
        "why",
    );
    assert_toml_error(&base_with("[\"thing_id\"]", "\"thing_id\""), "");
    assert_toml_error(&base_with("\"verified\"", "\"certain\""), "certain");
    assert_toml_error(&base_with("\"imported\"", "\"import\""), "import");
    assert_toml_error(&base_with("basis = \"RAM rows\"", ""), "basis");
}

// --- 2: target -----------------------------------------------------------------------------------

#[test]
fn target_must_be_a_valid_table_named_like_the_file() {
    for bad in ["thing", "public.thing", "content.Thing", "content.thing;x"] {
        assert_error(
            &base_with("content.thing", bad),
            &E::TargetInvalid { target: s(bad) },
        );
    }
    assert_only_error(
        &base_with("content.thing", "content.other"),
        &E::TargetNotFileName {
            target: s("content.other"),
            stem: s("thing"),
        },
    );
}

#[test]
fn imported_lives_in_content_and_dynamic_in_game() {
    assert_error(
        &base_with("content.thing", "game.thing"),
        &E::KindNotInSchema {
            kind: Kind::Imported,
            target: s("game.thing"),
        },
    );
    assert_only_error(
        &SCHEMA_ONLY.replace("schema_only", "dynamic"),
        &E::KindNotInSchema {
            kind: Kind::Dynamic,
            target: s("content.zone_perk"),
        },
    );
    // server_owned and schema_only are fine in both schemas
    for (kind, schema) in [
        ("server_owned", "content"),
        ("server_owned", "game"),
        ("schema_only", "game"),
    ] {
        let text = SCHEMA_ONLY
            .replace("schema_only", kind)
            .replace("content.zone", &format!("{schema}.zone"));
        parse(&text).unwrap();
    }
}

#[test]
fn the_import_bookkeeping_tables_are_no_targets() {
    for table in ["import_meta", "build_info"] {
        let text = BASE.replace("content.thing", &format!("content.{table}"));
        let errors = parse_mapping(table, &text, &registry()).unwrap_err();
        assert_eq!(
            errors,
            [E::TargetReserved {
                target: format!("content.{table}")
            }]
        );
    }
}

// --- 3: elements per kind, source blocks ----------------------------------------------------------

#[test]
fn imported_needs_key_source_and_columns_and_has_no_origin() {
    let required = |element: &str| E::RequiredForKind {
        element: s(element),
        kind: Kind::Imported,
    };
    assert_only_error(&base_with("key = [\"thing_id\"]", ""), &required("key"));
    assert_only_error(
        &base_with("key = [\"thing_id\"]", "key = []"),
        &required("key"),
    );
    let without_source = base_with(
        "[[source]]\nfile = \"live_ram_THING.jsonl\"\ntable = \"THING\"\n",
        "",
    );
    assert_only_error(&without_source, &required("source"));
    let without_columns = BASE.split("[[column]]").next().unwrap();
    assert_error(without_columns, &required("column"));
    assert_only_error(
        &base_with("status =", "origin = \"x\"\nstatus ="),
        &E::NotAllowedForKind {
            element: s("origin"),
            kind: Kind::Imported,
        },
    );
    assert_only_error(
        &base_plus_column("target = \"x\"\nsource = \"X\"\nty = \"text\"\noriginal = \"X\""),
        &E::NotAllowedForKind {
            element: s("column x: original"),
            kind: Kind::Imported,
        },
    );
}

#[test]
fn other_kinds_need_an_origin_and_forbid_import_elements() {
    let not_allowed = |element: &str| E::NotAllowedForKind {
        element: s(element),
        kind: Kind::SchemaOnly,
    };
    assert_only_error(
        &SCHEMA_ONLY.replace("origin = \"SQLite ZONE_BONUS\"\n", ""),
        &E::RequiredForKind {
            element: s("origin"),
            kind: Kind::SchemaOnly,
        },
    );
    for (line, element) in [
        ("key = [\"zone_id\"]", "key"),
        ("duplicates = \"error\"", "duplicates"),
        ("source = [{ file = \"a.jsonl\", table = \"A\" }]", "source"),
    ] {
        let text = SCHEMA_ONLY.replace("\norigin =", &format!("\n{line}\norigin ="));
        assert_only_error(&text, &not_allowed(element));
    }
    for (line, element) in [
        ("source = \"$line\"", "column zone_id: source"),
        ("const = 1", "column zone_id: const"),
        ("null_reason = \"x\"", "column zone_id: null_reason"),
        ("convert = \"none\"", "column zone_id: convert"),
    ] {
        assert_only_error(&format!("{SCHEMA_ONLY}{line}\n"), &not_allowed(element));
    }
}

#[test]
fn a_block_names_a_client_table_or_a_reason_but_not_both() {
    let wrong = E::TableOrReason { block: 1 };
    assert_only_error(&base_with("table = \"THING\"", ""), &wrong);
    assert_only_error(&base_with_block("no_table_reason = \"x\""), &wrong);
    parse(&base_with("table = \"THING\"", "no_table_reason = \"x\"")).unwrap();
}

#[test]
fn extractor_and_params_are_checked_against_the_registry() {
    assert_only_error(
        &base_with_block("params = { part = \"a\" }"),
        &E::ParamsWithoutExtractor { block: 1 },
    );
    assert_only_error(
        &base_with_block("extractor = \"nope\""),
        &E::UnknownExtractor {
            block: 1,
            name: s("nope"),
        },
    );
    assert_only_error(
        &base_with_block("extractor = \"test_explode\"\nparams = { part = \"a\", size = 1 }"),
        &E::UnknownParam {
            block: 1,
            extractor: s("test_explode"),
            param: s("size"),
        },
    );
    assert_only_error(
        &base_with_block("extractor = \"test_explode\""),
        &E::MissingParam {
            block: 1,
            extractor: s("test_explode"),
            param: s("part"),
        },
    );
    assert_only_error(
        &base_with_block("extractor = \"test_explode\"\nparams = { part = [1] }"),
        &E::ParamNotScalar {
            block: 1,
            param: s("part"),
        },
    );
}

#[test]
fn file_patterns_stay_inside_the_snapshot() {
    for bad in [
        "",
        "/etc/x.jsonl",
        "C:/x.jsonl",
        "../x.jsonl",
        "data/../x.jsonl",
        "data//x.jsonl",
        "./x.jsonl",
        r"data\\x.jsonl",
        "da*a/x.jsonl",
        "manifest.toml",
    ] {
        let errors = parse(&base_with("live_ram_THING.jsonl", bad)).unwrap_err();
        assert!(
            matches!(errors.as_slice(), [E::FilePattern { block: 1, .. }]),
            "{bad}: {errors:?}"
        );
    }
    let errors = parse(&base_with("\"live_ram_THING.jsonl\"", "[]")).unwrap_err();
    assert!(
        matches!(errors.as_slice(), [E::FilePattern { .. }]),
        "{errors:?}"
    );
    parse(&base_with("live_ram_THING.jsonl", "data/q/live_*_T*.jsonl")).unwrap();
}

// --- directory -------------------------------------------------------------------------------------------

#[test]
fn a_directory_is_loaded_in_name_order_without_underscore_files() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("zone_perk.toml"), SCHEMA_ONLY).unwrap();
    fs::write(dir.path().join("thing.toml"), BASE).unwrap();
    fs::write(dir.path().join("_format.toml"), "not a mapping").unwrap();
    fs::write(dir.path().join("_format.md"), "text").unwrap();
    let names: Vec<String> = load_mappings(dir.path(), &registry())
        .unwrap()
        .iter()
        .map(|m| m.target.to_string())
        .collect();
    assert_eq!(names, ["content.thing", "content.zone_perk"]);
}

#[test]
fn problems_of_all_files_are_collected_with_their_file_names() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("a.toml"), "x = 1").unwrap();
    fs::write(dir.path().join("b.toml"), BASE).unwrap();
    match load_mappings(dir.path(), &registry()) {
        Err(ImportError::Mapping(problems)) => {
            let files: Vec<&str> = problems.iter().map(|p| p.file.as_str()).collect();
            assert_eq!(files, ["a.toml", "b.toml"]);
        }
        other => panic!("{other:?}"),
    }
}

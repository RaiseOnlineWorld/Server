//! Kind `registry` and the column key `id_map` (`_format.md` sections 1 and 5).

use super::*;

const REGISTRY: &str = r#"
target = "content.thing_map"
kind = "registry"
status = "verified"
basis = "design"
origin = "none"

[[column]]
target = "thing_id"
ty = "integer"

[[column]]
target = "thing_path"
original = "AssetPath"
ty = "text"
"#;

fn parse_registry(text: &str) -> Result<Mapping, Vec<E>> {
    parse_mapping("thing_map", text, &registry())
}

/// An imported column that resolves `Path` through `content.thing_map`, with more lines.
fn id_map_column(lines: &str) -> String {
    base_plus_column(&format!(
        "target = \"other_thing_id\"\nsource = \"Path\"\nty = \"integer\"\nid_map = \"content.thing_map\"\n{lines}"
    ))
}

#[test]
fn a_registry_documents_its_columns_like_the_other_non_imported_kinds() {
    let m = parse_registry(REGISTRY).unwrap();
    assert_eq!(m.kind, Kind::Registry);
    assert_eq!(m.kind.to_string(), "registry");
    assert_eq!(m.origin.as_deref(), Some("none"));
    assert!(m.key.is_empty() && m.sources.is_empty());
    assert_eq!(
        m.columns[1].value,
        ValueSource::NotImported {
            original: Some(s("AssetPath"))
        }
    );
}

#[test]
fn a_registry_lives_in_content_needs_an_origin_and_forbids_import_elements() {
    let errors = parse_registry(&REGISTRY.replace("content.", "game.")).unwrap_err();
    assert_eq!(
        errors,
        [E::KindNotInSchema {
            kind: Kind::Registry,
            target: s("game.thing_map")
        }]
    );
    let errors = parse_registry(&REGISTRY.replace("origin = \"none\"\n", "")).unwrap_err();
    assert_eq!(
        errors,
        [E::RequiredForKind {
            element: s("origin"),
            kind: Kind::Registry
        }]
    );
    for (line, element) in [
        ("key = [\"thing_id\"]", "key"),
        ("duplicates = \"error\"", "duplicates"),
        ("source = [{ file = \"a.jsonl\", table = \"A\" }]", "source"),
    ] {
        let text = REGISTRY.replace("\norigin =", &format!("\n{line}\norigin ="));
        assert_eq!(
            parse_registry(&text).unwrap_err(),
            [E::NotAllowedForKind {
                element: s(element),
                kind: Kind::Registry
            }],
            "{element}"
        );
    }
    for (line, element) in [
        ("source = \"Path\"", "column thing_path: source"),
        (
            "id_map = \"content.thing_map\"",
            "column thing_path: id_map",
        ),
    ] {
        assert_eq!(
            parse_registry(&format!("{REGISTRY}{line}\n")).unwrap_err(),
            [E::NotAllowedForKind {
                element: s(element),
                kind: Kind::Registry
            }],
            "{element}"
        );
    }
}

#[test]
fn id_map_is_read_on_an_imported_integer_column_with_a_source() {
    for ty in ["smallint", "integer", "bigint"] {
        let text = id_map_column("nullable = true").replace(
            "ty = \"integer\"\nid_map",
            &format!("ty = \"{ty}\"\nid_map"),
        );
        let m = parse(&text).unwrap();
        let column = m.columns.last().unwrap();
        assert_eq!(
            column.id_map.as_ref().map(ToString::to_string).as_deref(),
            Some("content.thing_map"),
            "{ty}"
        );
        assert_eq!(
            column.value,
            ValueSource::Key {
                name: s("Path"),
                convert: Convert::None
            }
        );
    }
    assert_eq!(parse(BASE).unwrap().columns[0].id_map, None);
}

#[test]
fn id_map_excludes_const_null_reason_convert_enum_and_other_types() {
    let mismatch = |reason: &'static str| E::IdMapMismatch {
        column: s("other_thing_id"),
        reason,
    };
    for convert in ["none", "str_to_int"] {
        assert_only_error(
            &id_map_column(&format!("convert = \"{convert}\"")),
            &mismatch("an id is looked up, never converted"),
        );
    }
    assert_only_error(
        &id_map_column("enum = \"Kinds\""),
        &mismatch("an id is no enum value"),
    );
    assert_only_error(
        &id_map_column("").replace("ty = \"integer\"\nid_map", "ty = \"text\"\nid_map"),
        &mismatch("the id needs an integer type"),
    );
    assert_only_error(
        &id_map_column("").replace("source = \"Path\"", "source = \"$line\""),
        &mismatch("a pseudo-source is no registry value"),
    );
    assert_only_error(
        &id_map_column("").replace("source = \"Path\"", "const = 1"),
        &mismatch("only a column with a `source` is looked up"),
    );
    assert_only_error(
        &id_map_column("nullable = true").replace("source = \"Path\"", "null_reason = \"later\""),
        &mismatch("only a column with a `source` is looked up"),
    );
    for registry in ["thing_map", "game.thing_map", "content.Thing", ""] {
        assert_only_error(
            &id_map_column("").replace("\"content.thing_map\"", &format!("\"{registry}\"")),
            &mismatch("it must name a table `content.<table>`"),
        );
    }
}

#[test]
fn id_map_must_name_a_registry_mapping_of_the_directory() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("thing.toml"), id_map_column("")).unwrap();
    fs::write(dir.path().join("thing_map.toml"), REGISTRY).unwrap();
    let names: Vec<String> = load_mappings(dir.path(), &registry())
        .unwrap()
        .iter()
        .map(|m| m.target.to_string())
        .collect();
    assert_eq!(names, ["content.thing", "content.thing_map"]);

    let not_registry = E::IdMapNotRegistry {
        column: s("other_thing_id"),
        registry: s("content.thing_map"),
    };
    // a mapping of another kind
    fs::write(
        dir.path().join("thing_map.toml"),
        REGISTRY.replace("\"registry\"", "\"server_owned\""),
    )
    .unwrap();
    match load_mappings(dir.path(), &registry()) {
        Err(ImportError::Mapping(problems)) => {
            assert_eq!(problems.len(), 1, "{problems:?}");
            assert_eq!(problems[0].file, "thing.toml");
            assert_eq!(problems[0].error, not_registry);
        }
        other => panic!("{other:?}"),
    }
    // no mapping at all
    fs::remove_file(dir.path().join("thing_map.toml")).unwrap();
    match load_mappings(dir.path(), &registry()) {
        Err(ImportError::Mapping(problems)) => {
            assert_eq!(problems.len(), 1, "{problems:?}");
            assert_eq!(problems[0].error, not_registry);
        }
        other => panic!("{other:?}"),
    }
}

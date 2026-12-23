//! Duplicates and overrides: the findings that come from reading several files and layers.

mod common;

use common::{META, b, class, errors, fx, handles, load_files, opcode};
use ro_codegen::generate::generate_to_string;
use ro_codegen::model::Location;
use ro_codegen::{Severity, ValidationError as E, load, validate};

fn at(file: &str, line: usize) -> Location {
    Location {
        file: file.into(),
        line,
    }
}

#[test]
fn duplicate_opcode_across_files_is_error() {
    let found = validate(&load(&fx("dup-opcode"), &b("x")).unwrap());
    let locations = found
        .iter()
        .find_map(|e| match e {
            E::Duplicate {
                kind: "tcp_opcode",
                key,
                locations,
            } if key == "0x12" => Some(locations),
            _ => None,
        })
        .unwrap();
    assert_eq!(locations[..], [at("tcp/a.toml", 1), at("tcp/b.toml", 1)]);
    assert!(found.iter().any(|e| e.severity() == Severity::Error));
}

#[test]
fn duplicates_within_one_file_are_errors_for_records_and_nested_entries() {
    let two = |s: &str| format!("{s}{s}");
    let cases = [
        (
            two(&format!("[[fact]]\nkey = \"k\"\nvalue = 1\n{META}")),
            "fact",
            "k",
            vec![at("a.toml", 1), at("a.toml", 6)],
        ),
        (
            class("", &two("{ name = \"f\", type = \"bool\" },")),
            "rep_field",
            "C/f",
            vec![at("a.toml", 1)],
        ),
        (
            opcode("", &two("{ name = \"f\", type = \"u8\" },")),
            "tcp_field",
            "0x10/- s2c/f",
            vec![at("a.toml", 1)],
        ),
    ];
    for (file, kind, key, locations) in cases {
        let want = E::Duplicate {
            kind,
            key: key.into(),
            locations,
        };
        assert!(
            errors(&[("a.toml", &file)]).contains(&want),
            "{want}: {:?}",
            errors(&[("a.toml", &file)])
        );
    }
}

#[test]
fn messages_with_equal_sub_id_and_direction_are_duplicates() {
    let message = |id: &str| {
        format!(
            "[[opcode.sub_opcodes]]\nsub_id = {id}\ndirection = \"c2s\"\nname = \"m{id}\"\n{META}"
        )
    };
    let opcode = format!("[[opcode]]\nid = 1\nname = \"o\"\ngroup = \"g\"\n{META}");
    let found = errors(&[(
        "a.toml",
        &format!("{opcode}{}{}", message("1"), message("0x01")),
    )]);
    assert!(
        matches!(&found[..], [E::Duplicate { kind: "tcp_message", key, .. }] if key == "0x01/0x01 c2s"),
        "{found:?}"
    );
}

#[test]
fn duplicates_within_the_layer_are_errors_but_base_plus_layer_is_not() {
    let base = class("", r#"{ name = "f", type = "bool" }"#);
    let layer =
        format!("[[class]]\nname = \"C\"\n{META}fields = [{{ name = \"f\", handle = 1 }}]\n");
    assert_eq!(
        errors(&[("a.toml", &base), ("builds/x/a.toml", &layer)]),
        []
    );
    assert_eq!(
        errors(&[
            ("a.toml", &base),
            ("builds/x/a.toml", &layer),
            ("builds/x/b.toml", &layer)
        ]),
        [E::Duplicate {
            kind: "udp_class",
            key: "C".into(),
            locations: vec![at("builds/x/a.toml", 1), at("builds/x/b.toml", 1)],
        }]
    );
}

#[test]
fn numbers_that_must_be_unique_are_checked_across_keys() {
    let nmt = |name: &str| format!("[[nmt]]\nid = 4\nname = \"{name}\"\n{META}");
    assert_eq!(
        errors(&[("a.toml", &nmt("A")), ("b.toml", &nmt("B"))]),
        [E::Duplicate {
            kind: "nmt_id",
            key: "4".into(),
            locations: vec![at("a.toml", 1), at("b.toml", 1)],
        }]
    );
    let rpc =
        |name: &str, key: &str| format!("[[rpc]]\nclass = \"C\"\nname = \"{name}\"\n{key}\n{META}");
    let base = ["A", "B"].map(|n| rpc(n, "direction = \"s2c\"")).concat();
    let layer = ["A", "B"].map(|n| rpc(n, "index = 2")).concat();
    let found = errors(&[("a.toml", &base), ("builds/x/a.toml", &layer)]);
    assert!(
        matches!(&found[..], [E::Duplicate { kind: "rpc_index", key, .. }] if key == "C 2"),
        "{found:?}"
    );
    let base = class(
        "",
        r#"{ name = "f", type = "bool" }, { name = "g", type = "bool" }"#,
    );
    let layer = handles(&["f", "g"]).replace("handle = 2", "handle = 1");
    let found = errors(&[("a.toml", &base), ("builds/x/l.toml", &layer)]);
    assert_eq!(
        found,
        [E::Duplicate {
            kind: "rep_handle",
            key: "C 1".into(),
            locations: vec![at("a.toml", 1), at("builds/x/l.toml", 1)],
        }]
    );
    let op = |id: u8| format!("[[opcode]]\nid = {id}\nname = \"o\"\ngroup = \"g\"\n{META}");
    let found = errors(&[("a.toml", &op(1)), ("b.toml", &op(2))]);
    assert!(
        matches!(&found[..], [E::Duplicate { kind: "tcp_opcode_name", key, .. }] if key == "o"),
        "{found:?}"
    );
}

#[test]
fn override_without_base_is_error() {
    let found = validate(&load(&fx("dangling-class"), &b("x")).unwrap());
    assert!(
        found.contains(&E::DanglingOverride {
            kind: "udp_class",
            key: "Pawn".into(),
            location: at("builds/x/udp/actor.toml", 1),
        }),
        "{found:?}"
    );
}

#[test]
fn nested_override_without_base_is_error() {
    let base = class("", r#"{ name = "f", type = "bool" }"#);
    let layer =
        format!("\n[[class]]\nname = \"C\"\n{META}fields = [{{ name = \"g\", handle = 1 }}]\n");
    let files = [("a.toml", &*base), ("builds/x/a.toml", &*layer)];
    assert_eq!(
        errors(&files),
        [E::DanglingOverride {
            kind: "rep_field",
            key: "C/g".into(),
            location: at("builds/x/a.toml", 2),
        }]
    );
    // It is not added to the class either.
    assert_eq!(load_files(&files).unwrap().udp_classes[0].fields.len(), 1);
}

#[test]
fn message_names_are_unique_within_an_opcode() {
    let message = |direction: &str, name: &str| {
        format!("[[opcode.sub_opcodes]]\ndirection = \"{direction}\"\nname = \"{name}\"\n{META}")
    };
    let file = |a: &str, b: &str| {
        let op = format!("[[opcode]]\nid = 1\nname = \"o\"\ngroup = \"g\"\n{META}");
        format!("{op}{}{}", message("s2c", a), message("c2s", b))
    };
    assert_eq!(errors(&[("a.toml", &file("say", "say_request"))]), []);
    assert_eq!(
        errors(&[("a.toml", &file("say", "say"))]),
        [E::Duplicate {
            kind: "tcp_message_name",
            key: "0x01 say".into(),
            locations: vec![at("a.toml", 1)],
        }]
    );
}

#[test]
fn values_that_vary_by_build_are_errors_in_the_base() {
    let fields = r#"{ name = "f", type = "bool", handle = 3 }, { name = "g", type = "bool" }"#;
    let base = format!(
        "{}[[rpc]]\nclass = \"C\"\nname = \"R\"\nindex = 2\ndirection = \"s2c\"\n{META}",
        class("checksum = 1\nnet_field_count = 9", fields)
    );
    let finding = |kind, key: &str, values: &[&str], line| E::BuildValueInBase {
        kind,
        key: key.into(),
        values: values.iter().map(|v| (*v).into()).collect(),
        location: at("a.toml", line),
    };
    assert_eq!(
        errors(&[("a.toml", &base)]),
        [
            finding(
                "udp_class",
                "C",
                &["checksum", "net_field_count", "fields/f/handle"],
                1
            ),
            finding("rpc", "C.R", &["index"], 9)
        ]
    );
}

#[test]
fn catalog_files_directly_in_the_builds_directory_are_errors() {
    let base = class("", "");
    let found = errors(&[
        ("a.toml", &base),
        ("builds/stray.toml", "not even toml"),
        ("builds/README", "fine"),
        ("builds/y/a.toml", "another build, not read"),
    ]);
    assert_eq!(
        found,
        [E::FileOutsideLayer {
            file: "builds/stray.toml".into()
        }]
    );
}

/// Opcode 0x10 with the messages `kept` and `gone` (sub-opcodes 1 and 2), each with the fields `a`
/// and `b`.
fn two_messages() -> String {
    let message = |id: u8, name: &str| {
        format!(
            "[[opcode.sub_opcodes]]\nsub_id = {id}\ndirection = \"s2c\"\nname = \"{name}\"\n{META}\
             fields = [{{ name = \"a\", type = \"u8\" }}, {{ name = \"b\", type = \"u16\" }}]\n"
        )
    };
    format!(
        "[[opcode]]\nid = 0x10\nname = \"op\"\ngroup = \"g\"\n{META}{}{}",
        message(1, "kept"),
        message(2, "gone")
    )
}

/// The layer that removes the message `gone` and the field `b` of `kept`.
fn removing_layer() -> String {
    format!(
        "[[opcode]]\nid = 0x10\n{META}\
         [[opcode.sub_opcodes]]\nsub_id = 1\ndirection = \"s2c\"\n{META}\
         fields = [{{ name = \"b\", removed = true }}]\n\
         [[opcode.sub_opcodes]]\nsub_id = 2\ndirection = \"s2c\"\nremoved = true\n{META}"
    )
}

#[test]
fn a_layer_removes_messages_and_fields() {
    let (base, layer) = (two_messages(), removing_layer());
    let files = [("a.toml", &*base), ("builds/x/a.toml", &*layer)];
    assert_eq!(errors(&files), []);
    let catalog = load_files(&files).unwrap();
    let messages = &catalog.tcp[0].sub_opcodes;
    let names: Vec<_> = messages.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["kept"]);
    let fields: Vec<_> = messages[0].fields.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(fields, ["a"]);
    // Without the layer both are there: the base is what the other builds have.
    let all = load_files(&[("a.toml", &*base), ("builds/x/b.toml", "")]).unwrap();
    assert_eq!(all.tcp[0].sub_opcodes.len(), 2);
    assert_eq!(all.tcp[0].sub_opcodes[0].fields.len(), 2);
}

#[test]
fn a_removed_record_is_not_generated() {
    let (base, layer) = (two_messages(), removing_layer());
    let generated = |layer: &str| {
        let catalog = load_files(&[("a.toml", &*base), ("builds/x/a.toml", layer)]).unwrap();
        let files = generate_to_string(&catalog).unwrap();
        files.rust.into_values().collect::<String>()
    };
    let without_layer = generated("");
    assert!(
        without_layer.contains("struct Gone") && without_layer.contains("struct Kept"),
        "vacuum guard: the generated names of the two messages"
    );
    let with_layer = generated(&layer);
    assert!(with_layer.contains("struct Kept"));
    assert!(!with_layer.contains("struct Gone"));
}

#[test]
fn a_layer_removes_a_whole_record() {
    let base = class("", r#"{ name = "f", type = "bool" }"#);
    let layer = format!("[[class]]\nname = \"C\"\nremoved = true\n{META}");
    let files = [("a.toml", &*base), ("builds/x/a.toml", &*layer)];
    assert_eq!(errors(&files), []);
    assert_eq!(load_files(&files).unwrap().udp_classes, []);
}

#[test]
fn removing_what_is_not_there_is_an_error() {
    let base = class("", r#"{ name = "f", type = "bool" }"#);
    let layer = format!(
        "[[class]]\nname = \"C\"\n{META}fields = [{{ name = \"g\", removed = true }}]\n\
         [[class]]\nname = \"D\"\nremoved = true\n{META}"
    );
    let found = errors(&[("a.toml", &base), ("builds/x/a.toml", &layer)]);
    let dangling = |kind, key: &str, line| E::DanglingOverride {
        kind,
        key: key.into(),
        location: at("builds/x/a.toml", line),
    };
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(
        found.contains(&dangling("rep_field", "C/g", 1)),
        "{found:?}"
    );
    assert!(found.contains(&dangling("udp_class", "D", 6)), "{found:?}");
}

#[test]
fn a_removal_holds_nothing_else() {
    let base = class("", r#"{ name = "f", type = "bool" }"#);
    let load_error = |layer: String| {
        load_files(&[("a.toml", &base), ("builds/x/a.toml", &layer)])
            .unwrap_err()
            .to_string()
    };
    let with_value = load_error(format!(
        "[[class]]\nname = \"C\"\nremoved = true\nchecksum = 1\n{META}"
    ));
    assert!(
        with_value.contains("`checksum` has no effect"),
        "{with_value}"
    );
    let not_true = load_error(format!("[[class]]\nname = \"C\"\nremoved = false\n{META}"));
    assert!(not_true.contains("can only be `true`"), "{not_true}");
    // In the base it is an unknown key: a base record that does not exist is simply not written.
    let in_base = class("removed = true", "");
    assert!(load_files(&[("a.toml", &in_base)]).is_err());
}

/// `absent = true`: the member stays in the struct, nothing of it is written or read.
#[test]
fn an_absent_field_stays_in_the_struct_and_off_the_wire() {
    let base = two_messages();
    let absent = |field: &str| {
        format!(
            "[[opcode]]\nid = 0x10\n{META}\
             [[opcode.sub_opcodes]]\nsub_id = 1\ndirection = \"s2c\"\n{META}\
             fields = [{{ name = \"{field}\", absent = true }}]\n"
        )
    };
    let generated = |layer: &str| {
        let catalog = load_files(&[("a.toml", &*base), ("builds/x/a.toml", layer)]).unwrap();
        let files = generate_to_string(&catalog).unwrap();
        files.rust.into_values().collect::<String>()
    };
    let (with, without) = (generated(""), generated(&absent("b")));
    assert!(
        with.contains("reader.u16(\"Kept.b\")"),
        "vacuum guard: {with}"
    );
    assert!(without.contains("pub b: u16"));
    assert!(!without.contains("\"Kept.b\""));
    assert_eq!(
        without.matches("let x = &self.b;").count(),
        with.matches("let x = &self.b;").count() - 1
    );
    // The base cannot say it: what a build lacks is said by its layer (R-PROTO-11).
    let in_base = base.replacen("name = \"b\", type", "name = \"b\", absent = true, type", 1);
    let found = errors(&[("a.toml", &in_base)]);
    assert!(
        matches!(&found[..], [E::BuildValueInBase { .. }]),
        "{found:?}"
    );
}

/// The same for a replicated property: it needs no handle, and the class keeps its codec.
#[test]
fn an_absent_property_needs_no_handle() {
    let base = class(
        "",
        r#"{ name = "f", type = "bool" }, { name = "g", type = "u8" }"#,
    );
    let layer = format!(
        "[[class]]\nname = \"C\"\n{META}fields = [{{ name = \"f\", handle = 1 }}, \
         {{ name = \"g\", absent = true }}]\n"
    );
    let files = [("a.toml", &*base), ("builds/x/a.toml", &*layer)];
    let catalog = load_files(&files).unwrap();
    assert!(
        !validate(&catalog)
            .iter()
            .any(|f| matches!(f, E::MissingHandle { .. }))
    );
    let text: String = generate_to_string(&catalog)
        .unwrap()
        .rust
        .into_values()
        .collect();
    assert!(text.contains("pub struct CRep") && text.contains("pub g:"));
    assert!(!text.contains("self.g.get("), "never written");
    assert!(!text.contains("self.g.is_dirty()"), "never pending");
}

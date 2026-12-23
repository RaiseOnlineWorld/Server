//! Names that cannot become Rust identifiers, or collide after conversion, are errors.

mod common;

use common::{META, errors, opcode};
use ro_codegen::ValidationError as E;

#[track_caller]
fn assert_identifier_error(file: &str, want: &str) {
    let found = errors(&[("a.toml", file)]);
    assert!(
        found
            .iter()
            .any(|e| matches!(e, E::InvalidIdentifier { reason, .. } if reason.contains(want))),
        "want an identifier error with {want:?}, got {found:?}"
    );
}

#[test]
fn field_names_that_are_no_identifiers_are_errors() {
    assert_identifier_error(&opcode("", r#"{ name = "_", type = "u8" }"#), "no letters");
    assert_identifier_error(
        &opcode("", r#"{ name = "self", type = "u8" }"#),
        "keyword `self`",
    );
    assert_identifier_error(
        &opcode("", r#"{ name = "Type", type = "u8" }"#),
        "keyword `type`",
    );
}

#[test]
fn field_names_that_collide_after_conversion_are_errors() {
    let fields = r#"{ name = "fooBar", type = "u8" }, { name = "foo_bar", type = "u8" }"#;
    assert_identifier_error(&opcode("", fields), "`foo_bar`");
    let nested = r#"{ name = "s", type = "struct:S", fields = [
        { name = "aB", type = "u8" }, { name = "a_b", type = "u8" } ] }"#;
    assert_identifier_error(&opcode("", nested), "`a_b`");
}

#[test]
fn message_names_get_a_suffix_but_must_not_take_reserved_names() {
    let twice = format!(
        "[[opcode]]\nid = 1\nname = \"a\"\ngroup = \"g\"\n{META}\
         [[opcode.sub_opcodes]]\ndirection = \"s2c\"\nname = \"ping\"\n{META}\n\
         [[opcode]]\nid = 2\nname = \"b\"\ngroup = \"g\"\n{META}\
         [[opcode.sub_opcodes]]\ndirection = \"s2c\"\nname = \"ping\"\n{META}"
    );
    assert_eq!(errors(&[("a.toml", &twice)]), []);
    let reserved = format!(
        "[[opcode]]\nid = 1\nname = \"a\"\ngroup = \"g\"\n{META}\
         [[opcode.sub_opcodes]]\ndirection = \"s2c\"\nname = \"tcp_message\"\n{META}"
    );
    assert_identifier_error(&reserved, "`TcpMessage`");
    let keyword = format!(
        "[[opcode]]\nid = 1\nname = \"a\"\ngroup = \"g\"\n{META}\
         [[opcode.sub_opcodes]]\ndirection = \"s2c\"\nname = \"self\"\n{META}"
    );
    assert_identifier_error(&keyword, "keyword `Self`");
}

#[test]
fn enum_names_and_value_names_must_stay_apart() {
    let enums = format!(
        "[[enum]]\nname = \"foo_bar\"\n{META}values = []\n\
         [[enum]]\nname = \"FooBar\"\n{META}values = []\n"
    );
    assert_identifier_error(&enums, "`FooBar`");
    let values = format!(
        "[[enum]]\nname = \"E\"\n{META}\
         values = [{{ name = \"a_b\", value = 0 }}, {{ name = \"aB\", value = 1 }}]\n"
    );
    assert_identifier_error(&values, "`AB`");
    let empty = format!("[[enum]]\nname = \"E\"\n{META}values = [{{ name = \"_\", value = 0 }}]\n");
    assert_identifier_error(&empty, "no letters");
}

#[test]
fn classes_rpcs_params_and_facts_must_stay_apart() {
    let classes = format!(
        "[[class]]\nname = \"Foo_C\"\npath = \"/a\"\n{META}\n\
         [[class]]\nname = \"FooC\"\npath = \"/b\"\n{META}"
    );
    assert_identifier_error(&classes, "`FOO_C`");
    let rpcs = format!(
        "[[rpc]]\nclass = \"C\"\nname = \"doIt\"\ndirection = \"s2c\"\n{META}\n\
         [[rpc]]\nclass = \"C\"\nname = \"do_it\"\ndirection = \"s2c\"\n{META}"
    );
    assert_identifier_error(&rpcs, "`DoIt`");
    let param = format!(
        "[[rpc]]\nclass = \"C\"\nname = \"R\"\ndirection = \"s2c\"\n{META}\
         params = [{{ name = \"Type\", type = \"u8\" }}]\n"
    );
    assert_identifier_error(&param, "keyword `type`");
    let facts = format!(
        "[[fact]]\nkey = \"a.b\"\nvalue = 1\n{META}\n[[fact]]\nkey = \"a_b\"\nvalue = 2\n{META}"
    );
    assert_identifier_error(&facts, "`A_B`");
}

#[test]
fn the_mini_catalog_has_valid_identifiers() {
    let found: Vec<_> = ro_codegen::validate(&common::mini())
        .into_iter()
        .filter(|e| matches!(e, E::InvalidIdentifier { .. }))
        .collect();
    assert_eq!(found, []);
}

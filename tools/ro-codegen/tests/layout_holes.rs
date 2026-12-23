//! Layouts that validation must reject because no exact codec can be derived from them.

mod common;

use common::{META, assert_invalid, errors, opcode};
use ro_codegen::ValidationError as E;

/// An enum `E` with the values 0 and 1, to be put next to an opcode.
const ENUM: &str = "[[enum]]\nname = \"E\"\nsource = \"t\"\nstatus = \"verified\"\n\
                    values = [{ name = \"zero\", value = 0 }, { name = \"one\", value = 1 }]\n";

fn with_enum(file: &str) -> String {
    format!("{ENUM}\n{file}")
}

#[test]
fn one_field_cannot_be_both_length_and_inflated_length() {
    let fields = r#"{ name = "n", type = "u16" },
        { name = "z", type = "zlib_message", len = { field = "n" }, inflated_len = "n" }"#;
    assert_invalid(&opcode("", fields), "z", "both");
}

#[test]
fn a_constant_must_fit_its_length_field() {
    let long = "ab".repeat(300);
    let fields = format!(
        r#"{{ name = "n", type = "u8" }},
        {{ name = "b", type = "bytes", len = {{ field = "n" }}, const = {{ hex = "{long}" }} }}"#
    );
    assert_invalid(&opcode("", &fields), "b", "300 bytes");
    let fits = r#"{ name = "n", type = "u8" },
        { name = "b", type = "bytes", len = { field = "n" }, const = { hex = "abcd" } }"#;
    assert_eq!(errors(&[("a.toml", &opcode("", fits))]), []);
}

#[test]
fn a_member_cannot_test_the_byte_length_of_a_struct() {
    // Its own struct: the length depends on whether the member is there.
    let own = r#"{ name = "n", type = "u8" },
        { name = "s", type = "struct:S", len = { field = "n" }, fields = [
            { name = "x", type = "u8", cond = "n > 1" } ] }"#;
    assert_invalid(&opcode("", own), "s.x", "byte length");
    // Another struct, from inside a sized one: two such structs could depend on each other.
    let other = r#"{ name = "m", type = "u8" },
        { name = "t", type = "struct:T", len = { field = "m" }, fields = [{ name = "y", type = "u8" }] },
        { name = "n", type = "u8" },
        { name = "s", type = "struct:S", len = { prefix = "u8" }, fields = [
            { name = "x", type = "u8", cond = "m > 1" } ] }"#;
    assert_invalid(&opcode("", other), "s.x", "byte length");
    // Outside of sized structs a byte length can be tested.
    let outside = r#"{ name = "m", type = "u8" },
        { name = "x", type = "u8", cond = "m > 1" },
        { name = "t", type = "struct:T", len = { field = "m" }, fields = [{ name = "y", type = "u8" }] }"#;
    assert_eq!(errors(&[("a.toml", &opcode("", outside))]), []);
}

#[test]
fn array_elements_cannot_be_empty() {
    for element in [
        r#"{ name = "o", type = "u8", cond = "k == 1" }"#,
        r#"{ name = "b", type = "bytes", len = { fixed = 0 } }"#,
        r#"{ name = "l", type = "u8", cond = "k == 1" },
           { name = "b", type = "bytes", len = { field = "l" }, cond = "k == 1" }"#,
    ] {
        let fields = format!(
            r#"{{ name = "k", type = "u8" }}, {{ name = "c", type = "u8" }},
            {{ name = "a", type = "array:A", len = {{ field = "c" }}, fields = [{element}] }}"#
        );
        let found = errors(&[("a.toml", &opcode("", &fields))]);
        assert!(
            found
                .iter()
                .any(|e| matches!(e, E::InvalidLayout { field, reason, .. }
                if field == "a" && reason.contains("zero bytes"))),
            "{element}: {found:?}"
        );
    }
    let ok = r#"{ name = "c", type = "u8" },
        { name = "a", type = "array:A", len = { field = "c" }, fields = [
            { name = "l", type = "u8" }, { name = "b", type = "bytes", len = { field = "l" } } ] }"#;
    assert_eq!(errors(&[("a.toml", &opcode("", ok))]), []);
}

#[test]
fn a_condition_must_name_exactly_one_visible_field() {
    let shadowed = r#"{ name = "k", type = "u8" },
        { name = "s", type = "struct:S", fields = [
            { name = "k", type = "u8" }, { name = "x", type = "u8", cond = "k == 1" } ] }"#;
    assert_invalid(&opcode("", shadowed), "s.x", "more than one field");
    // The same name in a list that the condition cannot see is fine.
    let apart = r#"{ name = "s", type = "struct:S", fields = [{ name = "k", type = "u8" }] },
        { name = "k", type = "u8" }, { name = "x", type = "u8", cond = "k == 1" }"#;
    assert_eq!(errors(&[("a.toml", &opcode("", apart))]), []);
}

#[test]
fn constants_and_when_values_must_be_values_of_the_enum() {
    let constant = r#"{ name = "r", type = "u8", enum = "E", const = { int = 9 } }"#;
    let found = errors(&[("a.toml", &with_enum(&opcode("", constant)))]);
    assert!(
        matches!(&found[..], [E::InvalidLayout { field, reason, .. }]
            if field == "r" && reason.contains("not a value of `E`")),
        "{found:?}"
    );
    let when = opcode(
        "when = \"k == 7\"",
        r#"{ name = "k", type = "u8", enum = "E" }"#,
    );
    let found = errors(&[("a.toml", &with_enum(&when))]);
    assert!(
        found
            .iter()
            .any(|e| matches!(e, E::InvalidLayout { reason, .. }
            if reason.contains("not a value of `E`"))),
        "{found:?}"
    );
    let ok = opcode(
        "when = \"k == 1\"",
        r#"{ name = "k", type = "u8", enum = "E" }"#,
    );
    assert_eq!(errors(&[("a.toml", &with_enum(&ok))]), []);
}

#[test]
fn a_length_field_cannot_carry_an_enum() {
    let fields = r#"{ name = "n", type = "u8", enum = "E" },
        { name = "b", type = "bytes", len = { field = "n" } }"#;
    let found = errors(&[("a.toml", &with_enum(&opcode("", fields)))]);
    assert!(
        matches!(&found[..], [E::InvalidLayout { field, reason, .. }]
            if field == "b" && reason.contains("enum")),
        "{found:?}"
    );
}

#[test]
fn replicated_array_elements_cannot_be_empty() {
    let file = format!(
        "[[struct]]\nname = \"Nothing\"\n{META}fields = []\n\n\
         [[rpc]]\nclass = \"C\"\nname = \"R\"\ndirection = \"s2c\"\n{META}\
         params = [{{ name = \"List\", type = \"array:struct:Nothing\" }}]\n"
    );
    let found = errors(&[("a.toml", &file)]);
    assert!(
        found
            .iter()
            .any(|e| matches!(e, E::InvalidLayout { field, reason, .. }
            if field == "List" && reason.contains("zero bits"))),
        "{found:?}"
    );
}

//! Checks that a codec can be derived from a TCP layout.

mod common;

use common::{META, assert_invalid, errors, load_files, opcode, warnings};
use ro_codegen::ValidationError as E;
use ro_codegen::model::{ConstPolicy, Encoding, FieldConst};

#[test]
fn length_and_condition_fields_must_come_earlier_in_scope() {
    let ok = r#"{ name = "n", type = "u8" },
        { name = "list", type = "array:A", len = { field = "n" }, fields = [
            { name = "x", type = "u8", cond = "n > 1" }, { name = "y", type = "u8" } ] }"#;
    assert_eq!(errors(&[("a.toml", &opcode("", ok))]), []);
    for (fields, want) in [
        // declared later
        (
            r#"{ name = "s", type = "bytes", len = { field = "n" } }, { name = "n", type = "u8" }"#,
            "field n",
        ),
        (
            r#"{ name = "x", type = "u8", cond = "n == 1" }, { name = "n", type = "u8" }"#,
            "field n",
        ),
        // itself
        (r#"{ name = "x", type = "u8", cond = "x == 1" }"#, "field x"),
        // inside an earlier struct, so not visible
        (
            r#"{ name = "s", type = "struct:S", fields = [{ name = "n", type = "u8" }] },
               { name = "x", type = "u8", cond = "n == 1" }"#,
            "field n",
        ),
    ] {
        let found = errors(&[("a.toml", &opcode("", fields))]);
        assert!(
            matches!(&found[..], [E::UnknownReference { target, .. }] if target == want),
            "{fields}: {found:?}"
        );
    }
}

#[test]
fn contradictory_tcp_layouts_are_errors() {
    for (fields, field, reason) in [
        (
            r#"{ name = "s", type = "string", encoding = "utf8" }"#,
            "s",
            "needs `len`",
        ),
        (r#"{ name = "s", type = "bytes" }"#, "s", "needs `len`"),
        (
            r#"{ name = "x", type = "u8", len = { fixed = 1 } }"#,
            "x",
            "no `len`",
        ),
        (
            r#"{ name = "x", type = "fstring", len = "rest" }"#,
            "x",
            "no `len`",
        ),
        (
            r#"{ name = "s", type = "struct:S" }"#,
            "s",
            "needs `fields`",
        ),
        (
            r#"{ name = "a", type = "array:A", len = { fixed = 2 } }"#,
            "a",
            "needs `fields`",
        ),
        (
            r#"{ name = "x", type = "u8", fields = [{ name = "y", type = "u8" }] }"#,
            "x",
            "no `fields`",
        ),
        (
            r#"{ name = "b", type = "bytes", len = "rest" }, { name = "x", type = "u8" }"#,
            "b",
            "last field",
        ),
        (
            r#"{ name = "s", type = "struct:S", fields = [{ name = "b", type = "bytes", len = "rest" }] }"#,
            "s.b",
            "last field",
        ),
        (
            r#"{ name = "f", type = "f32" }, { name = "b", type = "bytes", len = { field = "f" } }"#,
            "b",
            "not an integer",
        ),
        (
            r#"{ name = "f", type = "f32" }, { name = "x", type = "u8", cond = "f == 1" }"#,
            "x",
            "not an integer",
        ),
        (
            r#"{ name = "IsOpen?", type = "u8" }"#,
            "IsOpen?",
            "identifier",
        ),
    ] {
        assert_invalid(&opcode("", fields), field, reason);
    }
}

#[test]
fn message_selection_must_be_unambiguous() {
    let message = |keys: &str, fields: &str| {
        // Names that differ only in punctuation would become the same type name.
        let name = keys.replace("!=", " not ").replace('"', "'");
        format!(
            "[[opcode.sub_opcodes]]\ndirection = \"s2c\"\nname = \"m {name}\"\n{META}{keys}\nfields = [{fields}]\n"
        )
    };
    let op = format!("[[opcode]]\nid = 1\nname = \"o\"\ngroup = \"g\"\n{META}");
    let kind = r#"{ name = "kind", type = "u8" }, { name = "x", type = "u8" }"#;
    let ok = format!(
        "{op}{}{}",
        message("when = \"kind == 1\"", kind),
        message("when = \"kind != 1\"", kind)
    );
    assert_eq!(errors(&[("a.toml", &ok)]), []);
    // One of two layouts has no condition.
    assert_invalid(
        &format!(
            "{op}{}{}",
            message("when = \"kind == 1\"", kind),
            message("", kind)
        ),
        "",
        "needs `when`",
    );
    assert_invalid(
        &format!("{op}{}", message("when = \"x == 1\"", kind)),
        "",
        "first field",
    );
    // The second byte cannot be a sub-opcode in one layout and a field in another.
    assert_invalid(
        &format!("{op}{}{}", message("sub_id = 1", kind), message("", kind)),
        "",
        "sub_id",
    );
    assert_invalid(
        &format!("{op}{}", message("sub_id = 256", kind)),
        "",
        "one byte",
    );
}

// --- enums ------------------------------------------------------------------------------------

#[test]
fn an_enum_field_has_its_own_wire_type() {
    let nation = format!(
        "[[enum]]\nname = \"Nation\"\nunderlying = \"u16\"\n{META}\
         values = [{{ name = \"A\", value = 1 }}, {{ name = \"Nation_MAX\", value = 256 }}]\n"
    );
    let file = |field: &str| format!("{nation}{}", opcode("", field));
    for ty in ["u8", "i32"] {
        let field = format!("{{ name = \"nation\", type = \"{ty}\", enum = \"Nation\" }}");
        assert_eq!(errors(&[("a.toml", &file(&field))]), [], "{ty}");
        let c = load_files(&[("a.toml", &file(&field))]).unwrap();
        let field = &c.tcp[0].sub_opcodes[0].fields[0];
        assert_eq!(field.ty.to_string(), ty);
        assert_eq!(field.enum_name.as_deref(), Some("Nation"));
    }
    // The enum alone is no wire type.
    let found = errors(&[("a.toml", &file(r#"{ name = "n", type = "enum:Nation" }"#))]);
    assert!(matches!(&found[..], [E::UnknownType { .. }]), "{found:?}");
    assert_invalid(
        &file(r#"{ name = "n", type = "f32", enum = "Nation" }"#),
        "n",
        "takes no `enum`",
    );
}

#[test]
fn enum_values_must_fit_the_wire_type_of_the_field() {
    let file = format!(
        "[[enum]]\nname = \"E\"\n{META}values = [{{ name = \"BIG\", value = 300 }}]\n{}",
        opcode("", r#"{ name = "x", type = "u8", enum = "E" }"#)
    );
    assert_invalid(&file, "x", "`BIG` of `E`");
}

// --- derived lengths --------------------------------------------------------------------------

#[test]
fn a_struct_can_have_its_size_in_bytes_on_the_wire() {
    let members = r#"fields = [{ name = "x", type = "f32" }]"#;
    for fields in [
        format!(r#"{{ name = "blob", type = "struct:S", len = {{ prefix = "u8" }}, {members} }}"#),
        format!(
            r#"{{ name = "blob_len", type = "u8" }},
               {{ name = "blob", type = "struct:S", len = {{ field = "blob_len" }}, {members} }}"#
        ),
        format!(r#"{{ name = "blob", type = "struct:S", {members} }}"#),
    ] {
        assert_eq!(errors(&[("a.toml", &opcode("", &fields))]), [], "{fields}");
    }
    for len in [r#"{ fixed = 4 }"#, r#""rest""#] {
        let field = format!(r#"{{ name = "blob", type = "struct:S", len = {len}, {members} }}"#);
        assert_invalid(&opcode("", &field), "blob", "`prefix` or `field`");
    }
}

#[test]
fn a_zlib_message_names_its_inflated_length() {
    let size = r#"{ name = "size", type = "u16" }"#;
    let zlib = |keys: &str| {
        let field = format!(r#"{{ name = "block", type = "zlib_message", len = "rest"{keys} }}"#);
        opcode("", &format!("{size}, {field}"))
    };
    assert_eq!(
        errors(&[("a.toml", &zlib(r#", inflated_len = "size""#))]),
        []
    );
    assert_invalid(&zlib(""), "block", "needs `inflated_len`");
    let found = errors(&[("a.toml", &zlib(r#", inflated_len = "nope""#))]);
    assert!(
        matches!(&found[..], [E::UnknownReference { target, .. }] if target == "field nope"),
        "{found:?}"
    );
    let other = r#"{ name = "x", type = "u8", inflated_len = "size" }"#;
    assert_invalid(
        &opcode("", &format!("{size}, {other}")),
        "x",
        "takes no `inflated_len`",
    );
}

#[test]
fn a_length_field_belongs_to_exactly_one_field_of_its_own_list() {
    let n = r#"{ name = "n", type = "u8" }"#;
    let bytes =
        |name: &str| format!(r#"{{ name = "{name}", type = "bytes", len = {{ field = "n" }} }}"#);
    assert_invalid(
        &opcode("", &format!("{n}, {}, {}", bytes("a"), bytes("b"))),
        "b",
        "already the length of `a`",
    );
    // Every element would derive the same outer field.
    let array = format!(
        r#"{n}, {{ name = "list", type = "array:A", len = {{ fixed = 2 }}, fields = [{}, {{ name = "z", type = "u8" }}] }}"#,
        bytes("a")
    );
    assert_invalid(&opcode("", &array), "list.a", "same field list");
    // An encoder cannot both compute and fix it.
    let constant = r#"{ name = "n", type = "u8", const = { int = 4 } }"#;
    assert_invalid(
        &opcode("", &format!("{constant}, {}", bytes("a"))),
        "a",
        "has a `const`",
    );
}

#[test]
fn a_length_field_and_its_user_have_the_same_condition() {
    let file = |len_cond: &str, cond: &str| {
        opcode(
            "",
            &format!(
                r#"{{ name = "kind", type = "u8" }}, {{ name = "n", type = "u8"{len_cond} }},
                   {{ name = "text", type = "bytes", len = {{ field = "n" }}{cond} }}"#
            ),
        )
    };
    let (three, other) = (r#", cond = "kind == 3""#, r#", cond = "kind == 4""#);
    assert_eq!(errors(&[("a.toml", &file("", ""))]), []);
    assert_eq!(
        errors(&[("a.toml", &file(three, r#", cond = "kind==0x3""#))]),
        []
    );
    for (a, b) in [(three, ""), ("", three), (three, other)] {
        assert_invalid(&file(a, b), "text", "same `cond`");
    }
}

#[test]
fn a_condition_on_a_field_that_can_be_absent_repeats_its_condition() {
    let file = |last: &str| {
        opcode(
            "",
            &format!(
                r#"{{ name = "has", type = "u8" }}, {{ name = "kind", type = "u8", cond = "has == 1" }}, {last}"#
            ),
        )
    };
    for ok in [
        r#"{ name = "x", type = "u8", cond = "has == 1 && kind == 2" }"#,
        r#"{ name = "x", type = "u8", cond = "has == 1 && kind == 2 || kind == 3 && has == 1" }"#,
        r#"{ name = "s", type = "struct:S", cond = "has == 1", fields = [
            { name = "x", type = "u8", cond = "kind == 2" }] }"#,
    ] {
        assert_eq!(errors(&[("a.toml", &file(ok))]), [], "{ok}");
    }
    for bad in [
        r#"{ name = "x", type = "u8", cond = "kind == 2" }"#,
        r#"{ name = "x", type = "u8", cond = "has == 1 && kind == 2 || kind == 3" }"#,
        r#"{ name = "x", type = "u8", cond = "has == 2 && kind == 2" }"#,
    ] {
        assert_invalid(&file(bad), "x", "`kind` can be absent");
    }
}

// --- constants --------------------------------------------------------------------------------

#[test]
fn constants_are_loaded_with_their_policy() {
    let fields = r#"{ name = "inner_opcode", type = "u8", const = { int = 0x79 } },
        { name = "reserved_1", type = "bytes", len = { fixed = 2 }, const = { hex = "a168" }, const_policy = "preserve" },
        { name = "marker", type = "u32", const = { int = 0x45278546 } },
        { name = "is_widget", type = "bool8", const = { int = 0 } },
        { name = "empty", type = "string", encoding = "utf8", len = { prefix = "u16" }, const = { hex = "" } }"#;
    let file = opcode("", fields);
    assert_eq!(errors(&[("a.toml", &file)]), []);
    let c = load_files(&[("a.toml", &file)]).unwrap();
    let fields = &c.tcp[0].sub_opcodes[0].fields;
    assert_eq!(fields[0].constant, Some(FieldConst::Int(0x79)));
    assert_eq!(
        fields[0].const_policy.unwrap_or_default(),
        ConstPolicy::Reject
    );
    assert_eq!(fields[1].constant, Some(FieldConst::Hex(vec![0xa1, 0x68])));
    assert_eq!(fields[1].const_policy, Some(ConstPolicy::Preserve));
    assert_eq!(fields[4].constant, Some(FieldConst::Hex(vec![])));
}

#[test]
fn constants_must_match_type_and_length() {
    for (field, reason) in [
        (r#"type = "u8", const = { int = 256 }"#, "does not fit"),
        (r#"type = "u8", const = { int = -1 }"#, "does not fit"),
        (r#"type = "bool8", const = { int = 2 }"#, "does not fit"),
        (r#"type = "u8", const = { hex = "01" }"#, "`int`"),
        (
            r#"type = "bytes", len = { fixed = 1 }, const = { int = 1 }"#,
            "`hex`",
        ),
        (
            r#"type = "bytes", len = { fixed = 3 }, const = { hex = "0001" }"#,
            "2 bytes",
        ),
        (r#"type = "f32", const = { int = 1 }"#, "takes no `const`"),
        (r#"type = "u8", const_policy = "preserve""#, "needs `const`"),
    ] {
        assert_invalid(
            &opcode("", &format!("{{ name = \"x\", {field} }}")),
            "x",
            reason,
        );
    }
    let long = "00".repeat(256);
    let prefix = format!(
        r#"{{ name = "x", type = "bytes", len = {{ prefix = "u8" }}, const = {{ hex = "{long}" }} }}"#
    );
    assert_invalid(&opcode("", &prefix), "x", "256 bytes");
}

#[test]
fn malformed_constant_bytes_are_load_errors() {
    for hex in ["a", "0xa1", "zz", "a1 68", "é0"] {
        let field = format!(
            r#"{{ name = "x", type = "bytes", len = {{ fixed = 1 }}, const = {{ hex = "{hex}" }} }}"#
        );
        let error = load_files(&[("a.toml", &opcode("", &field))]).unwrap_err();
        assert!(error.to_string().contains("hex bytes"), "{hex}: {error}");
    }
}

// --- strings ----------------------------------------------------------------------------------

#[test]
fn a_string_needs_an_encoding_and_an_open_one_is_a_warning() {
    let string = |keys: &str| {
        opcode(
            "",
            &format!(r#"{{ name = "text", type = "string", len = {{ prefix = "u16" }}{keys} }}"#),
        )
    };
    for (text, want) in [("utf8", Encoding::Utf8), ("ansi", Encoding::Ansi)] {
        let file = string(&format!(", encoding = \"{text}\""));
        assert_eq!(errors(&[("a.toml", &file)]), []);
        assert_eq!(warnings(&[("a.toml", &file)]), []);
        let c = load_files(&[("a.toml", &file)]).unwrap();
        assert_eq!(c.tcp[0].sub_opcodes[0].fields[0].encoding, Some(want));
    }
    let open = string(r#", encoding = "unresolved""#);
    assert_eq!(errors(&[("a.toml", &open)]), []);
    assert_eq!(
        warnings(&[("a.toml", &open)]),
        [E::UnresolvedEncoding {
            kind: "tcp_message",
            key: "0x10/- s2c".into(),
            field: "text".into(),
        }]
    );
    assert_invalid(&string(""), "text", "needs `encoding`");
    assert_invalid(
        &opcode("", r#"{ name = "x", type = "u8", encoding = "utf8" }"#),
        "x",
        "takes no `encoding`",
    );
}

// --- layout selection -------------------------------------------------------------------------

#[test]
fn overlapping_layout_conditions_are_errors() {
    let file = |conditions: &[&str], ty: &str| {
        let messages: Vec<_> = conditions
            .iter()
            .enumerate()
            .map(|(i, when)| {
                format!(
                    "[[opcode.sub_opcodes]]\ndirection = \"s2c\"\nname = \"m{i}\"\nwhen = \"{when}\"\n{META}\
                     fields = [{{ name = \"kind\", {ty} }}]\n"
                )
            })
            .collect();
        format!(
            "[[opcode]]\nid = 1\nname = \"o\"\ngroup = \"g\"\n{META}{}",
            messages.concat()
        )
    };
    let u8 = "type = \"u8\"";
    for ok in [
        &["kind == 1", "kind != 1"][..],
        &["kind < 3", "kind >= 3 && kind < 9", "kind >= 9"],
        &["kind & 0x80", "kind < 0x80"],
    ] {
        assert_eq!(errors(&[("a.toml", &file(ok, u8))]), [], "{ok:?}");
    }
    assert_invalid(&file(&["kind == 1", "kind < 3"], u8), "", "both match 1");
    assert_invalid(
        &file(&["kind & 0x80", "kind == 0x81"], u8),
        "",
        "both match 129",
    );
    assert_invalid(&file(&["kind == 300"], u8), "", "never true");
    assert_invalid(&file(&["kind == 1"], "type = \"u16\""), "", "single byte");
    assert_invalid(
        &file(&["kind == 1"], "type = \"u8\", const = { int = 2 }"),
        "",
        "`const` of the first field",
    );
}

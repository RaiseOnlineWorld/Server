mod common;

use common::{META, assert_invalid, class, errors, load_files, mini, opcode, warnings};
use ro_codegen::model::{NmtDir, Status};
use ro_codegen::{Severity, ValidationError as E, validate};

#[test]
fn mini_catalog_has_no_errors_and_only_the_expected_warnings() {
    let found = validate(&mini());
    assert_eq!(
        found,
        [
            E::Phase1NotVerified {
                kind: "tcp_message",
                key: "0x01/- c2s".into(),
                field: String::new(),
                status: Status::Guessed,
                source: "fixture: field matrix".into(),
            },
            E::MissingUnitOrRange {
                kind: "tcp_message",
                key: "0x01/- c2s".into(),
                fields: vec!["login_kv_len".into()],
            },
            E::UnresolvedEncoding {
                kind: "tcp_message",
                key: "0x03/0x05 s2c".into(),
                field: "entries.character.short_name".into(),
            },
            E::UnresolvedEncoding {
                kind: "tcp_message",
                key: "0x20/- c2s".into(),
                field: "note".into(),
            },
            E::UnresolvedType {
                kind: "tcp_message",
                key: "0x22/- c2s".into(),
                field: "payload".into(),
                ty: "unresolved:blob".into(),
            },
            E::MissingUnitOrRange {
                kind: "struct",
                key: "PazarPreview".into(),
                fields: vec!["ItemId".into()],
            },
            E::MissingUnitOrRange {
                kind: "struct",
                key: "RuinSlotDetails".into(),
                fields: vec!["SlotValue".into()],
            },
            E::MissingUnitOrRange {
                kind: "udp_class",
                key: "MerchantProxyLite_C".into(),
                fields: vec!["AttachmentReplication.LocationOffset".into(), "Gold".into()],
            },
            E::UnresolvedType {
                kind: "rpc",
                key: "ModularPlayerCharacter_C.ClientShowItems".into(),
                field: "InventoryList".into(),
                ty: "array:unresolved:ArrayProperty".into(),
            },
            E::UnresolvedType {
                kind: "nmt",
                key: "DestructionInfo".into(),
                field: "DestructionInfo".into(),
                ty: "unresolved:FActorDestructionInfo".into(),
            },
            E::Phase1NotVerified {
                kind: "http_object",
                key: "CheckResponse".into(),
                field: String::new(),
                status: Status::Guessed,
                source: "fixture: probe body".into(),
            }
        ]
    );
    assert!(found.iter().all(|e| e.severity() == Severity::Warning));
}

// --- types and references ---------------------------------------------------------------------

#[test]
fn unknown_type_is_a_validation_error_not_a_load_error() {
    let nested = r#"{ name = "s", type = "struct:S", fields = [{ name = "x", type = "u9" }] }"#;
    assert_eq!(
        errors(&[("a.toml", &opcode("", nested))]),
        [E::UnknownType {
            kind: "tcp_message",
            key: "0x10/- s2c".into(),
            field: "s.x".into(),
            ty: "u9".into(),
        }]
    );
    let param = r#"params = [{ name = "p", type = "IntProperty" }]"#;
    let others = [
        (
            class("", r#"{ name = "f", type = "array:u9" }"#),
            "udp_class",
        ),
        (
            format!("[[rpc]]\nclass = \"C\"\nname = \"R\"\ndirection = \"s2c\"\n{META}{param}"),
            "rpc",
        ),
        (
            format!("[[nmt]]\nid = 1\nname = \"N\"\n{META}{param}"),
            "nmt",
        ),
        (
            format!(
                "[[struct]]\nname = \"S\"\n{META}fields = [{{ name = \"f\", type = \"int\" }}]"
            ),
            "struct",
        ),
    ];
    for (file, want) in others {
        let found = errors(&[("a.toml", &file)]);
        assert!(
            matches!(&found[..], [E::UnknownType { kind, .. }] if *kind == want),
            "{want}: {found:?}"
        );
    }
}

#[test]
fn unresolved_type_is_a_warning() {
    let found = warnings(&[(
        "a.toml",
        &opcode("", r#"{ name = "x", type = "unresolved:blob" }"#),
    )]);
    assert!(
        matches!(&found[..], [E::UnresolvedType { .. }]),
        "{found:?}"
    );
    assert_eq!(
        errors(&[(
            "a.toml",
            &opcode("", r#"{ name = "x", type = "unresolved:blob" }"#)
        )]),
        []
    );
}

#[test]
fn enum_and_struct_references_must_exist() {
    for (file, want) in [
        (
            opcode("", r#"{ name = "x", type = "u8", enum = "Nope" }"#),
            "enum Nope",
        ),
        (
            class("", r#"{ name = "f", type = "enum:Nope", bits = 2 }"#),
            "enum Nope",
        ),
        (
            class("", r#"{ name = "f", type = "array:struct:Nope" }"#),
            "struct Nope",
        ),
    ] {
        let found = errors(&[("a.toml", &file)]);
        assert!(
            matches!(&found[..], [E::UnknownReference { target, .. }] if target == want),
            "{want}: {found:?}"
        );
    }
}

#[test]
fn bit_widths_must_fit_the_type() {
    let e = format!("[[enum]]\nname = \"E\"\nunderlying = \"u8\"\n{META}");
    for (field, reason) in [
        (r#"{ name = "f", type = "enum:E" }"#, "needs `bits`"),
        (r#"{ name = "f", type = "array:enum:E" }"#, "needs `bits`"),
        (r#"{ name = "f", type = "enum:E", bits = 9 }"#, "1 to 8"),
        (r#"{ name = "f", type = "u16", bits = 0 }"#, "1 to 16"),
        (r#"{ name = "f", type = "bool", bits = 1 }"#, "no `bits`"),
    ] {
        assert_invalid(&format!("{e}{}", class("", field)), "f", reason);
    }
    let ok = r#"{ name = "f", type = "enum:E", bits = 8 }, { name = "g", type = "u8", bits = 3 }"#;
    assert_eq!(errors(&[("a.toml", &format!("{e}{}", class("", ok)))]), []);
}

#[test]
fn enum_values_must_fit_the_underlying_type_if_there_is_one() {
    let e = |ty: &str, v: i64| {
        format!("[[enum]]\nname = \"E\"\n{ty}{META}values = [{{ name = \"A\", value = {v} }}]\n")
    };
    let ty = |ty: &str| format!("underlying = \"{ty}\"\n");
    for (t, v) in [
        ("u8", 255),
        ("i8", -128),
        ("u64", i64::MAX),
        ("i64", i64::MIN),
    ] {
        assert_eq!(errors(&[("a.toml", &e(&ty(t), v))]), [], "{t} {v}");
    }
    for (t, v) in [
        ("u8", 256),
        ("u8", -1),
        ("i8", 128),
        ("u64", -1),
        ("i32", 1 << 31),
    ] {
        assert_invalid(&e(&ty(t), v), "A", "does not fit");
    }
    assert_eq!(errors(&[("a.toml", &e("", i64::MIN))]), []);
}

#[test]
fn the_generated_max_entry_is_kept_but_not_range_checked() {
    let e = |values: &[(&str, i64)]| {
        let values: Vec<_> = values
            .iter()
            .map(|(n, v)| format!("{{ name = \"{n}\", value = {v} }}"))
            .collect();
        format!(
            "[[enum]]\nname = \"E\"\nunderlying = \"u8\"\n{META}values = [{}]\n",
            values.join(", ")
        )
    };
    for max in ["E_MAX", "E::AUTHORITY_MAX", "MAX", "E::MAX"] {
        let file = e(&[("BANNED", 255), (max, 256)]);
        assert_eq!(errors(&[("a.toml", &file)]), [], "{max}");
        let c = load_files(&[("a.toml", &file)]).unwrap();
        assert_eq!(c.enums[0].values.len(), 2, "kept in the catalog");
        assert_eq!(c.enums[0].max_sentinel().unwrap().name, max);
        assert_eq!(c.enums[0].wire_values().len(), 1);
    }
    // Not last, not the largest, or another name: an ordinary value.
    assert_invalid(&e(&[("E_MAX", 256), ("A", 1)]), "E_MAX", "does not fit");
    assert_invalid(&e(&[("A", 1), ("CLIMAX", 256)]), "CLIMAX", "does not fit");
    let equal = load_files(&[("a.toml", &e(&[("A", 4), ("HP_MAX", 4)]))]).unwrap();
    assert_eq!(equal.enums[0].max_sentinel(), None);
}

// --- provenance and semantics -----------------------------------------------------------------

#[test]
fn empty_source_is_an_error_for_records_and_messages() {
    let file = opcode("", "").replace("source = \"test\"", "source = \"  \"");
    let key = |kind, key: &str| E::EmptySource {
        kind,
        key: key.into(),
    };
    assert_eq!(
        errors(&[("a.toml", &file)]),
        [key("tcp_opcode", "0x10"), key("tcp_message", "0x10/- s2c")]
    );
}

#[test]
fn placeholder_names_are_errors() {
    for name in [
        "unknown",
        "unknown_3",
        "unknown3",
        "unknown_0x1c",
        "field7",
        "Field_7",
        "val",
        "val2",
        "data",
        "Data",
        "DATA",
        "data_1",
        "flag",
        "flag2",
        "flagA",
        "flag_b",
        "tmp",
        "tmp_9",
        "reserved",
        "unk",
        "unk_3",
        "unknown_byte",
        "unknownByte",
        "unknownU32",
        "unknown_u32_2",
        "unkFlag",
        "dummy",
        "dummy_1",
        "param1",
        "Param_2",
        "value1",
        "valueB",
        "byte3",
        "flags2",
        "arg0",
        "var_1",
        "word48",
        "reserved2",
        "reserved_x",
    ] {
        let fields = format!("{{ name = \"{name}\", type = \"u8\" }}");
        let found = errors(&[("a.toml", &opcode("", &fields))]);
        assert!(
            matches!(&found[..], [E::ForbiddenName { field, .. }] if field == name),
            "{name}: {found:?}"
        );
    }
}

#[test]
fn meaningful_names_and_reserved_positions_are_allowed() {
    for name in [
        "reserved_3",
        "reserved_120",
        "value",
        "flags",
        "fields",
        "data_version",
        "flag_count",
        "field_of_view",
        "unknown_sender_policy",
        "valid",
        "database",
        "tmpfs",
        "slotFlag",
        "reserved_slots",
        "Value",
        "Flags",
        "Params",
        "param",
        "byte_order",
        "unknown_map_fallback",
        "unkempt",
        "dummy_target_id",
        "value_per_level",
        "argument",
        "variant",
        "words",
        "bytes",
        "flags_mask",
        "X",
        "Num",
    ] {
        let fields = format!("{{ name = \"{name}\", type = \"u8\" }}");
        assert_eq!(errors(&[("a.toml", &opcode("", &fields))]), [], "{name}");
    }
}

#[test]
fn placeholder_names_are_found_in_every_field_list_and_in_tcp_record_names() {
    let param = r#"[{ name = "Flag2", type = "u8" }]"#;
    let nested = r#"{ name = "s", type = "struct:S", fields = [{ name = "val", type = "u8" }] }"#;
    for (file, want) in [
        (opcode("", nested), "s.val"),
        (
            class("", r#"{ name = "Attachment.Data", type = "u8" }"#),
            "Attachment.Data",
        ),
        (
            format!("[[struct]]\nname = \"S\"\n{META}fields = {param}"),
            "Flag2",
        ),
        (
            format!("[[nmt]]\nid = 1\nname = \"N\"\n{META}params = {param}"),
            "Flag2",
        ),
        (
            format!(
                "[[rpc]]\nclass = \"C\"\nname = \"R\"\ndirection = \"s2c\"\n{META}params = {param}"
            ),
            "Flag2",
        ),
        (opcode("", "").replace("\"op\"", "\"unknown_16\""), ""),
        (opcode("", "").replace("\"msg\"", "\"unknown_16\""), ""),
    ] {
        let found = errors(&[("a.toml", &file)]);
        assert!(
            matches!(&found[..], [E::ForbiddenName { field, .. }] if field == want),
            "{want}: {found:?}"
        );
    }
}

#[test]
fn missing_handle_and_index_after_merging_are_warnings() {
    let base = format!(
        "{}[[rpc]]\nclass = \"C\"\nname = \"R\"\ndirection = \"s2c\"\n{META}",
        class(
            "",
            r#"{ name = "f", type = "bool" }, { name = "g", type = "bool" }"#
        )
    );
    let layer =
        format!("[[class]]\nname = \"C\"\n{META}fields = [{{ name = \"f\", handle = 1 }}]\n");
    let files = [("a.toml", &*base), ("builds/x/a.toml", &*layer)];
    assert_eq!(errors(&files), []);
    assert_eq!(
        warnings(&files),
        [
            E::MissingHandle {
                class: "C".into(),
                fields: vec!["g".into()],
            },
            E::MissingIndex { key: "C.R".into() }
        ]
    );
}

#[test]
fn empty_catalog_and_missing_layer_are_reported() {
    assert_eq!(
        validate(&load_files(&[]).unwrap()),
        [E::NoBuildLayer { build: "x".into() }, E::EmptyCatalog]
    );
    let e = format!("[[struct]]\nname = \"S\"\n{META}");
    let c = load_files(&[("a.toml", &e), ("builds/x/empty.toml", "")]).unwrap();
    assert_eq!(validate(&c), []);
}

#[test]
fn enum_values_must_fit_the_replicated_width() {
    let e = format!(
        "[[enum]]\nname = \"E\"\n{META}values = [{{ name = \"A\", value = 4 }}, {{ name = \"E_MAX\", value = 8 }}]\n"
    );
    let field = |bits: u8| {
        format!(
            "{e}{}",
            class(
                "",
                &format!("{{ name = \"f\", type = \"enum:E\", bits = {bits} }}")
            )
        )
    };
    assert_eq!(errors(&[("a.toml", &field(3))]), []);
    assert_invalid(&field(2), "f", "`A` of `E`");
}

#[test]
fn recursive_structs_are_errors() {
    let s = |name: &str, ty: &str| {
        format!(
            "[[struct]]\nname = \"{name}\"\n{META}fields = [{{ name = \"f\", type = \"{ty}\" }}]\n"
        )
    };
    let recursive = |file: &str| -> Vec<String> {
        errors(&[("a.toml", file)])
            .into_iter()
            .map(|e| match e {
                E::InvalidLayout { key, reason, .. } if reason.contains("contains itself") => key,
                other => other.to_string(),
            })
            .collect()
    };
    assert_eq!(recursive(&s("A", "struct:A")), ["A"]);
    assert_eq!(recursive(&s("A", "array:struct:A")), ["A"]);
    // `C` only leads into the cycle.
    let file = [s("A", "struct:B"), s("B", "struct:A"), s("C", "struct:A")].concat();
    assert_eq!(recursive(&file), ["A", "B"]);
    let diamond = [s("A", "struct:C"), s("B", "struct:C"), s("C", "u8")].concat();
    assert_eq!(recursive(&diamond), [""; 0]);
}

#[test]
fn client_name_keeps_a_placeholder_that_was_renamed() {
    let param = r#"[{ name = "ShowRegion", client_name = "Flag", type = "u8" }]"#;
    let file = format!(
        "{}{}[[nmt]]\nid = 1\nname = \"N\"\n{META}params = {param}\n\
         [[rpc]]\nclass = \"C\"\nname = \"R\"\ndirection = \"s2c\"\n{META}params = {param}\n\
         [[enum]]\nname = \"EAudioTypeUi\"\nclient_name = \"EAudioType\"\n{META}\
         values = [{{ name = \"Floor1\", client_name = \"Floor\", value = 1 }}]\n",
        opcode(
            "",
            r#"{ name = "link_kind", client_name = "flagA", type = "u8" }"#
        ),
        class(
            "",
            r#"{ name = "Payload", client_name = "Data", type = "u8" }"#
        ),
    );
    assert_eq!(errors(&[("a.toml", &file)]), []);
    let c = load_files(&[("a.toml", &file)]).unwrap();
    let field = &c.tcp[0].sub_opcodes[0].fields[0];
    assert_eq!(field.client_name.as_deref(), Some("flagA"));
    assert_eq!(c.enums[0].values[0].client_name.as_deref(), Some("Floor"));
}

#[test]
fn rpc_kind_and_index_must_agree_with_direction_and_class() {
    let rpc = |direction: &str, kind: &str| {
        format!(
            "[[rpc]]\nclass = \"C\"\nname = \"R\"\ndirection = \"{direction}\"\nkind = \"{kind}\"\nreliable = true\n{META}"
        )
    };
    for (direction, kind) in [("c2s", "server"), ("s2c", "client"), ("s2c", "multicast")] {
        assert_eq!(errors(&[("a.toml", &rpc(direction, kind))]), [], "{kind}");
    }
    for (direction, kind) in [("s2c", "server"), ("c2s", "client"), ("c2s", "multicast")] {
        assert_invalid(&rpc(direction, kind), "", "direction");
    }

    let base = format!("{}{}", class("", ""), rpc("s2c", "client"));
    let layer = |index: u8| {
        format!(
            "[[class]]\nname = \"C\"\nnet_field_count = 8\n{META}\
             [[rpc]]\nclass = \"C\"\nname = \"R\"\nindex = {index}\n{META}"
        )
    };
    assert_eq!(
        errors(&[("a.toml", &base), ("builds/x/l.toml", &layer(7))]),
        []
    );
    let found = errors(&[("a.toml", &base), ("builds/x/l.toml", &layer(8))]);
    assert!(
        matches!(&found[..], [E::InvalidLayout { kind: "rpc", reason, .. }] if reason.contains("net_field_count")),
        "{found:?}"
    );
}

#[test]
fn nmt_direction_has_three_values() {
    for (text, want) in [
        ("s2c", NmtDir::S2C),
        ("c2s", NmtDir::C2S),
        ("both", NmtDir::Both),
    ] {
        let file = format!("[[nmt]]\nid = 1\nname = \"N\"\ndirection = \"{text}\"\n{META}");
        let c = load_files(&[("a.toml", &file)]).unwrap();
        assert_eq!(c.nmt[0].direction, Some(want));
    }
}

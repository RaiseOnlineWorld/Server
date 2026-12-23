#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers outside #[test] functions"
)]

mod common;

use common::{META, b, class, fx, load_files, mini, opcode, write};
use ro_codegen::model::{
    CatalogFile, ConstValue, Dir, IntTy, LenSpec, RepCond, RepTy, Status, TcpTy,
};
use ro_codegen::{LoadError, load};

#[test]
fn loads_mini_catalog_with_build_layer() {
    let c = mini();
    assert_eq!(c.build, b("2026-12-04"));
    let login = c.tcp.iter().find(|o| o.id == 0x01).unwrap();
    assert_eq!(login.meta.status, Status::Verified);
    assert_eq!(login.meta.source, "fixture: pcap of build 2026-12-04");
    assert_eq!(login.name, "login");
    // Every kind of record is present, so the fixture really exercises the loader.
    for (kind, n) in c.record_counts() {
        assert!(n > 0, "mini has no {kind}");
    }
}

#[test]
fn another_build_does_not_see_the_layer() {
    let c = load(&fx("mini"), &b("other")).unwrap();
    let login = c.tcp.iter().find(|o| o.id == 0x01).unwrap();
    assert_eq!(login.meta.status, Status::Guessed);
    assert!(c.udp_classes[0].fields.iter().all(|f| f.handle.is_none()));
}

#[test]
fn layer_adds_handles_and_keeps_names_types_and_semantics() {
    let c = mini();
    let class = c
        .udp_classes
        .iter()
        .find(|k| k.name == "MerchantProxyLite_C")
        .unwrap();
    assert_eq!(class.checksum, Some(0x3d06_ca97));
    assert_eq!(class.meta.status, Status::Verified);
    assert!(class.path.ends_with("MerchantProxyLite_C"));
    let names: Vec<_> = class.fields.iter().map(|f| (&*f.name, f.handle)).collect();
    assert_eq!(
        names,
        [
            ("bReplicateMovement", Some(1)),
            ("RemoteRole", Some(5)),
            ("AttachmentReplication.AttachParent", Some(6)),
            ("AttachmentReplication.LocationOffset", Some(7)),
            ("Gold", Some(19)),
            ("PazarPreviewItem", Some(20)),
        ]
    );
    let role = &class.fields[1];
    assert_eq!(role.ty, RepTy::Enum("ENetRole".into()));
    assert_eq!(role.bits, Some(3));
    assert_eq!(role.meaning, "role of the remote side");
    assert_eq!(class.fields[4].cond, Some(RepCond::OwnerOnly));
    assert_eq!(
        class.fields[5].ty,
        RepTy::Array(Box::new(RepTy::Struct("PazarPreview".into())))
    );
}

#[test]
fn layer_merges_into_nested_tcp_messages() {
    let c = mini();
    let login = &c.tcp[0];
    let [s2c, c2s] = &login.sub_opcodes[..] else {
        panic!("{login:?}")
    };
    assert_eq!((s2c.direction, c2s.direction), (Dir::S2C, Dir::C2S));
    assert_eq!(
        c2s.meta.status,
        Status::Guessed,
        "the layer covers one field"
    );
    assert_eq!(c2s.fields[2].status, Some(Status::Verified));
    assert_eq!(c2s.fields.len(), 3);
    assert_eq!(
        c2s.fields[1].len,
        Some(LenSpec::Field("login_kv_len".into()))
    );
    // The layer replaced the length and nothing else.
    assert_eq!(c2s.fields[2].len, Some(LenSpec::Fixed(8)));
    assert_eq!(c2s.fields[2].ty, TcpTy::Bytes);
    assert_eq!(c2s.fields[2].meaning, "cipher trailer");
    assert_eq!(s2c.fields[1].len, Some(LenSpec::Prefix(IntTy::U16)));
}

#[test]
fn layer_merges_enum_values_rpc_params_and_deep_tcp_fields() {
    let nested = r#"{ name = "outer", type = "struct:S", fields = [
        { name = "kept", type = "u8" }, { name = "deep", type = "u8", meaning = "m" }] }"#;
    let base = format!(
        "[[enum]]\nname = \"E\"\nunderlying = \"u8\"\n{META}\
         values = [{{ name = \"A\", value = 1 }}, {{ name = \"B\", value = 2 }}]\n\
         [[rpc]]\nclass = \"C\"\nname = \"R\"\ndirection = \"s2c\"\n{META}\
         params = [{{ name = \"p\", type = \"i32\" }}, {{ name = \"q\", type = \"bool\" }}]\n{}",
        opcode("", nested)
    );
    let layer = format!(
        "[[enum]]\nname = \"E\"\n{META}values = [{{ name = \"B\", value = 3 }}]\n\
         [[rpc]]\nclass = \"C\"\nname = \"R\"\nindex = 7\n{META}\
         params = [{{ name = \"p\", type = \"i64\" }}]\n\
         [[opcode]]\nid = 0x10\n{META}[[opcode.sub_opcodes]]\ndirection = \"s2c\"\n{META}\
         fields = [{{ name = \"outer\", fields = [{{ name = \"deep\", type = \"u16\" }}] }}]\n"
    );
    let c = load_files(&[("a.toml", &base), ("builds/x/a.toml", &layer)]).unwrap();
    let values: Vec<_> = c.enums[0]
        .values
        .iter()
        .map(|v| (&*v.name, v.value))
        .collect();
    assert_eq!(values, [("A", 1), ("B", 3)]);
    assert_eq!(c.rpcs[0].index, Some(7));
    assert_eq!(c.rpcs[0].params[0].ty, RepTy::Int(IntTy::I64));
    assert_eq!(c.rpcs[0].params[1].ty, RepTy::Bool);
    let outer = &c.tcp[0].sub_opcodes[0].fields[0];
    assert_eq!(outer.ty, TcpTy::Struct("S".into()));
    assert_eq!(outer.fields[0].ty, TcpTy::Int(IntTy::U8));
    assert_eq!(outer.fields[1].ty, TcpTy::Int(IntTy::U16));
    assert_eq!(outer.fields[1].meaning, "m");
}

#[test]
fn layouts_that_share_sub_id_and_direction_are_matched_by_their_condition() {
    let base = std::fs::read_to_string(fx("mini/tcp/opcodes/actor.toml")).unwrap();
    // Other spacing and notation than in the base: the parsed condition is the key.
    let layer = format!(
        "[[opcode]]\nid = 3\n{META}[[opcode.sub_opcodes]]\nsub_id = 1\ndirection = \"s2c\"\n\
         when = \"spawn_kind==0x1\"\n{META}phase = 2\n"
    );
    let c = load_files(&[("a.toml", &base), ("builds/x/a.toml", &layer)]).unwrap();
    let spawn = c.tcp.iter().find(|o| o.id == 3).unwrap();
    let phases: Vec<_> = spawn
        .sub_opcodes
        .iter()
        .map(|m| (&*m.name, m.phase))
        .collect();
    assert_eq!(
        phases,
        [
            ("actor_spawn_self_compact", None),
            ("actor_spawn_self_full", Some(2)),
            ("actor_list", None)
        ]
    );
}

#[test]
fn integers_stay_exact() {
    let c = mini();
    let constant = |name| &c.constants.iter().find(|k| k.name == name).unwrap().value;
    assert_eq!(*constant("largest_u64"), Some(ConstValue::Hex(u64::MAX)));
    assert_eq!(*constant("smallest_i64"), Some(ConstValue::Int(i64::MIN)));
    let stx = c.facts.iter().find(|f| f.key == "tcp.frame.stx").unwrap();
    assert_eq!(stx.value.as_integer(), Some(0x7419));

    let fact = |v: &str| {
        load_files(&[(
            "f.toml",
            &format!("[[fact]]\nkey = \"k\"\nvalue = {v}\n{META}"),
        )])
    };
    let max = fact("0x7fffffffffffffff").unwrap().facts[0]
        .value
        .as_integer();
    assert_eq!(max, Some(i64::MAX));
    // One more does not fit into a TOML integer: an error, never another number.
    assert_parse(fact("0x8000000000000000"), "f.toml", Some(3), "");
}

#[test]
fn malformed_hex_constants_are_load_errors() {
    for hex in ["", "0x", "ff", "0x+1", "0x1ffffffffffffffff", "0xg"] {
        let file = format!("[[constant]]\nname = \"k\"\nvalue = {{ hex = \"{hex}\" }}\n{META}");
        assert_parse(
            load_files(&[("c.toml", &file)]),
            "c.toml",
            Some(3),
            "hex digits",
        );
    }
}

#[test]
fn collections_have_the_documented_order() {
    let c = mini();
    let order = |v: Vec<String>| v.join(" ");
    assert_eq!(
        order(c.enums.iter().map(|e| e.name.clone()).collect()),
        "ECLANYETKI ENetRole EResult ESigned"
    );
    assert_eq!(
        order(c.structs.iter().map(|e| e.name.clone()).collect()),
        "PazarPreview RuinSlotDetails"
    );
    assert_eq!(
        c.tcp.iter().map(|o| o.id).collect::<Vec<_>>(),
        [1, 2, 3, 4, 0x20, 0x21, 0x22, 0x2e]
    );
    assert_eq!(
        c.nmt.iter().map(|n| n.id).collect::<Vec<_>>(),
        [0, 4, 5, 9, 12, 18, 22]
    );
    assert_eq!(
        order(c.rpcs.iter().map(|r| r.name.clone()).collect()),
        "ClientAllForms ClientMove ClientSetRotation ServerAcknowledgePossession ClientShowItems"
    );
    assert_eq!(
        order(c.constants.iter().map(|k| k.name.clone()).collect()),
        "largest_u64 platform_name smallest_i64"
    );
    assert_eq!(
        order(c.facts.iter().map(|f| f.key.clone()).collect()),
        "tcp.frame.stx tcp.zlib.level tcp.zlib.mode"
    );
    // Values and fields keep the file order.
    assert_eq!(c.enums[0].values[0].name, "Leader");
    assert_eq!(c.nmt[2].params[3].name, "OnlinePlatformName");
}

#[test]
fn result_does_not_depend_on_how_records_are_spread_over_files() {
    let e = |n: &str| format!("[[enum]]\nname = \"{n}\"\nunderlying = \"u8\"\n{META}");
    let (a, z) = (e("A"), e("Z"));
    let one = load_files(&[("x.toml", &format!("{z}{a}"))]).unwrap();
    let two = load_files(&[("0/z.toml", &z), ("9.toml", &a)]).unwrap();
    let three = load_files(&[("9.toml", &z), ("0/z.toml", &a)]).unwrap();
    assert_eq!(one.enums.len(), 2);
    assert_eq!(one.enums, two.enums);
    assert_eq!(one.enums, three.enums);
}

#[test]
fn records_round_trip_through_toml() {
    // Without a layer: what a merge adds to the provenance is not part of the files.
    let c = load(&fx("mini"), &b("other")).unwrap();
    let file = CatalogFile {
        enums: c.enums.clone(),
        structs: c.structs.clone(),
        tcp: c.tcp.clone(),
        udp_classes: c.udp_classes.clone(),
        rpcs: c.rpcs.clone(),
        nmt: c.nmt.clone(),
        socketio_services: c.socketio_services.clone(),
        socketio_events: c.socketio_events.clone(),
        packets: c.packets.clone(),
        constants: c.constants.clone(),
        facts: c.facts.clone(),
        endpoints: c.endpoints.clone(),
        http_objects: c.http_objects.clone(),
    };
    let text = toml::to_string(&file).unwrap();
    assert_eq!(toml::from_str::<CatalogFile>(&text).unwrap(), file);
}

#[track_caller]
fn assert_parse<T: std::fmt::Debug>(
    result: Result<T, LoadError>,
    want_file: &str,
    want_line: Option<usize>,
    want_text: &str,
) {
    let error = result.unwrap_err();
    let LoadError::Parse {
        file,
        line,
        message,
    } = &error
    else {
        panic!("{error:?}")
    };
    assert_eq!((file.as_str(), *line), (want_file, want_line), "{error}");
    assert!(message.contains(want_text), "{message}");
    assert!(error.to_string().contains(want_file));
}

#[test]
fn missing_source_is_load_error() {
    let file = "# comment\n[[enum]]\nname = \"E\"\nunderlying = \"u8\"\nstatus = \"verified\"\n";
    assert_parse(
        load_files(&[("e/a.toml", file)]),
        "e/a.toml",
        Some(2),
        "source",
    );
}

#[test]
fn source_and_status_are_mandatory_in_the_layer_too() {
    let base = opcode("", r#"{ name = "x", type = "u8" }"#);
    for (layer, line, missing) in [
        (
            "[[opcode]]\nid = 0x10\nstatus = \"verified\"\n".to_owned(),
            1,
            "source",
        ),
        (
            "\n[[opcode]]\nid = 0x10\nsource = \"s\"\n".to_owned(),
            2,
            "status",
        ),
        (
            format!("[[opcode]]\nid = 0x10\n{META}[[opcode.sub_opcodes]]\ndirection = \"s2c\"\n"),
            1,
            "source",
        ),
    ] {
        let result = load_files(&[("a.toml", &base), ("builds/x/l.toml", &layer)]);
        assert_parse(result, "builds/x/l.toml", Some(line), missing);
    }
}

#[test]
fn layer_record_without_key_is_load_error() {
    let layer = format!("[[class]]\nchecksum = 1\n{META}");
    assert_parse(
        load_files(&[("builds/x/l.toml", &layer)]),
        "builds/x/l.toml",
        Some(1),
        "name",
    );
}

#[test]
fn unknown_keys_are_load_errors_in_every_record_type() {
    let records = [
        ("enum", "name = \"E\"\nunderlying = \"u8\"\n"),
        ("struct", "name = \"S\"\n"),
        ("opcode", "id = 1\nname = \"o\"\ngroup = \"g\"\n"),
        ("class", "name = \"C\"\npath = \"p\"\n"),
        ("rpc", "class = \"C\"\nname = \"R\"\ndirection = \"s2c\"\n"),
        ("nmt", "id = 1\nname = \"N\"\n"),
        ("constant", "name = \"K\"\nvalue = { int = 1 }\n"),
        ("fact", "key = \"f\"\nvalue = 1\n"),
    ];
    for (table, keys) in records {
        let good = format!("[[{table}]]\n{keys}{META}");
        load_files(&[("a.toml", &good)]).unwrap();
        let bad = format!("{good}typo = 1\n");
        let error = load_files(&[("a.toml", &bad)]).unwrap_err().to_string();
        assert!(error.contains("a.toml:"), "{table}: {error}");
        assert!(error.contains("typo"), "{table}: {error}");
        assert!(!error.contains(":?:"), "{table}: no line in {error}");
    }
}

#[test]
fn unknown_keys_are_load_errors_in_nested_entries_tables_and_layers() {
    let field = opcode("", "\n{ name = \"x\", type = \"u8\", lenn = 1 }");
    assert_parse(
        load_files(&[("a.toml", &field)]),
        "a.toml",
        Some(14),
        "lenn",
    );
    let message = opcode("phasse = 1", "");
    assert_parse(
        load_files(&[("a.toml", &message)]),
        "a.toml",
        Some(7),
        "phasse",
    );
    assert_parse(
        load_files(&[("a.toml", "\n[[opcodes]]\nid = 1\n")]),
        "a.toml",
        Some(2),
        "opcodes",
    );

    let base = class("", r#"{ name = "f", type = "bool" }"#);
    let layer =
        format!("\n[[class]]\nname = \"C\"\n{META}fields = [{{ name = \"f\", hande = 1 }}]\n");
    let result = load_files(&[("a.toml", &base), ("builds/x/l.toml", &layer)]);
    assert_parse(result, "builds/x/l.toml", Some(2), "hande");
    let result = load_files(&[
        ("a.toml", &base),
        ("builds/x/l.toml", "[[klass]]\nname = \"C\"\n"),
    ]);
    assert_parse(result, "builds/x/l.toml", Some(1), "klass");
}

#[test]
fn wrong_values_are_load_errors_with_file_and_line() {
    // `source` and `status` are flattened into the record, so the record gives the line.
    let bad_status = "\n\n[[struct]]\nname = \"S\"\nsource = \"s\"\nstatus = \"Verified\"\n";
    assert_parse(
        load_files(&[("a.toml", bad_status)]),
        "a.toml",
        Some(3),
        "Verified",
    );
    let bad_cond = opcode("", "\n{ name = \"x\", type = \"u8\", cond = \"if set\" }");
    assert_parse(
        load_files(&[("a.toml", &bad_cond)]),
        "a.toml",
        Some(14),
        "if set",
    );
    assert_parse(
        load_files(&[("a.toml", "\n\n[[enum\n")]),
        "a.toml",
        Some(3),
        "",
    );
}

#[test]
fn missing_catalog_directory_is_an_io_error() {
    let dir = write(&[]);
    let error = load(&dir.path().join("nope"), &b("x")).unwrap_err();
    assert!(matches!(error, LoadError::Io { .. }), "{error:?}");
    assert!(error.to_string().contains("nope"));
}

#[test]
fn only_toml_files_outside_other_builds_are_read() {
    let e = |n: &str| format!("[[struct]]\nname = \"{n}\"\n{META}");
    let c = load_files(&[
        ("a.toml", &e("A")),
        ("schema.json", "{}"),
        ("README", "x"),
        ("builds/y/a.toml", "not toml"),
    ])
    .unwrap();
    assert_eq!(c.structs.len(), 1);
}

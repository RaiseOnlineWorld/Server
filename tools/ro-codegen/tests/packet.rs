//! The packet-layer records (`[[packet]]`, catalog/udp/packet.toml): the committed catalog agrees
//! with the engine constants it cites, the build layer supplies the network version, validation
//! rejects broken layouts, and the generator writes the module and its document.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers outside #[test] functions"
)]

mod common;

use std::path::Path;

use common::{META, b, errors, mini};
use ro_codegen::generate::generate_to_string;
use ro_codegen::model::{ConstValue, PacketField, PacketRecord, PacketTy, Status};
use ro_codegen::{Catalog, ValidationError, load};

fn catalog() -> Catalog {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../catalog");
    load(&root, &b("2026-12-04")).unwrap()
}

fn record<'c>(c: &'c Catalog, name: &str) -> &'c PacketRecord {
    c.packets
        .iter()
        .find(|r| r.name == name)
        .unwrap_or_else(|| panic!("missing packet record {name}"))
}

fn field<'r>(r: &'r PacketRecord, name: &str) -> &'r PacketField {
    r.fields
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("missing field {}.{name}", r.name))
}

fn constant(c: &Catalog, name: &str) -> i64 {
    let k = c
        .constants
        .iter()
        .find(|k| k.name == name)
        .unwrap_or_else(|| panic!("missing constant {name}"));
    match k.value {
        Some(ConstValue::Int(v)) => v,
        Some(ConstValue::Hex(v)) => i64::try_from(v).unwrap(),
        ref other => panic!("{name}: {other:?}"),
    }
}

/// Bits of a fixed-width field.
fn width(f: &PacketField) -> i64 {
    match f.ty {
        PacketTy::Bool => 1,
        PacketTy::Uint => i64::from(f.bits.unwrap()),
        PacketTy::U8 => 8,
        PacketTy::U16 => 16,
        PacketTy::U32 => 32,
        PacketTy::F64 => 64,
        PacketTy::Bytes => i64::from(f.len.unwrap()) * 8,
        _ => panic!("{} has no fixed width", f.name),
    }
}

fn names(r: &PacketRecord) -> Vec<&str> {
    r.fields.iter().map(|f| f.name.as_str()).collect()
}

#[test]
fn the_four_records_are_in_wire_order_and_needed_by_phase_1() {
    let c = catalog();
    assert_eq!(
        names(record(&c, "StatelessHeader")),
        ["session_id", "client_id", "is_handshake"]
    );
    assert_eq!(
        names(record(&c, "HandshakePacket")),
        [
            "restart_handshake",
            "min_version",
            "cur_version",
            "packet_type",
            "sent_count",
            "network_version",
            "network_features",
            "secret_id",
            "timestamp",
            "cookie",
            "orig_cookie",
            "random_padding",
        ]
    );
    assert_eq!(
        names(record(&c, "PacketHeader")),
        [
            "history_word_count_code",
            "acked_seq",
            "seq",
            "history",
            "acked_history_seq",
            "has_packet_info",
            "jitter_clock_ms",
            "has_server_frame_time",
            "server_frame_time_ms",
        ]
    );
    assert_eq!(
        names(record(&c, "BunchHeader")),
        [
            "open_or_close",
            "open",
            "close",
            "close_reason",
            "is_replication_paused",
            "reliable",
            "ch_index",
            "has_package_map_exports",
            "has_must_be_mapped_guids",
            "partial",
            "ch_sequence",
            "partial_initial",
            "partial_custom_exports_final",
            "partial_final",
            "ch_name",
            "bunch_data_bits",
        ]
    );
    for r in &c.packets {
        assert_eq!(r.phase, Some(1), "{}", r.name);
        for f in &r.fields {
            assert!(
                !f.meaning.trim().is_empty(),
                "{}.{} has no meaning",
                r.name,
                f.name
            );
        }
    }
    assert_eq!(c.packets.len(), 4);
}

#[test]
fn record_widths_agree_with_the_engine_constants() {
    let c = catalog();
    let stateless = record(&c, "StatelessHeader");
    assert_eq!(
        width(field(stateless, "session_id")),
        constant(&c, "SESSION_ID_BITS")
    );
    assert_eq!(
        width(field(stateless, "client_id")),
        constant(&c, "CLIENT_ID_BITS")
    );

    // BASE_PACKET_SIZE_BITS: bHandshakePacket up to the network features.
    let handshake = record(&c, "HandshakePacket");
    let sum = |names: &[&str]| {
        names
            .iter()
            .map(|n| width(field(handshake, n)))
            .sum::<i64>()
    };
    let base = 1 + sum(&[
        "restart_handshake",
        "min_version",
        "cur_version",
        "packet_type",
        "sent_count",
        "network_version",
        "network_features",
    ]);
    assert_eq!(base, constant(&c, "BASE_PACKET_SIZE_BITS"));
    let body = sum(&["secret_id", "timestamp", "cookie"]);
    assert_eq!(base + body, constant(&c, "HANDSHAKE_PACKET_SIZE_BITS"));
    assert_eq!(
        base + body + sum(&["orig_cookie"]),
        constant(&c, "RESTART_RESPONSE_SIZE_BITS")
    );
    assert_eq!(
        i64::from(field(handshake, "cookie").len.unwrap()),
        constant(&c, "COOKIE_BYTES")
    );
    let padding = field(handshake, "random_padding");
    assert_eq!(
        i64::from(padding.max.unwrap()),
        constant(&c, "RANDOM_DATA_BASE_BYTES")
    );
    assert_eq!(
        i64::from(padding.min.unwrap()),
        constant(&c, "RANDOM_DATA_BASE_BYTES") - constant(&c, "RANDOM_DATA_VARIANCE_BYTES")
    );

    let header = record(&c, "PacketHeader");
    for seq in ["seq", "acked_seq"] {
        assert_eq!(width(field(header, seq)), constant(&c, "SEQUENCE_BITS"));
    }
    assert_eq!(
        1 << constant(&c, "SEQUENCE_BITS"),
        constant(&c, "MAX_PACKETID")
    );
    let history = field(header, "history");
    assert_eq!(
        i64::from(history.max.unwrap()),
        constant(&c, "NOTIFY_HISTORY_WORDS")
    );
    assert_eq!(
        constant(&c, "NOTIFY_HISTORY_WORDS") * 32,
        constant(&c, "HISTORY_WINDOW")
    );
    // The packed notify word: 4 + 14 + 14 bits.
    let packed = ["history_word_count_code", "acked_seq", "seq"];
    assert_eq!(
        packed.iter().map(|n| width(field(header, n))).sum::<i64>(),
        32
    );

    let bunch = record(&c, "BunchHeader");
    assert_eq!(
        i64::from(field(bunch, "ch_sequence").max.unwrap()),
        constant(&c, "MAX_CHSEQUENCE")
    );
    assert_eq!(
        i64::from(field(bunch, "bunch_data_bits").max.unwrap()),
        constant(&c, "MAX_PACKET_BYTES") * 8
    );
}

#[test]
fn network_version_comes_from_the_build_layer() {
    let c = catalog();
    let k = c
        .constants
        .iter()
        .find(|k| k.name == "NETWORK_VERSION")
        .unwrap();
    assert!(k.per_build);
    assert_eq!(k.value, Some(ConstValue::Hex(0xf300_96dd)));
    let merged = k
        .meta
        .merged
        .as_deref()
        .expect("merged from the build layer");
    assert_eq!(merged.changes, ["value"]);
    assert_eq!(merged.layer.status, Status::Verified);
    // Another build without a layer has no value: a validation error, never a silent default.
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../catalog");
    let other = load(&root, &b("1999-01-01")).unwrap();
    let missing = ro_codegen::validate(&other).into_iter().any(|e| {
        matches!(e, ValidationError::InvalidLayout { kind: "constant", ref key, .. } if key == "NETWORK_VERSION")
    });
    assert!(missing);
}

/// A record `P` with the given field list.
fn packet(fields: &str) -> String {
    format!("[[packet]]\nname = \"P\"\nmeaning = \"m\"\n{META}fields = [{fields}]\n")
}

fn invalid(files: &[(&str, &str)]) -> Vec<(String, String)> {
    errors(files)
        .into_iter()
        .filter_map(|e| match e {
            ValidationError::InvalidLayout { field, reason, .. } => Some((field, reason)),
            ValidationError::UnknownReference { field, target, .. } => Some((field, target)),
            _ => None,
        })
        .collect()
}

#[test]
fn broken_packet_layouts_are_errors() {
    let cases = [
        (
            r#"{ name = "pad", type = "rest_bytes", min = 1, max = 2, meaning = "m" },
               { name = "after", type = "bool", meaning = "m" }"#,
            "pad",
        ),
        (
            r#"{ name = "h", type = "notify_history", count = "nope", max = 2, meaning = "m" }"#,
            "h",
        ),
        (
            r#"{ name = "c", type = "uint", bits = 2, meaning = "m" },
               { name = "h", type = "notify_history", count = "c", max = 4, meaning = "m" }"#,
            "h",
        ),
        (
            r#"{ name = "w", type = "uint", bits = 40, meaning = "m" }"#,
            "w",
        ),
        (r#"{ name = "w", type = "uint", meaning = "m" }"#, "w"),
        (
            r#"{ name = "w", type = "u8", bits = 3, meaning = "m" }"#,
            "w",
        ),
        (
            r#"{ name = "s", type = "serialize_int", max = 1, meaning = "m" }"#,
            "s",
        ),
        (
            r#"{ name = "a", type = "u8", when = "b == 1", meaning = "m" },
               { name = "b", type = "bool", meaning = "m" }"#,
            "a",
        ),
        (
            r#"{ name = "t", type = "f64", meaning = "m" },
               { name = "a", type = "u8", when = "t == 1", meaning = "m" }"#,
            "a",
        ),
        (
            r#"{ name = "e", type = "bool", enum = "E", meaning = "m" }"#,
            "e",
        ),
        (
            r#"{ name = "e", type = "u8", enum = "Missing", meaning = "m" }"#,
            "e",
        ),
        (
            r#"{ name = "e", type = "uint", bits = 1, enum = "E", meaning = "m" }"#,
            "e",
        ),
    ];
    let enums = format!(
        "[[enum]]\nname = \"E\"\n{META}values = [{{ name = \"A\", value = 0 }}, {{ name = \"B\", value = 2 }}]\n"
    );
    for (fields, culprit) in cases {
        let text = packet(fields);
        let found = invalid(&[("p.toml", &text), ("e.toml", &enums)]);
        assert!(
            found.iter().any(|(field, _)| field == culprit),
            "{fields}: {found:?}"
        );
    }
    // The control case is clean.
    let ok = packet(
        r#"{ name = "c", type = "uint", bits = 2, meaning = "m" },
           { name = "e", type = "u8", enum = "E", when = "c >= 1", meaning = "m" },
           { name = "h", type = "notify_history", count = "c", max = 3, meaning = "m" },
           { name = "pad", type = "rest_bytes", min = 0, max = 4, meaning = "m" }"#,
    );
    assert_eq!(errors(&[("p.toml", &ok), ("e.toml", &enums)]), []);
}

#[test]
fn reset_constant_of_a_history_is_checked() {
    let typed = |value: i64, module: &str, ty: &str| {
        format!(
            "[[constant]]
name = \"RESET\"
{module}{ty}value = {{ int = {value} }}
{META}"
        )
    };
    let constant = |value: i64, module: &str| typed(value, module, "type = \"u8\"\n");
    let history = |reset: &str| {
        packet(&format!(
            r#"{{ name = "c", type = "uint", bits = 2, meaning = "m" }},
               {{ name = "h", type = "notify_history", count = "c", max = 3, reset = "{reset}", meaning = "m" }}"#
        ))
    };
    let module = "module = \"packet\"
";
    // The reset code of a 2-bit count is 3; `u8`, `u16` and `u32` convert to `u32`.
    let good = constant(3, module);
    assert_eq!(
        errors(&[("p.toml", &history("RESET")), ("k.toml", &good)]),
        []
    );
    for ty in ["u16", "u32"] {
        let other = typed(3, module, &format!("type = \"{ty}\"\n"));
        assert_eq!(
            errors(&[("p.toml", &history("RESET")), ("k.toml", &other)]),
            [],
            "{ty}"
        );
    }
    for (name, files) in [
        (
            "wrong value",
            vec![
                ("p.toml", history("RESET")),
                ("k.toml", constant(2, module)),
            ],
        ),
        (
            "other module",
            vec![("p.toml", history("RESET")), ("k.toml", constant(3, ""))],
        ),
        (
            "missing",
            vec![("p.toml", history("NOPE")), ("k.toml", good.clone())],
        ),
        // The generated code reads the constant with `u32::from` (G-Q-39): an untyped constant
        // (`i64`) or a signed or 64-bit one does not convert.
        (
            "untyped",
            vec![
                ("p.toml", history("RESET")),
                ("k.toml", typed(3, module, "")),
            ],
        ),
        (
            "type i32",
            vec![
                ("p.toml", history("RESET")),
                ("k.toml", typed(3, module, "type = \"i32\"\n")),
            ],
        ),
        (
            "type u64",
            vec![
                ("p.toml", history("RESET")),
                ("k.toml", typed(3, module, "type = \"u64\"\n")),
            ],
        ),
        (
            "not a history",
            vec![
                (
                    "p.toml",
                    packet(
                        r#"{ name = "c", type = "uint", bits = 2, reset = "RESET", meaning = "m" }"#,
                    ),
                ),
                ("k.toml", good.clone()),
            ],
        ),
    ] {
        let files: Vec<(&str, &str)> = files.iter().map(|(f, t)| (*f, t.as_str())).collect();
        let found = invalid(&files);
        assert!(
            found.iter().any(|(_, reason)| reason.contains("reset")),
            "{name}: {found:?}"
        );
    }
}

#[test]
fn constant_values_and_types_are_checked() {
    let k = |extra: &str| format!("[[constant]]\nname = \"K\"\n{extra}\n{META}");
    let typed_too_big = k("type = \"u8\"\nvalue = { int = 256 }");
    let typed_str = k("type = \"u8\"\nvalue = { str = \"x\" }");
    let no_value = k("");
    for text in [&typed_too_big, &typed_str, &no_value] {
        let found = errors(&[("k.toml", text)]);
        assert!(
            found.iter().any(|e| matches!(
                e,
                ValidationError::InvalidLayout {
                    kind: "constant",
                    ..
                }
            )),
            "{text}: {found:?}"
        );
    }
    // A per-build value in the base layer belongs into the build layer.
    let in_base = k("per_build = true\nvalue = { hex = \"0x1\" }");
    let found = errors(&[("k.toml", &in_base)]);
    assert!(
        found
            .iter()
            .any(|e| matches!(e, ValidationError::BuildValueInBase { .. })),
        "{found:?}"
    );
    let fits = k("type = \"u32\"\nvalue = { hex = \"0xf30096dd\" }");
    assert_eq!(errors(&[("k.toml", &fits)]), []);
}

#[test]
fn generator_writes_the_packet_module_and_document() {
    let generated = generate_to_string(&mini()).unwrap();
    let code = &generated.rust["packet.rs"];
    assert!(code.contains("pub struct MiniPacket"), "{code}");
    assert!(code.contains("pub fn encode("));
    assert!(code.contains("pub fn decode("));
    assert!(generated.rust["mod.rs"].contains("pub mod packet;"));
    let docs = &generated.docs["packet.md"];
    assert!(docs.contains("## MiniPacket"), "{docs}");
    assert!(generated.docs["index.md"].contains("packet.md"));

    // The committed catalog: constants of module `packet` go into packet.rs, not constants.rs.
    let generated = generate_to_string(&catalog()).unwrap();
    let code = &generated.rust["packet.rs"];
    for item in [
        "pub const MAX_PACKET_BYTES: u32 = 1024;",
        "pub const NETWORK_VERSION: u32 = 0xf30096dd;",
        "pub const HISTORY_WINDOW: u32 = 256;",
        "pub const MAX_CHANNELS: u32 = 32767;",
        "pub struct HandshakePacket",
        "pub struct PacketHeader",
        "pub struct BunchHeader",
        "pub struct StatelessHeader",
        "pub const PACKET_HEADER_RESET_HISTORY_CODE: u8 = 15;",
        // The history count compares with the catalog constant, not a literal (R-PROTO-5).
        "u32::from(PACKET_HEADER_RESET_HISTORY_CODE)",
    ] {
        assert!(code.contains(item), "packet.rs lacks `{item}`");
    }
    assert!(!generated.rust["constants.rs"].contains("MAX_PACKET_BYTES"));
}

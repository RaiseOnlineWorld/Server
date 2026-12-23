//! Who vouches for what after a build layer was merged.

mod common;

use common::{META, class, errors, handles, load_files, opcode, warnings};
use ro_codegen::ValidationError as E;
use ro_codegen::model::{Merged, Origin, Status};

const GUESSED: &str = "source = \"old notes\"\nstatus = \"guessed\"\n";

fn origin(source: &str, status: Status) -> Origin {
    Origin {
        source: source.into(),
        status,
    }
}

fn not_verified(kind: &'static str, key: &str, field: &str, status: Status, source: &str) -> E {
    E::Phase1NotVerified {
        kind,
        key: key.into(),
        field: field.into(),
        status,
        source: source.into(),
    }
}

#[test]
fn a_verified_handle_layer_does_not_verify_a_guessed_class() {
    let base = class(
        "phase = 1",
        r#"{ name = "f", type = "bool", meaning = "m" }"#,
    )
    .replace(META, GUESSED);
    let layer = handles(&["f"]);
    let files = [("a.toml", &*base), ("builds/x/l.toml", &*layer)];
    let c = load_files(&files).unwrap();
    let class = &c.udp_classes[0];
    assert_eq!(class.fields[0].handle, Some(1));
    assert_eq!(
        (&*class.meta.source, class.meta.status),
        ("old notes", Status::Guessed)
    );
    assert_eq!(
        class.fields[0].status, None,
        "the field still has the status of the base"
    );
    assert_eq!(
        class.meta.merged.as_deref(),
        Some(&Merged {
            base: origin("old notes", Status::Guessed),
            layer: origin("test", Status::Verified),
            changes: vec!["fields/f/handle".into()],
        })
    );
    assert_eq!(errors(&files), []);
    assert_eq!(
        warnings(&files),
        [not_verified(
            "udp_class",
            "C",
            "",
            Status::Guessed,
            "old notes"
        )]
    );
}

#[test]
fn a_layer_that_changes_one_tcp_field_does_not_verify_the_others() {
    let fields = r#"{ name = "a", type = "u8", meaning = "m", unit = "count", range = "0..=9" },
        { name = "b", type = "bytes", len = { fixed = 4 }, meaning = "m" }"#;
    let base = opcode("phase = 1", fields).replace(META, GUESSED);
    let layer = |status: &str| {
        format!(
            "[[opcode]]\nid = 0x10\n{META}[[opcode.sub_opcodes]]\ndirection = \"s2c\"\n{META}\
             fields = [{{ name = \"b\", len = {{ fixed = 8 }}{status} }}]\n"
        )
    };
    let (silent, explicit) = (layer(""), layer(", status = \"verified\""));

    let files = [("a.toml", &*base), ("builds/x/l.toml", &*silent)];
    let c = load_files(&files).unwrap();
    let message = &c.tcp[0].sub_opcodes[0];
    assert_eq!(message.meta.status, Status::Guessed);
    assert_eq!(
        (message.fields[0].status, message.fields[1].status),
        (None, None)
    );
    let merged = message.meta.merged.as_deref().unwrap();
    assert_eq!(merged.changes, ["fields/b/len"]);
    assert_eq!(merged.layer, origin("test", Status::Verified));
    let warning = not_verified(
        "tcp_message",
        "0x10/- s2c",
        "",
        Status::Guessed,
        "old notes",
    );
    assert_eq!(warnings(&files), std::slice::from_ref(&warning));

    // With its own status the changed field is verified, and only that one.
    let files = [("a.toml", &*base), ("builds/x/l.toml", &*explicit)];
    let c = load_files(&files).unwrap();
    let fields = &c.tcp[0].sub_opcodes[0].fields;
    assert_eq!(
        (fields[0].status, fields[1].status),
        (None, Some(Status::Verified))
    );
    assert_eq!(warnings(&files), [warning]);
    // The message has its own provenance; nothing was contributed to the opcode.
    assert_eq!(c.tcp[0].meta.merged.as_deref().unwrap().changes, [""; 0]);
}

#[test]
fn a_guessed_layer_is_reported_under_a_verified_base() {
    let base = class(
        "phase = 1",
        r#"{ name = "f", type = "bool", meaning = "m" }"#,
    );
    let layer = handles(&["f"]).replace(META, GUESSED);
    let files = [("a.toml", &*base), ("builds/x/l.toml", &*layer)];
    assert_eq!(
        load_files(&files).unwrap().udp_classes[0].meta.status,
        Status::Verified
    );
    assert_eq!(
        warnings(&files),
        [not_verified(
            "udp_class",
            "C",
            "",
            Status::Guessed,
            "old notes"
        )]
    );
}

#[test]
fn a_layer_that_restates_every_value_of_the_record_takes_it_over() {
    let fields = r#"{ name = "a", type = "bool", meaning = "m" },
        { name = "b", type = "bool", meaning = "m", status = "observed" },
        { name = "c", type = "bool", meaning = "m" }"#;
    let base = class("phase = 1", fields).replace(META, GUESSED);
    let layer = format!(
        "[[class]]\nname = \"C\"\npath = \"/C\"\nphase = 1\n{META}fields = [\
         {{ name = \"a\", handle = 1 }}, {{ name = \"b\", handle = 2 }},\
         {{ name = \"c\", handle = 3, status = \"verified\" }}]\n"
    );
    let files = [("a.toml", &*base), ("builds/x/l.toml", &*layer)];
    let c = load_files(&files).unwrap();
    let class = &c.udp_classes[0];
    assert_eq!(
        (&*class.meta.source, class.meta.status),
        ("test", Status::Verified)
    );
    // The fields do not follow: without a status of their own they keep that of the base.
    let status: Vec<_> = class.fields.iter().map(|f| f.status).collect();
    assert_eq!(
        status,
        [
            Some(Status::Guessed),
            Some(Status::Observed),
            Some(Status::Verified)
        ]
    );
    assert_eq!(
        warnings(&files),
        [
            not_verified("udp_class", "C", "a", Status::Guessed, "old notes"),
            not_verified("udp_class", "C", "b", Status::Observed, "old notes"),
        ]
    );
}

#[test]
fn an_enum_is_only_taken_over_with_all_its_values() {
    let values = |v: &str| format!("values = [{v}]\n");
    let (a, b) = (
        r#"{ name = "A", value = 1 }"#,
        r#"{ name = "B", value = 2 }"#,
    );
    let base = format!(
        "[[enum]]\nname = \"E\"\n{GUESSED}{}",
        values(&format!("{a}, {b}"))
    );
    let status = |v: &str| {
        let layer = format!("[[enum]]\nname = \"E\"\n{META}{}", values(v));
        load_files(&[("a.toml", &base), ("builds/x/l.toml", &layer)])
            .unwrap()
            .enums[0]
            .meta
            .status
    };
    assert_eq!(status(a), Status::Guessed);
    assert_eq!(status(&format!("{a}, {b}")), Status::Verified);
}

#[test]
fn records_without_an_override_have_no_merge_information() {
    let c = load_files(&[("a.toml", &class("", "")), ("builds/x/l.toml", "")]).unwrap();
    assert_eq!(c.udp_classes[0].meta.merged, None);
}

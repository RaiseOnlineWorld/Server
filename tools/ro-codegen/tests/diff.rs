//! `ro_codegen::diff`: two builds of a small made-up catalog.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers outside #[test] functions"
)]

mod common;

use common::{META, b, class, fx, handles, write};
use ro_codegen::diff::{CatalogDiff, DiffError, RecordChange, ValueDiff, diff};
use ro_codegen::load;

/// The enum `E` with `values`.
fn enum_e(values: &str) -> String {
    format!("[[enum]]\nname = \"E\"\n{META}values = [{values}]\n")
}

const VALUES: &str = r#"{ name = "A", value = 0 }, { name = "B", value = 1 }"#;

/// Class `C` with the fields `f` and `g`, an RPC with an enum parameter and one TCP opcode with the
/// messages `hello` (sub-opcode 1) and `bye` (2), all with matrix settings.
fn base() -> String {
    let message = |id: u8, name: &str| {
        format!(
            "[[opcode.sub_opcodes]]\nsub_id = {id}\ndirection = \"s2c\"\nname = \"{name}\"\n\
             phase = 1\nimpl = \"implemented\"\n{META}\
             fields = [{{ name = \"a\", type = \"u8\" }}, {{ name = \"b\", type = \"u16\" }}]\n"
        )
    };
    format!(
        "{}{}[[rpc]]\nclass = \"C\"\nname = \"Say\"\ndirection = \"s2c\"\nphase = 1\n\
         impl = \"implemented\"\n{META}params = [{{ name = \"p\", type = \"enum:E\", bits = 8 }}]\n\
         [[opcode]]\nid = 0x10\nname = \"op\"\ngroup = \"g\"\n{META}{}{}",
        class(
            "",
            r#"{ name = "f", type = "bool" }, { name = "g", type = "bool" }"#
        ),
        enum_e(VALUES),
        message(1, "hello"),
        message(2, "bye"),
    )
}

/// The layer of a build: the handles of `f` and `g` and the index of the RPC.
fn layer(fields: &[&str], index: u16) -> String {
    format!(
        "{}[[rpc]]\nclass = \"C\"\nname = \"Say\"\nindex = {index}\n{META}",
        handles(fields)
    )
}

const MATRIX: (&str, &str) = ("implementation-matrix.toml", "closed_phase = 0\n");

/// The difference between build `old` and build `new` of one catalog.
fn between(base: &str, old: &str, new: &str) -> CatalogDiff {
    let dir = write(&[
        MATRIX,
        ("a.toml", base),
        ("builds/old/a.toml", old),
        ("builds/new/a.toml", new),
    ]);
    let load = |build| load(dir.path(), &b(build)).unwrap();
    diff(&load("old"), &load("new")).unwrap()
}

/// The difference between two catalogs with the same layer.
fn between_bases(old: &str, new: &str) -> CatalogDiff {
    let layer = layer(&["f", "g"], 4);
    let load = |base: &str| {
        let dir = write(&[MATRIX, ("a.toml", base), ("builds/x/a.toml", &layer)]);
        load(dir.path(), &b("x")).unwrap()
    };
    diff(&load(old), &load(new)).unwrap()
}

fn value(path: &str, from: Option<&str>, to: Option<&str>) -> ValueDiff {
    ValueDiff {
        path: path.to_owned(),
        from: from.map(str::to_owned),
        to: to.map(str::to_owned),
        wire: true,
    }
}

/// The only differing record, as (kind, key, change).
#[track_caller]
fn single(d: &CatalogDiff) -> (&'static str, &str, &RecordChange) {
    match &d.records[..] {
        [r] => (r.kind, &r.key, &r.change),
        other => panic!("one record expected: {other:?}"),
    }
}

#[test]
fn a_changed_handle_is_reported() {
    let d = between(
        &base(),
        &layer(&["f", "g"], 4),
        &layer(&["g", "f"], 4), // f 1 -> 2, g 2 -> 1
    );
    let want = RecordChange::Changed(vec![
        value("fields/f/handle", Some("1"), Some("2")),
        value("fields/g/handle", Some("2"), Some("1")),
    ]);
    assert_eq!(single(&d), ("udp_class", "C", &want));
}

#[test]
fn a_changed_rpc_index_is_reported_and_costs_the_row_its_verified() {
    let d = between(&base(), &layer(&["f", "g"], 4), &layer(&["f", "g"], 5));
    let want = RecordChange::Changed(vec![value("index", Some("4"), Some("5"))]);
    assert_eq!(single(&d), ("rpc", "C.Say", &want));
    let row = d.records[0].message.as_ref().unwrap();
    assert_eq!((row.id.as_str(), row.phase), ("rpc:C.Say", Some(1)));
    assert_eq!(d.lost_verified["rpc:C.Say"], "rpc `C.Say` changed");
    assert_eq!(d.lost_verified.len(), 1);
}

#[test]
fn a_removed_record_is_reported_with_its_matrix_row() {
    let old = layer(&["f", "g"], 4);
    let new = format!(
        "{old}[[opcode]]\nid = 0x10\n{META}[[opcode.sub_opcodes]]\nsub_id = 2\n\
         direction = \"s2c\"\nremoved = true\n{META}"
    );
    let d = between(&base(), &old, &new);
    assert_eq!(
        single(&d),
        ("tcp_message", "0x10/0x02 s2c", &RecordChange::Removed)
    );
    assert_eq!(d.records[0].message.as_ref().unwrap().id, "tcp:0x10:bye");
    assert_eq!(d.lost_verified["tcp:0x10:bye"], "the message is gone");
}

#[test]
fn equal_builds_give_an_empty_report() {
    let layer = layer(&["f", "g"], 4);
    let d = between(&base(), &layer, &layer);
    assert!(d.is_empty(), "{d}");
    // Vacuum guard: the class, the enum, the RPC and two messages were compared.
    assert_eq!(d.compared, 5);
    assert!(d.lost_verified.is_empty());
    // The TCP messages come from the base in both builds: equal, but not checked.
    let unproven: Vec<_> = d.unproven.iter().map(String::as_str).collect();
    assert_eq!(unproven, ["tcp:0x10:bye", "tcp:0x10:hello"]);
}

#[test]
fn the_same_build_twice_is_not_unproven() {
    let base = base();
    let d = between_bases(&base, &base);
    assert_eq!(d.compared, 5);
    assert!(d.is_empty() && d.unproven.is_empty(), "{d}");
}

#[test]
fn a_moved_enum_value_names_the_messages_that_use_it() {
    let moved =
        r#"{ name = "A", value = 0 }, { name = "N", value = 1 }, { name = "B", value = 2 }"#;
    let d = between_bases(&base(), &base().replace(VALUES, moved));
    let want = RecordChange::Changed(vec![
        value("values/B/value", Some("1"), Some("2")),
        value("values/N", None, Some("place 2 of 3: value 1")),
    ]);
    assert_eq!(single(&d), ("enum", "E", &want));
    let used: Vec<_> = d.records[0].used_by.iter().map(String::as_str).collect();
    assert_eq!(used, ["rpc:C.Say"]);
    assert_eq!(d.lost_verified["rpc:C.Say"], "enum `E` changed");
}

#[test]
fn a_message_with_another_number_or_direction_is_one_change() {
    let number = base().replace("sub_id = 2", "sub_id = 7");
    let want = RecordChange::Changed(vec![value("sub_id", Some("2"), Some("7"))]);
    let d = between_bases(&base(), &number);
    assert_eq!(single(&d), ("tcp_message", "0x10/0x07 s2c", &want));

    let direction = base().replace(
        "sub_id = 2\ndirection = \"s2c\"",
        "sub_id = 2\ndirection = \"c2s\"",
    );
    let want = RecordChange::Changed(vec![value("direction", Some("s2c"), Some("c2s"))]);
    let d = between_bases(&base(), &direction);
    assert_eq!(single(&d), ("tcp_message", "0x10/0x02 c2s", &want));
}

#[test]
fn added_removed_and_reordered_fields_are_reported() {
    let fields = r#"{ name = "a", type = "u8" }, { name = "b", type = "u16" }"#;
    let hello = |new: &str| base().replacen(fields, new, 1);
    let d = between_bases(
        &base(),
        &hello(r#"{ name = "c", type = "u32" }, { name = "b", type = "u16" }"#),
    );
    let want = RecordChange::Changed(vec![
        value("fields/a", Some("place 1 of 2: type u8"), None),
        value("fields/c", None, Some("place 1 of 2: type u32")),
    ]);
    assert_eq!(single(&d), ("tcp_message", "0x10/0x01 s2c", &want));

    let d = between_bases(
        &base(),
        &hello(r#"{ name = "b", type = "u16" }, { name = "a", type = "u8" }"#),
    );
    let want = RecordChange::Changed(vec![value("fields (order)", Some("a, b"), Some("b, a"))]);
    assert_eq!(single(&d), ("tcp_message", "0x10/0x01 s2c", &want));
}

#[test]
fn a_change_of_our_own_notes_is_not_a_wire_change() {
    let noted = base().replacen("type = \"u8\" }", "type = \"u8\", meaning = \"m\" }", 1);
    let d = between_bases(&base(), &noted);
    assert_eq!(d.records.len(), 1);
    assert!(!d.records[0].is_wire());
    assert!(d.lost_verified.is_empty(), "{d}");
}

#[test]
fn a_number_copied_from_the_old_layer_is_not_verified() {
    let old = layer(&["f", "g"], 4);
    let head = "name = \"Say\"\nindex = 4\nsource = \"test\"\nstatus = ";
    let new = old.replace(
        &format!("{head}\"verified\""),
        &format!("{head}\"guessed\""),
    );
    assert_ne!(old, new, "vacuum guard: the layer of the RPC");
    let d = between(&base(), &old, &new);
    assert!(d.is_empty(), "{d}");
    assert_eq!(d.lost_verified["rpc:C.Say"], "its build layer is `guessed`");
}

#[test]
fn a_message_under_another_opcode_loses_its_verified() {
    let d = between_bases(&base(), &base().replace("id = 0x10", "id = 0x11"));
    let keys: Vec<_> = d.records.iter().map(|r| r.key.as_str()).collect();
    assert_eq!(keys, ["0x11/0x01 s2c", "0x11/0x02 s2c"]);
    let lost: Vec<_> = d.lost_verified.keys().map(String::as_str).collect();
    assert_eq!(lost, ["tcp:0x11:bye", "tcp:0x11:hello"]);
}

#[test]
fn a_build_without_a_layer_is_refused() {
    let dir = write(&[
        ("a.toml", &base()),
        ("builds/old/a.toml", &layer(&["f", "g"], 4)),
    ]);
    let load = |build| load(dir.path(), &b(build)).unwrap();
    let error = diff(&load("old"), &load("new")).unwrap_err();
    assert!(matches!(&error, DiffError::NoLayer(x) if x.as_str() == "new"));
}

#[test]
fn every_kind_of_record_can_be_compared() {
    // The example catalog has every record kind; writing each as TOML must work.
    let mini = load(&fx("mini"), &b("2026-12-04")).unwrap();
    let counts = mini.record_counts();
    let records: usize = counts
        .iter()
        .filter(|(kind, _)| *kind != "tcp_opcode")
        .map(|(_, n)| n)
        .sum();
    for (kind, n) in counts {
        assert!(n > 0, "vacuum guard: no {kind} in the example catalog");
    }
    let d = diff(&mini, &mini).unwrap();
    assert!(d.is_empty(), "{d}");
    assert_eq!(d.compared, records);
}

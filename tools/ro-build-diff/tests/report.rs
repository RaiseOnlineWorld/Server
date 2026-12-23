//! The whole comparison over a small made-up repository with two client builds.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]

use std::fs;
use std::path::Path;
use std::process::Command;

use ro_build_diff::finding::{Area, Danger, Finding};
use ro_build_diff::{Options, Report, run};
use ro_util::ClientBuild;
use sha2::{Digest, Sha256};
use tempfile::TempDir;

const META: &str = "source = \"test\"\nstatus = \"verified\"\n";

const MAPPING: &str = r#"
target = "content.item_base"
kind = "imported"
status = "verified"
basis = "test"
key = ["item_base_id"]

[[source]]
file = "dump_ram_ITEMBASE.jsonl"
table = "ITEMBASE"

[[column]]
target = "item_base_id"
source = "Num"
ty = "integer"

[[column]]
target = "damage"
source = "Damage"
ty = "integer"

[[column]]
target = "name"
source = "strName"
ty = "text"
"#;

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// One catalog with an RPC, a TCP message and an enum, and the layers of both builds.
fn catalog(root: &Path, new_index: u16) {
    write(
        root,
        "catalog/base.toml",
        &format!(
            "[[enum]]\nname = \"EMood\"\n{META}values = [{{ name = \"Calm\", value = 0 }}]\n\
             [[class]]\nname = \"Hero_C\"\npath = \"/Hero\"\n{META}\
             [[rpc]]\nclass = \"Hero_C\"\nname = \"ClientSay\"\ndirection = \"s2c\"\nphase = 2\n\
             impl = \"implemented\"\n{META}params = [{{ name = \"mood\", type = \"enum:EMood\", bits = 8 }}]\n\
             [[opcode]]\nid = 0x10\nname = \"op\"\ngroup = \"g\"\n{META}\
             [[opcode.sub_opcodes]]\ndirection = \"s2c\"\nname = \"hello\"\nphase = 2\n\
             impl = \"implemented\"\n{META}fields = [{{ name = \"a\", type = \"u8\" }}]\n"
        ),
    );
    write(
        root,
        "catalog/implementation-matrix.toml",
        "closed_phase = 0\n",
    );
    for (build, index) in [("old", 4), ("new", new_index)] {
        write(
            root,
            &format!("catalog/builds/{build}/rpcs.toml"),
            &format!(
                "[[class]]\nname = \"Hero_C\"\nchecksum = 1\nnet_field_count = 9\n{META}\
                 [[rpc]]\nclass = \"Hero_C\"\nname = \"ClientSay\"\nindex = {index}\n{META}"
            ),
        );
    }
}

/// A snapshot whose only file is the item table.
fn snapshot(root: &Path, build: &str, items: &str) {
    let file = "dump_ram_ITEMBASE.jsonl";
    let dir = format!("data/builds/{build}");
    write(root, &format!("{dir}/{file}"), items);
    let sha256 = hex::encode(Sha256::digest(items.as_bytes()));
    write(
        root,
        &format!("{dir}/manifest.toml"),
        &format!(
            "client_build = \"{build}\"\ncreated_at = \"2026-12-22T00:00:00Z\"\ngenerated_by = \"t\"\n\
             [source_root]\nramtables = \"dump-{build}\"\n[[file]]\npath = \"{file}\"\n\
             origin = \"ramtables\"\nsha256 = \"{sha256}\"\nrows = {}\n",
            items.lines().count()
        ),
    );
}

fn item(id: u32, name: &str, damage: u32) -> String {
    format!("{{\"Num\":{id},\"strName\":\"{name}\",\"Damage\":{damage}}}\n")
}

/// The mapping, a migration and the code that name what the builds change.
fn repository() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "docs/data/mapping/item_base.toml", MAPPING);
    write(
        root,
        "migrations/content/0001_items.sql",
        "\nCREATE TABLE content.item_base (item_base_id integer);\n",
    );
    write(
        root,
        "crates/game/src/items.rs",
        "// one\nconst SQL: &str = \"SELECT damage FROM content.item_base\";\n",
    );
    write(
        root,
        "crates/game/src/say.rs",
        "fn say() -> ClientSayParams {}\n",
    );
    dir
}

/// The type list of a client with the calls of `Hero_C` as (name, flags, parameter type).
fn types(root: &Path, build: &str, calls: &[(&str, &str, &str)], calm: i64) {
    let funcs: Vec<String> = calls
        .iter()
        .map(|(name, flags, ty)| {
            format!(
                "{{\"name\":\"{name}\",\"flags\":\"{flags}\",\
                 \"params\":[{{\"name\":\"p\",\"type\":\"{ty}\"}}]}}"
            )
        })
        .collect();
    write(
        root,
        &format!("types/{build}.jsonl"),
        &format!(
            "{{\"kind\":\"meta\",\"pe_hash\":\"{build}\"}}\n\
             {{\"kind\":\"enum\",\"name\":\"EUnused\",\"entries\":[{{\"name\":\"Calm\",\"value\":{calm}}}]}}\n\
             {{\"kind\":\"class\",\"name\":\"Hero_C\",\"props\":[],\"funcs\":[{}]}}\n\
             {{\"kind\":\"summary\",\"errors\":0}}\n",
            funcs.join(",")
        ),
    );
}

fn options(root: &Path) -> Options {
    let types = |build: &str| root.join(format!("types/{build}.jsonl"));
    Options {
        from: ClientBuild::new("old").unwrap(),
        to: ClientBuild::new("new").unwrap(),
        root: root.to_owned(),
        from_catalog: root.join("catalog"),
        to_catalog: root.join("catalog"),
        builds_dir: root.join("data/builds"),
        types: types("new").is_file().then(|| (types("old"), types("new"))),
    }
}

#[track_caller]
fn find<'r>(report: &'r Report, title: &str) -> &'r Finding {
    let mut found = report.findings.iter().filter(|f| f.title.contains(title));
    match (found.next(), found.next()) {
        (Some(finding), None) => finding,
        _ => panic!("one finding `{title}` expected:\n{}", report.render(None)),
    }
}

fn not_checked(report: &Report) -> Vec<&str> {
    report.not_checked.iter().map(|n| n.what.as_str()).collect()
}

const RELIABLE_TO_CLIENT: &str = "0x10000C0";
const TO_SERVER: &str = "0x200040";

/// Both builds with a changed call number, item rows and client calls.
fn changed_repository() -> TempDir {
    let dir = repository();
    let root = dir.path();
    catalog(root, 5);
    snapshot(root, "old", &(item(1, "Knife", 4) + &item(2, "Sword", 7)));
    snapshot(
        root,
        "new",
        &(item(1, "Small Knife", 4) + &item(2, "Sword", 8) + &item(3, "Axe", 9)),
    );
    let say = ("ClientSay", RELIABLE_TO_CLIENT, "IntProperty");
    types(root, "old", &[say], 0);
    let longer = ("ClientSay", RELIABLE_TO_CLIENT, "Int64Property");
    types(
        root,
        "new",
        &[longer, ("ServerDance", TO_SERVER, "IntProperty")],
        1,
    );
    dir
}

#[test]
fn findings_are_sorted_by_danger_and_name_what_they_touch() {
    let dir = changed_repository();
    let report = run(&options(dir.path())).unwrap();
    let order: Vec<(Danger, Area)> = report.findings.iter().map(|f| (f.danger, f.area)).collect();
    let mut sorted = order.clone();
    sorted.sort();
    assert_eq!(order, sorted);

    let index = find(
        &report,
        "Call `Hero_C.ClientSay` (ClientSay) has another number",
    );
    assert_eq!(index.danger, Danger::Breaks);
    assert_eq!(index.details[0], "index: 4 -> 5");
    assert!(
        index
            .touches
            .catalog
            .contains("catalog/builds/new/rpcs.toml:7")
    );
    assert!(index.touches.code.contains("crates/game/src/say.rs:1"));

    let damage = find(&report, "1 row of `ITEMBASE` with other values");
    assert_eq!(
        (damage.danger, damage.area),
        (Danger::PlaysWrong, Area::Items)
    );
    assert_eq!(damage.details, ["2 \"Sword\": Damage 7 -> 8"]);
    let touches = &damage.touches;
    let mapping = "docs/data/mapping/item_base.toml fills content.item_base";
    assert!(touches.mappings.contains(mapping), "{touches:?}");
    assert!(
        touches
            .migrations
            .contains("migrations/content/0001_items.sql:2")
    );
    assert!(touches.code.contains("crates/game/src/items.rs:2"));

    let text = find(&report, "1 row of `ITEMBASE` with other texts");
    assert_eq!(text.danger, Danger::Harmless);
    let added = find(&report, "1 row of `ITEMBASE` new");
    assert_eq!(added.details, ["3 \"Axe\""]);
}

#[test]
fn calls_our_catalog_does_not_know_are_named_as_unknown() {
    let dir = changed_repository();
    let report = run(&options(dir.path())).unwrap();
    let new = find(&report, "Call `Hero_C.ServerDance` is new in the client");
    assert_eq!(new.danger, Danger::Unknown);
    assert_eq!(new.details, ["now: client to server (p: Int)"]);
    // Our catalog has ClientSay, so another form of it breaks the game.
    let form = find(&report, "Call `Hero_C.ClientSay` has another form");
    assert_eq!(form.danger, Danger::Breaks);
    assert_eq!(
        form.details,
        [
            "before: server to client, reliable (p: Int)",
            "now: server to client, reliable (p: Int64)"
        ]
    );
    let numbers = find(&report, "need their numbers read again: 1");
    assert_eq!(
        (numbers.danger, &numbers.details[..]),
        (Danger::Breaks, &["Hero_C".to_owned()][..])
    );
    let enums = find(
        &report,
        "1 changed enum that no message, mapping or code of ours names",
    );
    assert_eq!(enums.danger, Danger::Harmless);
    assert_eq!(
        enums.details,
        ["Enum `EUnused` has other values in the client: Calm: 0 -> 1"]
    );
}

#[test]
fn equal_builds_have_no_findings_but_say_what_was_not_proven() {
    let dir = repository();
    let root = dir.path();
    catalog(root, 4);
    for build in ["old", "new"] {
        snapshot(root, build, &item(1, "Knife", 4));
        types(root, build, &[("ClientSay", TO_SERVER, "IntProperty")], 0);
    }
    let report = run(&options(root)).unwrap();
    assert_eq!(report.findings, []);
    // Vacuum guard: all three comparisons ran.
    assert_eq!(report.compared.len(), 3, "{:?}", report.compared);
    assert_eq!(
        not_checked(&report),
        ["1 verified message the layer of new has no record for"]
    );
    assert_eq!(report.not_checked[0].details, ["tcp:0x10:hello"]);
}

#[test]
fn what_is_missing_is_said_and_nothing_to_compare_is_an_error() {
    let dir = repository();
    let root = dir.path();
    let error = run(&options(root)).unwrap_err().to_string();
    assert!(error.contains("nothing could be compared"), "{error}");

    for build in ["old", "new"] {
        snapshot(root, build, &item(1, "Knife", 4));
    }
    let report = run(&options(root)).unwrap();
    assert_eq!(
        not_checked(&report),
        [
            "The client's own list of calls, replicated fields, structs and enums",
            "Our protocol catalog: numbers and fields of all messages",
        ]
    );
    assert!(report.render(Some(1)).contains("## NOT CHECKED"));
}

#[test]
fn a_column_the_mapping_does_not_name_breaks_the_import() {
    let dir = repository();
    let root = dir.path();
    snapshot(root, "old", &item(1, "Knife", 4));
    let row = "{\"Num\":1,\"strName\":\"Knife\",\"Glow\":2}\n";
    snapshot(root, "new", row);
    let report = run(&options(root)).unwrap();
    let gained = find(&report, "`ITEMBASE` has new fields");
    assert_eq!(gained.danger, Danger::Breaks);
    assert_eq!(gained.details, ["Glow: in 1 row"]);
    let lost = find(&report, "`ITEMBASE` lost fields");
    assert_eq!(lost.danger, Danger::Breaks);
    assert_eq!(lost.details, ["Damage: in 1 row"]);
}

#[test]
fn a_file_that_is_no_type_list_is_refused() {
    let dir = changed_repository();
    let root = dir.path();
    for (text, reason) in [
        ("{\"kind\":\"other\"}\n", "unknown kind `other`"),
        ("not json\n", "line 1"),
        ("{\"kind\":\"meta\"}\n", "no network call found"),
    ] {
        write(root, "types/new.jsonl", text);
        let error = format!("{:#}", run(&options(root)).unwrap_err());
        assert!(error.contains(reason), "{error}");
    }
}

#[test]
fn the_command_writes_the_whole_report_and_prints_a_short_one() {
    let dir = changed_repository();
    let root = dir.path();
    let mut old = String::new();
    let mut new = String::new();
    for id in 1..=4 {
        old.push_str(&item(id, "Knife", 4));
        new.push_str(&item(id, "Knife", 5));
    }
    snapshot(root, "old", &old);
    snapshot(root, "new", &new);
    let run = |arguments: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_ro-build-diff"))
            .args(["--from", "old", "--root"])
            .arg(root)
            .args(arguments)
            .output()
            .unwrap();
        (
            output.status.code(),
            String::from_utf8(output.stdout).unwrap(),
        )
    };
    let (code, printed) = run(&["--to", "new", "--show", "2"]);
    assert_eq!(code, Some(1), "{printed}");
    let written = fs::read_to_string(root.join("tmp/build-diff/old_new.md")).unwrap();
    let line = "- 4 \"Knife\": Damage 4 -> 5";
    assert!(written.contains(line), "{written}");
    assert!(!printed.contains(line), "{printed}");
    assert!(
        printed.contains("… and 2 more, in the report file"),
        "{printed}"
    );

    let (code, _) = run(&["--to", "missing"]);
    assert_eq!(code, Some(2));
}

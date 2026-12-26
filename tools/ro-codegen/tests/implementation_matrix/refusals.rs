//! The decided refusals (Phase 8 Task 2; K112, K219 (7)): the keys `refusal` and `never_sent`, their
//! checks, their count in the matrix document, and that no production code builds a record that is
//! never sent.

use super::*;
use std::collections::BTreeSet;

use ro_codegen::ident;

/// `refusal` with this level and answer.
fn refusal(level: &str, answer: &str) -> String {
    format!(
        "refusal = {{ level = \"{level}\", answer = \"{answer}\", decision = \"K218\", reason = \"why\" }}"
    )
}

const NEVER: &str = "never_sent = { decision = \"K207\", reason = \"why\" }";

/// An RPC `C.<name>` with further keys, owned by phase 1.
fn rpc(name: &str, direction: &str, keys: &str) -> String {
    format!(
        "[[rpc]]\nclass = \"C\"\nname = \"{name}\"\ndirection = \"{direction}\"\nphase = 1\n{keys}\n{META}\n"
    )
}

fn catalog(rpcs: &[String]) -> Catalog {
    let dir = write(&[
        ("rpc.toml", &rpcs.concat()),
        ("implementation-matrix.toml", &settings(0)),
    ]);
    load_dir(dir.path())
}

/// The matrix errors of one RPC with `keys`, beside a c2s RPC, an s2c one and one never sent.
fn errors_of(direction: &str, keys: &str) -> Vec<String> {
    matrix_errors(&catalog(&[
        rpc("Subject", direction, keys),
        rpc("Told", "s2c", "impl = \"implemented\""),
        rpc("Asked", "c2s", "impl = \"implemented\""),
        rpc("Silent", "s2c", &format!("impl = \"implemented\"\n{NEVER}")),
    ]))
}

#[test]
fn a_refusal_without_a_decision_is_invalid() {
    // No key at all: the file does not load.
    let dir = write(&[(
        "rpc.toml",
        &rpc(
            "R",
            "c2s",
            "impl = \"implemented\"\nrefusal = { level = \"low\", answer = \"none\", reason = \"why\" }",
        ),
    )]);
    let err = load(dir.path(), &b("x")).err().map(|e| e.to_string());
    assert!(
        err.as_deref().is_some_and(|e| e.contains("decision")),
        "{err:?}"
    );
    for decision in ["", "K", "yes", "K12a", "218"] {
        let keys = format!(
            "impl = \"implemented\"\n{}",
            refusal("low", "none").replace("K218", decision)
        );
        assert_eq!(
            errors_of("c2s", &keys),
            [format!(
                "rpc `C.Subject`: `refusal`: `decision` is `{decision}`, expected a user decision \
                 such as `K207`"
            )]
        );
    }
    let keys = format!(
        "impl = \"implemented\"\n{}",
        refusal("low", "none").replace("why", " ")
    );
    assert_eq!(
        errors_of("c2s", &keys),
        ["rpc `C.Subject`: `refusal` needs a `reason`"]
    );
}

#[test]
fn a_server_record_has_no_refusal_level() {
    let refused = format!("impl = \"implemented\"\n{}", refusal("low", "none"));
    assert_eq!(errors_of("c2s", &refused), [] as [&str; 0]);
    assert_eq!(
        errors_of("s2c", &refused),
        ["rpc `C.Subject`: `refusal` on a record the client does not send (K219)"]
    );
    let never = format!("impl = \"implemented\"\n{NEVER}");
    assert_eq!(errors_of("s2c", &never), [] as [&str; 0]);
    assert_eq!(
        errors_of("c2s", &never),
        ["rpc `C.Subject`: `never_sent` on a record the server does not send (K219)"]
    );
}

#[test]
fn a_refusal_on_an_unimplemented_record_is_invalid() {
    for state in ["none", "stub"] {
        let want = [format!(
            "rpc `C.Subject`: a decided record is `implemented`, not `{state}` (K219 (7))"
        )];
        let keys = |mark: &str| format!("impl = \"{state}\"\n{mark}");
        assert_eq!(errors_of("c2s", &keys(&refusal("high", "none"))), want);
        assert_eq!(errors_of("s2c", &keys(NEVER)), want);
    }
}

/// An answer is `none` or a record the server sends.
#[test]
fn the_answer_of_a_refusal_is_a_record_the_server_sends() {
    let with = |answer: &str| {
        errors_of(
            "c2s",
            &format!("impl = \"implemented\"\n{}", refusal("expected", answer)),
        )
    };
    assert_eq!(with("rpc:C.Told"), [] as [&str; 0]);
    for answer in ["", "rpc:C.Asked", "rpc:C.Missing", "C.Told"] {
        assert_eq!(
            with(answer),
            [format!(
                "rpc `C.Subject`: `refusal`: `answer` is `{answer}`, expected `none` or the id of a \
                 record the server sends"
            )]
        );
    }
    assert_eq!(
        with("rpc:C.Silent"),
        ["rpc `C.Subject`: `refusal`: the answer `rpc:C.Silent` is never sent (its `never_sent`)"]
    );
}

#[test]
fn layouts_of_one_tcp_key_are_refused_together() {
    let message = |name: &str, value: u8, keys: &str| {
        format!(
            "[[opcode.sub_opcodes]]\nsub_id = 1\ndirection = \"c2s\"\nwhen = \"kind == {value}\"\n\
             name = \"{name}\"\nphase = 1\nimpl = \"implemented\"\n{keys}\n{META}\
             fields = [{{ name = \"kind\", type = \"u8\" }}]\n"
        )
    };
    let found = |second: &str| {
        let file = format!(
            "[[opcode]]\nid = 0x10\nname = \"op\"\ngroup = \"g\"\n{META}{}{}",
            message("first", 1, &refusal("low", "none")),
            message("second", 2, second)
        );
        let dir = write(&[
            ("tcp.toml", &file),
            ("implementation-matrix.toml", &settings(0)),
        ]);
        matrix_errors(&load_dir(dir.path()))
    };
    assert_eq!(found(&refusal("low", "none")), [] as [&str; 0]);
    let one = found("");
    assert!(
        matches!(&one[..], [e] if e.contains("refuse all of them or none")),
        "{one:?}"
    );
}

/// The three kinds are counted apart and listed with their reason; the totals above count them as
/// implemented rows.
#[test]
fn the_document_counts_the_three_kinds_apart() {
    let implemented = |mark: &str| format!("impl = \"implemented\"\n{mark}");
    let c = catalog(&[
        rpc("A", "c2s", &implemented(&refusal("high", "none"))),
        rpc("B", "c2s", &implemented(&refusal("low", "none"))),
        rpc("D", "c2s", &implemented(&refusal("expected", "rpc:C.Told"))),
        rpc("Told", "s2c", &implemented("")),
        rpc("E", "s2c", &implemented(NEVER)),
    ]);
    let doc = &generate_with(&c, &TestEvidence::default()).unwrap().docs[MATRIX_DOC];
    for line in [
        "| 1 | 5 | 0 | 0 | 5 | 0 | 0 |",
        "## Decided refusals",
        "| phase 1 | 2 | 1 | 1 |",
        "| `rpc:C.A` | refused without an answer | high | K218 | why |",
        "| `rpc:C.D` | refused, answered with `rpc:C.Told` | expected | K218 | why |",
        "| `rpc:C.E` | never sent | - | K207 | why |",
    ] {
        assert!(doc.contains(line), "missing `{line}` in\n{doc}");
    }
}

/// The generated table keeps the level, the answer and the decision of a row, sorted by its key.
#[test]
fn the_generated_table_holds_every_refusal() {
    let implemented = |mark: &str| format!("impl = \"implemented\"\n{mark}");
    let c = catalog(&[
        rpc("Z", "c2s", &implemented(&refusal("high", "none"))),
        rpc("A", "c2s", &implemented(&refusal("expected", "rpc:C.Told"))),
        rpc("Told", "s2c", &implemented("")),
        rpc("E", "s2c", &implemented(NEVER)),
    ]);
    let generated = generate_with(&c, &TestEvidence::default()).unwrap();
    let code = &generated.rust["refusals.rs"];
    let at = |text: &str| {
        code.find(text)
            .unwrap_or_else(|| panic!("no `{text}` in\n{code}"))
    };
    assert!(at("record: \"rpc:C.A\"") < at("record: \"rpc:C.Z\""));
    at("crate::refusal::Answer::Record(\"rpc:C.Told\")");
    at("crate::refusal::RefusalLevel::High");
    at("record: \"rpc:C.E\"");
}

/// A clan Socket.IO catalog: the events `ask_a` and `ask_z` the client emits, with `ask_keys`, and `told` the
/// server emits, with `told_keys`.
fn socketio_catalog(ask_keys: &str, told_keys: &str) -> Catalog {
    let event = |name: &str, wire: &str, direction: &str, keys: &str| {
        format!(
            "[[socketio_event]]\nservice = \"clan\"\ndirection = \"{direction}\"\nname = \"{name}\"\n\
             event = \"{wire}\"\nphase = 1\nimpl = \"implemented\"\n{keys}\nmeaning = \"m\"\n{META}\n"
        )
    };
    let file = format!(
        "[[socketio_service]]\nname = \"clan\"\nmeaning = \"m\"\n{META}\
         client_events = [\"ask-z\", \"ask-a\"]\nserver_events = [\"told\"]\n\n{}{}{}",
        event("ask_z", "ask-z", "c2s", ask_keys),
        event("ask_a", "ask-a", "c2s", ask_keys),
        event("told", "told", "s2c", told_keys),
    );
    let dir = write(&[
        ("socketio.toml", &file),
        ("implementation-matrix.toml", &settings(0)),
    ]);
    load_dir(dir.path())
}

/// K376 (3): a Socket.IO event the client emits is refused like an RPC; the generated table lists it by its
/// service and its name on the wire, sorted. A server event has no refusal.
#[test]
fn a_socketio_event_is_refused_by_its_service_and_name() {
    let refused = refusal("low", "none");
    let c = socketio_catalog(&refused, "");
    assert_eq!(matrix_errors(&c), [] as [&str; 0]);
    let generated = generate_with(&c, &TestEvidence::default()).unwrap();
    let code = &generated.rust["refusals.rs"];
    let at = |text: &str| {
        code.find(text)
            .unwrap_or_else(|| panic!("no `{text}` in\n{code}"))
    };
    assert!(at("record: \"socketio:clan.c2s.ask_a\"") < at("record: \"socketio:clan.c2s.ask_z\""));
    assert!(at("\"ask-a\"") < at("record: \"socketio:clan.c2s.ask_a\""));
    at("pub const SOCKETIO");
    let doc = &generated.docs[MATRIX_DOC];
    let line = "| `socketio:clan.c2s.ask_a` | refused without an answer | low | K218 | why |";
    assert!(doc.contains(line), "missing `{line}` in\n{doc}");
    assert_eq!(
        matrix_errors(&socketio_catalog("", &refused)),
        ["socketio_event `clan.s2c.told`: `refusal` on a record the client does not send (K219)"]
    );
}

// ---------------------------------------------------------------- never sent, in the server's code

/// The code of `text` without its line comments.
fn code_of(text: &str) -> String {
    text.lines()
        .map(|l| l.split("//").next().unwrap_or_default())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Whether `code` has `word` as a whole identifier.
fn has_word(code: &str, word: &str) -> bool {
    let part = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    code.match_indices(word).any(|(at, _)| {
        !part(code[..at].chars().next_back()) && !part(code[at + word.len()..].chars().next())
    })
}

/// Whether `code` names the type `ty` of the module `module` of `ro_protocol::rpcs`: by the module's
/// name, by its `as` name or in a `use` list of the module.
fn names_rpc(code: &str, module: &str, ty: &str) -> bool {
    let mut prefixes = BTreeSet::from([module.to_owned()]);
    for (at, found) in code.match_indices(&format!("{module} as ")) {
        let alias: String = code[at + found.len()..]
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        prefixes.insert(alias);
    }
    prefixes
        .iter()
        .any(|p| has_word(code, &format!("{p}::{ty}")))
        || code
            .match_indices(&format!("{module}::{{"))
            .any(|(at, found)| {
                let rest = &code[at + found.len()..];
                has_word(rest.split('}').next().unwrap_or_default(), ty)
            })
}

/// The never-sent records of `c` that `code` builds or names.
fn named_records(c: &Catalog, code: &str) -> Vec<String> {
    let mut out = Vec::new();
    for r in c.rpcs.iter().filter(|r| r.never_sent.is_some()) {
        let module = ident::snake(&r.class).unwrap();
        let ty = format!("{}Params", ident::camel(&r.name).unwrap());
        if names_rpc(code, &module, &ty) {
            out.push(format!("rpc:{}.{}", r.class, r.name));
        }
    }
    let names = ident::tcp_type_names(c);
    for (o, opcode) in c.tcp.iter().enumerate() {
        for (i, m) in opcode.sub_opcodes.iter().enumerate() {
            let ty = names[&(o, i)].as_ref().unwrap();
            if m.never_sent.is_some() && has_word(code, ty) {
                out.push(format!("tcp:{:#04x}:{}", opcode.id, m.name));
            }
        }
    }
    for n in c.nmt.iter().filter(|n| n.never_sent.is_some()) {
        if has_word(
            code,
            &format!("NmtMessage::{}", ident::camel(&n.name).unwrap()),
        ) {
            out.push(format!("nmt:{}", n.name));
        }
    }
    out
}

fn production_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            if path.file_name() != Some("generated".as_ref()) {
                production_files(&path, out);
            }
        } else if path.extension() == Some("rs".as_ref()) {
            out.push(path);
        }
    }
}

/// The scan itself: each way a record can be named, and what is not one.
#[test]
fn the_scan_finds_a_never_sent_record() {
    let c = catalog(&[rpc(
        "Told",
        "s2c",
        &format!("impl = \"implemented\"\n{NEVER}"),
    )]);
    for code in [
        "let x = rpcs::c::ToldParams { a: 1 };",
        "use ro_protocol::rpcs::c as npc;\nf(npc::ToldParams {});",
        "use ro_protocol::rpcs::c::{Other, ToldParams};",
    ] {
        assert_eq!(named_records(&c, &code_of(code)), ["rpc:C.Told"], "{code}");
    }
    for code in [
        "// rpcs::c::ToldParams",
        "rpcs::other::ToldParams {}",
        "rpcs::c::ToldParamsMore {}",
        "use ro_protocol::rpcs::c::{Other};\nuse x::{ToldParams};",
    ] {
        assert_eq!(named_records(&c, &code_of(code)), [] as [&str; 0], "{code}");
    }
}

#[test]
fn no_production_code_builds_a_refused_server_record() {
    let (c, _) = committed();
    let mut files = Vec::new();
    for krate in std::fs::read_dir(root().join("crates")).unwrap() {
        let src = krate.unwrap().path().join("src");
        if src.is_dir() {
            production_files(&src, &mut files);
        }
    }
    // Vacuum guard: the sources of the server were found.
    assert!(files.len() > 300, "{}", files.len());
    let mut offenders = Vec::new();
    for file in files {
        let code = code_of(&std::fs::read_to_string(&file).unwrap());
        for record in named_records(&c, &code) {
            offenders.push(format!("{}: {record}", file.display()));
        }
    }
    assert_eq!(offenders, [] as [&str; 0]);
}

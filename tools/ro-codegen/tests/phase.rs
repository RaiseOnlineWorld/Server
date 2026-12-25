//! What is still open in the records that phase 1 needs.

mod common;

use common::{META, class, errors, handles, opcode, warnings};
use ro_codegen::ValidationError as E;
use ro_codegen::model::Status;

#[test]
fn phase_1_records_that_are_not_verified_are_warnings() {
    let found = |phase: &str, status: &str, field: &str| {
        let file = class(
            phase,
            &format!("{{ name = \"f\", type = \"bool\", meaning = \"m\"{field} }}"),
        )
        .replace("\"verified\"\n", &format!("\"{status}\"\n"));
        let layer = handles(&["f"]);
        let files = [("a.toml", &*file), ("builds/x/l.toml", &*layer)];
        assert_eq!(errors(&files), []);
        warnings(&files)
    };
    let warning = |field: &str, status| E::Phase1NotVerified {
        kind: "udp_class",
        key: "C".into(),
        field: field.into(),
        status,
        source: "test".into(),
    };
    assert_eq!(
        found("phase = 1", "observed", ""),
        [warning("", Status::Observed)]
    );
    assert_eq!(
        found("phase = 1", "verified", ", status = \"guessed\""),
        [warning("f", Status::Guessed)]
    );
    assert_eq!(found("phase = 1", "verified", ""), []);
    assert_eq!(found("phase = 2", "guessed", ""), []);
    assert_eq!(found("", "guessed", ", status = \"guessed\""), []);
}

#[test]
fn empty_meaning_in_phase_1_is_a_warning() {
    let fields = r#"{ name = "a", type = "u8" },
        { name = "b", type = "u8", meaning = "known", unit = "count", range = "0..=9" },
        { name = "s", type = "struct:S", meaning = " ", fields = [{ name = "c", type = "u8" }] }"#;
    let file = opcode("phase = 1", fields);
    assert_eq!(errors(&[("a.toml", &file)]), []);
    assert_eq!(
        warnings(&[("a.toml", &file)]),
        [E::EmptyMeaning {
            kind: "tcp_message",
            key: "0x10/- s2c".into(),
            fields: vec!["a".into(), "s".into(), "s.c".into()],
        }]
    );
    assert_eq!(warnings(&[("a.toml", &opcode("phase = 2", fields))]), []);
    assert_eq!(warnings(&[("a.toml", &opcode("", fields))]), []);
}

#[test]
fn quantities_without_unit_or_range_in_phase_1_are_warnings() {
    // Numbers need both; enums, constants, booleans, strings and fields without meaning do not.
    let fields = r#"{ name = "a", type = "u32", meaning = "m" },
        { name = "b", type = "f32", meaning = "m", unit = "uu" },
        { name = "c", type = "u16", meaning = "m", range = "0..=9" },
        { name = "d", type = "i64", meaning = "m", unit = "s", range = "0..=9" },
        { name = "e", type = "u8", enum = "E", meaning = "m" },
        { name = "f", type = "u8", const = { int = 1 }, meaning = "m" },
        { name = "g", type = "bool8", meaning = "m" },
        { name = "h", type = "u8", meaning = "m", unit = " ", range = "0..=1" },
        { name = "s", type = "struct:S", meaning = "m", fields = [
            { name = "x", type = "f64", meaning = "m" }, { name = "y", type = "u8" }] }"#;
    let e = format!("[[enum]]\nname = \"E\"\n{META}values = [{{ name = \"V\", value = 0 }}]\n");
    let file = format!("{e}{}", opcode("phase = 1", fields));
    assert_eq!(errors(&[("a.toml", &file)]), []);
    let open = |w: &E| matches!(w, E::MissingUnitOrRange { .. }).then(|| w.clone());
    let found: Vec<_> = warnings(&[("a.toml", &file)])
        .iter()
        .filter_map(open)
        .collect();
    assert_eq!(
        found,
        [E::MissingUnitOrRange {
            kind: "tcp_message",
            key: "0x10/- s2c".into(),
            fields: vec!["a".into(), "b".into(), "c".into(), "h".into(), "s.x".into()],
        }]
    );
    let later = format!("{e}{}", opcode("phase = 2", fields));
    assert!(
        warnings(&[("a.toml", &later)])
            .iter()
            .all(|w| open(w).is_none())
    );

    // Replicated quantities: vectors, rotators and times too, also as array elements.
    let rep = r#"{ name = "v", type = "vector_q100", meaning = "m" },
        { name = "r", type = "rotator", meaning = "m", unit = "deg", range = "0..360" },
        { name = "t", type = "array:date_time", meaning = "m" },
        { name = "o", type = "object", meaning = "m" }"#;
    let (base, layer) = (class("phase = 1", rep), handles(&["v", "r", "t", "o"]));
    let files = [("a.toml", &*base), ("builds/x/l.toml", &*layer)];
    assert_eq!(errors(&files), []);
    assert_eq!(
        warnings(&files),
        [E::MissingUnitOrRange {
            kind: "udp_class",
            key: "C".into(),
            fields: vec!["v".into(), "t".into()],
        }]
    );
}

#[test]
fn nmt_packet_and_rpc_quantities_need_unit_and_range_in_phase_1() {
    let nmt = r#"{ name = "rate", type = "i32", meaning = "m" },
        { name = "text", type = "fstring", meaning = "m" },
        { name = "done", type = "u8", meaning = "m", unit = "flag", range = "0..=1" }"#;
    let packet = r#"{ name = "open", type = "bool", meaning = "m" },
        { name = "code", type = "uint", bits = 2, meaning = "m" },
        { name = "time", type = "f64", meaning = "m", unit = "s" },
        { name = "seq", type = "u16", meaning = "m", unit = "n", range = "0..=9" }"#;
    let rpc = r#"{ name = "ids", type = "array:i32", meaning = "m" },
        { name = "on", type = "bool", meaning = "m" },
        { name = "at", type = "vector", meaning = "m", unit = "uu", range = "any" }"#;
    let records = |phase: &str| {
        format!(
            "[[nmt]]\nid = 4\nname = \"N\"\ndirection = \"c2s\"\n{phase}\n{META}params = [{nmt}]\n\
             [[packet]]\nname = \"P\"\nmeaning = \"m\"\n{phase}\n{META}fields = [{packet}]\n\
             [[rpc]]\nclass = \"C\"\nname = \"R\"\ndirection = \"s2c\"\n{phase}\n{META}\
             params = [{rpc}]\n"
        )
    };
    let open = |phase: &str| -> Vec<E> {
        let file = records(phase);
        assert_eq!(errors(&[("a.toml", &file)]), []);
        warnings(&[("a.toml", &file)])
            .into_iter()
            .filter(|w| matches!(w, E::MissingUnitOrRange { .. }))
            .collect()
    };
    let missing = |kind, key: &str, fields: &[&str]| E::MissingUnitOrRange {
        kind,
        key: key.into(),
        fields: fields.iter().map(|f| (*f).to_owned()).collect(),
    };
    assert_eq!(
        open("phase = 1"),
        [
            missing("rpc", "C.R", &["ids"]),
            missing("nmt", "N", &["rate"]),
            missing("packet", "P", &["code", "time"]),
        ]
    );
    assert_eq!(open("phase = 2"), []);
}

#[test]
fn messages_inherit_the_phase_of_the_opcode() {
    let fields = r#"{ name = "a", type = "u8" }"#;
    let phase_1 =
        |message: &str| opcode(message, fields).replacen("id = 0x10", "id = 0x10\nphase = 1", 1);
    assert_eq!(warnings(&[("a.toml", &phase_1(""))]).len(), 1);
    assert_eq!(warnings(&[("a.toml", &phase_1("phase = 2"))]), []);
}

#[test]
fn structs_belong_to_the_phase_of_the_records_that_use_them() {
    let s = |name: &str, ty: &str| {
        format!(
            "[[struct]]\nname = \"{name}\"\n{META}fields = [{{ name = \"f\", type = \"{ty}\" }}]\n"
        )
    };
    let structs = format!(
        "{}{}{}",
        s("Outer", "array:struct:Inner"),
        s("Inner", "u8"),
        s("Unused", "u8")
    );
    let field = r#"{ name = "f", type = "struct:Outer", meaning = "m" }"#;
    let kinds = |phase: &str| -> Vec<String> {
        let base = format!("{structs}{}", class(phase, field));
        warnings(&[("a.toml", &base), ("builds/x/l.toml", &handles(&["f"]))])
            .iter()
            .map(ToString::to_string)
            .collect()
    };
    let found = kinds("phase = 1");
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found[0].contains("struct `Inner`") && found[1].contains("struct `Outer`"));
    assert_eq!(kinds("phase = 2"), [""; 0]);
}

#[test]
fn enums_belong_to_the_phase_of_the_records_that_use_them() {
    let e = |name: &str| {
        format!("[[enum]]\nname = \"{name}\"\n{META}").replace("\"verified\"", "\"guessed\"")
    };
    let enums = ["Nested", "InClass", "InStruct", "InRpc", "Unused"]
        .map(e)
        .concat();
    let base = |phase: &str| {
        let nested = r#"{ name = "s", type = "struct:S", meaning = "m", fields = [
            { name = "x", type = "u8", enum = "Nested", meaning = "m" }] }"#;
        let fields = r#"{ name = "f", type = "enum:InClass", bits = 1, meaning = "m" },
            { name = "g", type = "struct:S", meaning = "m" }"#;
        format!(
            "{enums}[[struct]]\nname = \"S\"\n{META}\
             fields = [{{ name = \"f\", type = \"enum:InStruct\", bits = 1, meaning = \"m\" }}]\n{}{}\
             [[rpc]]\nclass = \"C\"\nname = \"R\"\ndirection = \"s2c\"\n{phase}\n{META}\
             params = [{{ name = \"p\", type = \"array:enum:InRpc\", bits = 1, meaning = \"m\" }}]\n",
            opcode(phase, nested),
            class(phase, fields),
        )
    };
    let not_verified = |phase: &str| -> Vec<String> {
        warnings(&[("a.toml", &base(phase))])
            .into_iter()
            .filter_map(|w| match w {
                E::Phase1NotVerified {
                    kind: "enum", key, ..
                } => Some(key),
                _ => None,
            })
            .collect()
    };
    assert_eq!(
        not_verified("phase = 1"),
        ["InClass", "InRpc", "InStruct", "Nested"]
    );
    assert_eq!(not_verified("phase = 2"), [""; 0]);
}

/// A phase 1 class with one guessed field and a decision.
fn decided(decision: &str) -> String {
    let file = class(
        "phase = 1",
        r#"{ name = "f", type = "bool", meaning = "m", status = "guessed" }"#,
    );
    file.replacen(
        "status = \"verified\"\n",
        &format!("status = \"verified\"\n{decision}"),
        1,
    )
}

#[test]
fn k85_decision_requires_a_reason() {
    let invalid = |reason: &str| E::InvalidDecision {
        kind: "udp_class",
        key: "C".into(),
        reason: reason.into(),
    };
    let check = |decision: &str| {
        let file = decided(decision);
        let layer = handles(&["f"]);
        let files = [("a.toml", &*file), ("builds/x/l.toml", &*layer)];
        (errors(&files), warnings(&files))
    };
    // Without a decision the guessed field is reported (vacuum guard for the cases below).
    let (_, open) = check("");
    assert_eq!(open.len(), 1, "{open:?}");
    // A decision with a reason lifts it.
    let (errs, open) = check("decision = \"K85\"\ndecision_reason = \"not sent in phase 1\"\n");
    assert_eq!(errs, []);
    assert_eq!(open, []);
    // A decision without a reason, or with an empty one, is an error and lifts nothing.
    for decision in [
        "decision = \"K85\"\n",
        "decision = \"K85\"\ndecision_reason = \" \"\n",
    ] {
        let (errs, open) = check(decision);
        assert_eq!(errs, [invalid("`decision` K85 needs a `decision_reason`")]);
        assert_eq!(open.len(), 1, "{open:?}");
    }
    // Not a decision number, and a decision that lifts nothing (K999 is well formed but unknown):
    // an error, and the guessed field stays reported.
    let expected = "expected one of the decisions that lift Phase 1 items: K85";
    for d in ["85", "K999"] {
        let (errs, open) = check(&format!(
            "decision = \"{d}\"
decision_reason = \"r\"
"
        ));
        assert_eq!(errs, [invalid(&format!("`decision` is `{d}`, {expected}"))]);
        assert_eq!(open.len(), 1, "{open:?}");
    }
    // A reason alone.
    let (errs, _) = check("decision_reason = \"r\"\n");
    assert_eq!(errs, [invalid("`decision_reason` without `decision`")]);
}

/// Whether the register has one open row that names the record and the field (the field alone is
/// too generic: `mana`, `Message`). Both are matched as whole names (Task 40 review I-2:
/// `VersionUpgrade` is not `Upgrade`, `MaxMana` is not `mana`); an NMT message may be written
/// `NMT_<name>`; a struck-through (resolved) row registers nothing. scripts/phase1-acceptance.ps1 and
/// .sh step 6 use the same rule.
fn registered(register: &str, kind: &str, key: &str, field: &str) -> bool {
    let record = match kind {
        "rpc" => key.rsplit('.').next().unwrap_or(key),
        // The opcode: the register names `0x02 c2s`, `0x03/0x05`, not the full message key.
        "tcp_message" => key.split(['/', ' ']).next().unwrap_or(key),
        _ => key,
    };
    let leaf = field.rsplit('.').next().unwrap_or(field);
    let nmt_name = format!("NMT_{record}");
    register
        .lines()
        .map(str::trim_start)
        .filter(|l| l.starts_with('|') && !l[1..].trim_start().starts_with("~~"))
        .any(|l| {
            (whole_name(l, record) || (kind == "nmt" && whole_name(l, &nmt_name)))
                && (leaf.is_empty() || whole_name(l, leaf))
        })
}

/// Whether `name` occurs in `text` not preceded or followed by a letter, digit or `_`.
fn whole_name(text: &str, name: &str) -> bool {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    text.match_indices(name).any(|(at, _)| {
        !text[..at].chars().next_back().is_some_and(word)
            && !text[at + name.len()..].chars().next().is_some_and(word)
    })
}

#[test]
fn the_register_lookup_needs_record_and_field_on_one_row() {
    let register = "| header |
        | `mana` of `ModularPlayerCharacter_C` and `NPC_C` | x |
        | 0x82 c2s `builder_zero_byte40` | y |
        | `AntiCheatMessageToClient.Message` | z |
        not a table row ModularPlayerCharacter_C mana
";
    assert!(registered(register, "udp_class", "NPC_C", "mana"));
    assert!(registered(
        register,
        "tcp_message",
        "0x82/- c2s",
        "builder_zero_byte40"
    ));
    assert!(registered(
        register,
        "rpc",
        "MMOPlayerController_C.AntiCheatMessageToClient",
        "Message"
    ));
    assert!(registered(register, "http_object", "NPC_C", ""));
    // Negative vacuum cases: a fabricated entry, the field of another row, the record of another
    // row, and a match outside a table row all fail.
    assert!(!registered(register, "udp_class", "Fabricated_C", "mana"));
    assert!(!registered(register, "udp_class", "NPC_C", "no_such_field"));
    assert!(!registered(
        register,
        "tcp_message",
        "0x02/- c2s",
        "builder_zero_byte40"
    ));
    assert!(!registered(register, "rpc", "X_C.Other", "Message"));
    assert!(!registered(
        register,
        "udp_class",
        "ModularPlayerCharacter_C",
        "nothing"
    ));
}

#[test]
fn the_register_lookup_matches_whole_names_on_open_rows() {
    // Task 40 review I-2: `VersionUpgrade` is not the record `Upgrade`, `MaxMana` is not the field
    // `mana`; a struck-through (resolved) row registers nothing; an NMT message may be written
    // `NMT_<name>`.
    let register = "| header |
        | RestartHandshake rate limit (`VersionUpgrade` packets) | a |
        | ~~`Welcome` of `NMT` sent once~~ resolved | b |
        | `MaxMana` of `NPC_C` | c |
        | `NMT_Upgrade` parameters | d |
";
    assert!(!registered(
        &register.replace("| `NMT_Upgrade` parameters | d |", ""),
        "nmt",
        "Upgrade",
        ""
    ));
    assert!(registered(register, "nmt", "Upgrade", ""));
    assert!(!registered(register, "nmt", "Welcome", ""));
    assert!(!registered(register, "udp_class", "NPC_C", "mana"));
    assert!(registered(register, "udp_class", "NPC_C", "MaxMana"));
}

fn committed() -> Result<ro_codegen::Catalog, ro_codegen::LoadError> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    ro_codegen::load(&root.join("catalog"), &common::b("2026-12-04"))
}

#[test]
fn phase1_gate_has_no_open_item() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let gate = ro_codegen::generate::phase1_gate(&committed().unwrap());
    // Vacuum guards: the gate looks at the real Phase 1 set and sees every class of outcome.
    assert!(gate.total > 100, "{}", gate.total);
    assert!(gate.complete > 0 && !gate.lifted.is_empty() && !gate.guessed.is_empty());
    assert_eq!(gate.open, []);
    // The user ruled that observed-only records do not close the gate: they are verified or guessed.
    assert_eq!(gate.observed, []);
    // Every guessed value is registered (R-PROTO-10): one row names the record and the field.
    let register = std::fs::read_to_string(root.join("docs/phase-1/guessed-values.md")).unwrap();
    for g in &gate.guessed {
        assert!(
            registered(&register, g.kind, &g.key, &g.field),
            "guessed {} `{}` {} has no row in docs/phase-1/guessed-values.md",
            g.kind,
            g.key,
            g.field
        );
    }
    // K85 covers exactly what the decision log names: the 18 structs and the system message. The
    // system message left Phase 1 with the implementation matrix (K112, Task 39b: Phase 1 does not
    // send it, it is owned by Phase 2), so its lift is no longer a Phase 1 item.
    let lifted: Vec<_> = gate
        .lifted
        .iter()
        .map(|g| (g.kind, g.detail.split(':').next()))
        .collect();
    assert!(lifted.iter().all(|(_, d)| *d == Some("K85")), "{lifted:?}");
    // Of the 18 structs, 12 left Phase 1 with the records that use them (K112 matrix, Task 39b):
    // `PlayerSequentialRewards`, `SequentialRewardData` and `InventorySlotInfo` with
    // `Client_UpdateSequentialDetails` (not sent), and under K115 the placeholder lists
    // `AutoLootSettings`, `CharacterAnimals`, `ClientEventsStatus`, `ExternalTitleBonuses`,
    // `ExtraBonusInfo`, `GameNftInfo`, `PlayerCraftInfo`, `QuestStatusCPP` and `QuestTaskStatus`.
    // Their K85 lifts stay in the catalog.
    assert_eq!(lifted.iter().filter(|(k, _)| *k == "struct").count(), 6);
    assert_eq!(lifted.iter().filter(|(k, _)| *k == "rpc").count(), 0);
}

#[test]
fn the_k85_lift_hides_the_open_points_of_an_rpc() {
    // The K85 lift is generic (validate's Phase 1 check runs per record, whatever its kind). Since
    // Phase 2 Task 16 resolved the enum of Client_ReceiveSystemMessage, no committed RPC has an open
    // point under a lift, so the RPC path is exercised on a constructed one: a resolved Phase 1 RPC
    // with one parameter meaning removed is open without a decision and lifted as a whole with K85.
    let mut c = committed().unwrap();
    let at = c
        .rpcs
        .iter()
        .position(|r| r.class == "MMOPlayerController_C" && r.name == "ClientSetRotation")
        .unwrap();
    let key = format!("{}.{}", c.rpcs[at].class, c.rpcs[at].name);
    assert!(c.rpcs[at].meta.decision.is_none());
    // Resolved as committed: not open.
    let gate = ro_codegen::generate::phase1_gate(&c);
    assert!(!gate.open.iter().any(|g| g.kind == "rpc" && g.key == key));

    c.rpcs[at].params[0].meaning.clear();
    let gate = ro_codegen::generate::phase1_gate(&c);
    assert!(
        gate.open.iter().any(|g| g.kind == "rpc" && g.key == key),
        "{:?}",
        gate.open
    );

    c.rpcs[at].meta.decision = Some("K85".to_owned());
    c.rpcs[at].meta.decision_reason = Some("test: the open point is accepted".to_owned());
    let gate = ro_codegen::generate::phase1_gate(&c);
    assert!(
        !gate.open.iter().any(|g| g.kind == "rpc" && g.key == key),
        "{:?}",
        gate.open
    );
    assert!(gate.lifted.iter().any(|g| g.kind == "rpc" && g.key == key));
}

#[test]
fn removing_a_k85_annotation_opens_the_gate() {
    // Red case of the gate: the same catalog without one annotation has open items.
    let mut c = committed().unwrap();
    let s = c
        .structs
        .iter_mut()
        .find(|s| s.name == "PazarPreview")
        .unwrap();
    s.meta.decision = None;
    s.meta.decision_reason = None;
    let gate = ro_codegen::generate::phase1_gate(&c);
    assert!(
        gate.open.iter().any(|g| g.key == "PazarPreview"),
        "{:?}",
        gate.open
    );
}

/// The Phase 3 TCP record whose layout waits for session B or an R3-01 closure (Phase 3 plan,
/// pre-flight M16): its fields are not completed by Task 16.
const PHASE_THREE_WAITING: [&str; 1] = ["0x12 c2s stat_pair_weight_report"];

/// Whether a catalog text calls the field's meaning open: the word `open`, in any case, as a word
/// of its own (`isSlotOpen` is not one).
fn says_open(text: Option<&str>) -> bool {
    text.unwrap_or_default()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|word| word.eq_ignore_ascii_case("open"))
}

/// What a Phase 3 TCP field still lacks (Phase 3 Task 16, R-PROTO-1): a meaning; the game data it
/// comes from, unless it is a constant or a structure; for a quantity (an integer or a float without
/// an enum or a constant) its unit and range; for a field of status `guessed` a row of the Phase 3
/// register that names the opcode and the field. A field whose own meaning, range, value source or
/// note says `open` must be `guessed` itself or in a `guessed` record (K69: an open field keeps its
/// raw position, `guessed` and a register line; fix round 1, review I-1). One line per gap:
/// `<record> <field>: <what>`.
fn phase_three_tcp_gaps(c: &ro_codegen::Catalog, register: &str) -> Vec<String> {
    use ro_codegen::model::{TcpField, TcpTy};
    fn walk(
        fields: &[TcpField],
        (record, key, inherited): (&str, &str, Option<Status>),
        register: &str,
        prefix: &str,
        out: &mut Vec<String>,
    ) {
        for f in fields {
            let path = format!("{prefix}{}", f.name);
            let at = format!("{record} {path}");
            let composite = matches!(f.ty, TcpTy::Struct(_) | TcpTy::Array(_));
            if f.meaning.trim().is_empty() {
                out.push(format!("{at}: meaning"));
            }
            if !composite && f.constant.is_none() && f.value_source.is_none() {
                out.push(format!("{at}: value_source"));
            }
            let quantity = matches!(f.ty, TcpTy::Int(_) | TcpTy::F32 | TcpTy::F64)
                && f.enum_name.is_none()
                && f.constant.is_none();
            if quantity && f.unit.as_deref().is_none_or(|u| u.trim().is_empty()) {
                out.push(format!("{at}: unit"));
            }
            if quantity && f.range.as_deref().is_none_or(|r| r.trim().is_empty()) {
                out.push(format!("{at}: range"));
            }
            if f.status == Some(Status::Guessed)
                && !registered(register, "tcp_message", key, &f.name)
            {
                out.push(format!("{at}: guessed without a register row"));
            }
            let status = f.status.or(inherited);
            let texts = [
                Some(f.meaning.as_str()),
                f.range.as_deref(),
                f.value_source.as_deref(),
                f.note.as_deref(),
            ];
            if status != Some(Status::Guessed) && texts.into_iter().any(says_open) {
                let status = status.map_or("without a status", Status::as_str);
                out.push(format!("{at}: says open but is {status}"));
            }
            walk(
                &f.fields,
                (record, key, status),
                register,
                &format!("{path}."),
                out,
            );
        }
    }
    let mut out = Vec::new();
    for o in &c.tcp {
        for m in &o.sub_opcodes {
            if m.phase.or(o.phase) != Some(3) {
                continue;
            }
            let record = format!("{:#04x} {} {}", o.id, m.direction.as_str(), m.name);
            if PHASE_THREE_WAITING.contains(&record.as_str()) {
                continue;
            }
            let key = format!("{:#04x}/- {}", o.id, m.direction.as_str());
            walk(
                &m.fields,
                (&record, &key, Some(m.meta.status)),
                register,
                "",
                &mut out,
            );
        }
    }
    out
}

#[test]
fn phase_three_tcp_fields_are_complete_and_their_guesses_registered() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let register = std::fs::read_to_string(root.join("docs/phase-3/guessed-values.md")).unwrap();
    let mut c = committed().unwrap();
    assert_eq!(phase_three_tcp_gaps(&c, &register), [] as [&str; 0]);
    // Vacuum guard: the check saw the Phase 3 records and their fields.
    let records = c
        .tcp
        .iter()
        .flat_map(|o| o.sub_opcodes.iter().map(move |m| m.phase.or(o.phase)))
        .filter(|p| *p == Some(3))
        .count();
    // 48 since Task 22 moved `char_state_full_init` and `item_durability_update_actor` to phase 8
    // pending evidence; 44 since Task 24 moved `hp_set`, `mp_set`, `name_message_hp_1` and
    // `name_message_mp` there too (G-P3-71); 43 since Task 29 moved `actor_res_hp_type_update`; 33
    // since the final review moved ten records on to phase 8 pending evidence (K171 (5)).
    assert!(records >= 33, "{records}");

    // Red cases on the committed catalog: a lost unit, a lost value source, a guess whose register
    // row is gone.
    let o = c.tcp.iter_mut().find(|o| o.id == 0x06).unwrap();
    let request = o
        .sub_opcodes
        .iter_mut()
        .find(|m| m.name == "basic_attack_request")
        .unwrap();
    request.fields[2].unit = None;
    request.fields[1].value_source = None;
    let gaps = phase_three_tcp_gaps(&c, &register);
    assert_eq!(
        gaps,
        [
            "0x06 c2s basic_attack_request target_registry: value_source",
            "0x06 c2s basic_attack_request target_actor_id: unit",
        ]
    );
    let c = committed().unwrap();
    let unregistered = register
        .lines()
        .filter(|l| !l.contains("`request_flag`"))
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(
        phase_three_tcp_gaps(&c, &unregistered),
        ["0x06 c2s basic_attack_request request_flag: guessed without a register row"]
    );

    // Review I-1: a field whose text says open but that inherits `verified` from its record.
    let mut c = committed().unwrap();
    let o = c.tcp.iter_mut().find(|o| o.id == 0x14).unwrap();
    let effect = o.sub_opcodes[0]
        .fields
        .iter_mut()
        .find(|f| f.name == "effect_flag")
        .unwrap();
    effect.status = None;
    assert_eq!(
        phase_three_tcp_gaps(&c, &register),
        ["0x14 s2c actor_skill_effect effect_flag: says open but is verified"]
    );
    // The word must stand alone: `isSlotOpen` and `opens` do not count.
    assert!(says_open(Some("its meaning stays open (R3-06)")));
    assert!(says_open(Some("server (Open, K69)")));
    assert!(!says_open(Some("RuinSlotDetails.isSlotOpen")));
    assert!(!says_open(Some("the handler opens a window")));
    assert!(!says_open(None));
}

/// The Phase 3 RPC parameters whose wire type stays unresolved (Phase 3 Task 17): the `FText` of
/// the loot window (G-X-01, G-P3-35). The loot refusal `LootError` and its `Failed` moved to phase 8
/// pending evidence at the final review (K171 (5), G-P3-120).
const PHASE_THREE_UDP_WAITING: [(&str, &str); 1] = [("OpenLootContainer", "Name")];

/// The classes Phase 3 Task 17 added; their fields are checked like the RPC parameters.
const PHASE_THREE_UDP_CLASSES: [&str; 2] = ["BP_NPC_Base_C", "DropBox_C"];

/// What a Phase 3 UDP value still lacks (Phase 3 Task 17, R-PROTO-1): the parameters of every
/// Phase 3 RPC, the members of every structure they carry (also nested) and the fields of the
/// Phase 3 classes, by the rules of [`phase_three_tcp_gaps`]: a meaning; the game data it comes
/// from, unless it is a structure or an array; for a quantity (an integer, a float or a vector) its
/// unit and range; for a value of status `guessed` a row of the Phase 3 register that names the
/// record and the value; a value whose text says `open` is `guessed`; and a resolved type. One line
/// per gap: `<record> <value>: <what>`.
fn phase_three_udp_gaps(c: &ro_codegen::Catalog, register: &str) -> Vec<String> {
    udp_gaps(c, register, 3, &PHASE_THREE_UDP_CLASSES)
}

/// [`phase_three_udp_gaps`] for the RPCs of any `phase` and the fields of `classes`.
fn udp_gaps(c: &ro_codegen::Catalog, register: &str, phase: u8, classes: &[&str]) -> Vec<String> {
    use ro_codegen::model::{RepTy, RpcParam};
    struct Value<'a> {
        name: &'a str,
        ty: &'a RepTy,
        meaning: &'a str,
        unit: Option<&'a str>,
        range: Option<&'a str>,
        value_source: Option<&'a str>,
        status: Option<Status>,
        note: Option<&'a str>,
    }
    impl<'a> From<&'a RpcParam> for Value<'a> {
        fn from(p: &'a RpcParam) -> Self {
            Self {
                name: &p.name,
                ty: &p.ty,
                meaning: &p.meaning,
                unit: p.unit.as_deref(),
                range: p.range.as_deref(),
                value_source: p.value_source.as_deref(),
                status: p.status,
                note: p.note.as_deref(),
            }
        }
    }
    fn struct_of(ty: &RepTy) -> Option<&str> {
        match ty {
            RepTy::Struct(name) => Some(name),
            RepTy::Array(inner) => struct_of(inner),
            _ => None,
        }
    }
    fn check(
        (record, v, inherited): (&str, &Value<'_>, Status),
        register: &str,
        structs: &mut std::collections::BTreeSet<String>,
        out: &mut Vec<String>,
    ) {
        let at = format!("{record} {}", v.name);
        let composite = matches!(v.ty, RepTy::Struct(_) | RepTy::Array(_));
        if v.meaning.trim().is_empty() {
            out.push(format!("{at}: meaning"));
        }
        if !composite && v.value_source.is_none() {
            out.push(format!("{at}: value_source"));
        }
        let quantity = matches!(
            v.ty,
            RepTy::Int(_)
                | RepTy::F32
                | RepTy::F64
                | RepTy::Vector
                | RepTy::VectorQ
                | RepTy::VectorQ10
                | RepTy::VectorQ100
        );
        if quantity && v.unit.is_none_or(|u| u.trim().is_empty()) {
            out.push(format!("{at}: unit"));
        }
        if quantity && v.range.is_none_or(|r| r.trim().is_empty()) {
            out.push(format!("{at}: range"));
        }
        let leaf = record.rsplit(['.', ' ']).next().unwrap_or(record);
        if v.status == Some(Status::Guessed) && !registered(register, "udp", leaf, v.name) {
            out.push(format!("{at}: guessed without a register row"));
        }
        let status = v.status.unwrap_or(inherited);
        let texts = [Some(v.meaning), v.range, v.value_source, v.note];
        if status != Status::Guessed && texts.into_iter().any(says_open) {
            out.push(format!("{at}: says open but is {}", status.as_str()));
        }
        if matches!(v.ty, RepTy::Unresolved(_) | RepTy::Unknown(_))
            && !PHASE_THREE_UDP_WAITING.contains(&(leaf, v.name))
        {
            out.push(format!("{at}: unresolved type"));
        }
        if let Some(name) = struct_of(v.ty) {
            structs.insert(name.to_owned());
        }
    }
    let mut out = Vec::new();
    let mut structs = std::collections::BTreeSet::new();
    for r in c.rpcs.iter().filter(|r| r.phase == Some(phase)) {
        for p in &r.params {
            let record = format!("{}.{}", r.class, r.name);
            let v = Value::from(p);
            check(
                (&record, &v, r.meta.status),
                register,
                &mut structs,
                &mut out,
            );
        }
    }
    for class in c
        .udp_classes
        .iter()
        .filter(|k| classes.contains(&k.name.as_str()))
    {
        for f in &class.fields {
            let v = Value {
                name: &f.name,
                ty: &f.ty,
                meaning: &f.meaning,
                unit: f.unit.as_deref(),
                range: f.range.as_deref(),
                value_source: f.value_source.as_deref(),
                status: f.status,
                note: f.note.as_deref(),
            };
            let record = format!("class {}", class.name);
            check(
                (&record, &v, class.meta.status),
                register,
                &mut structs,
                &mut out,
            );
        }
    }
    let mut done = std::collections::BTreeSet::new();
    while let Some(name) = structs.iter().find(|s| !done.contains(*s)).cloned() {
        done.insert(name.clone());
        let Some(s) = c.structs.iter().find(|s| s.name == name) else {
            out.push(format!("struct {name}: not in the catalog"));
            continue;
        };
        for f in &s.fields {
            let record = format!("struct {name}");
            let v = Value::from(f);
            check(
                (&record, &v, s.meta.status),
                register,
                &mut structs,
                &mut out,
            );
        }
    }
    out
}

#[test]
fn phase_three_udp_values_are_complete_and_their_guesses_registered() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let register = std::fs::read_to_string(root.join("docs/phase-3/guessed-values.md")).unwrap();
    let mut c = committed().unwrap();
    assert_eq!(phase_three_udp_gaps(&c, &register), [] as [&str; 0]);
    // Vacuum guard: the check saw the Phase 3 RPCs with their parameters and the two classes.
    let params: usize = c
        .rpcs
        .iter()
        .filter(|r| r.phase == Some(3))
        .map(|r| r.params.len())
        .sum();
    // 275 until Task 24 moved its nine UDP rows (22 parameters) on to phase 8 (G-P3-72); 253 until
    // Task 26 moved `Client_TeleportBlockStatusRep` (1 parameter), `HizliKalk` and `TownForce` on;
    // 252 until it moved `ClinetDeatNotice` (6 parameters, G-P3-97); 246 until Task 27 moved five
    // rows (15 parameters) on to phases 8 and 6 (G-P3-100 … 103); 231 until Task 30 moved
    // `LootNotificationMultiCast` (3 parameters) on to phase 6 (G-P3-121); 228 until Task 32 moved
    // six GM rows (23 parameters) on to phase 8 (R-PROTO-1); 205 until the final review moved 18
    // rows (35 parameters) on to phases 8 and 4 (K171 (5)). The catalog holds 170.
    assert!(params >= 170, "{params}");
    assert_eq!(
        c.udp_classes
            .iter()
            .filter(|k| PHASE_THREE_UDP_CLASSES.contains(&k.name.as_str()))
            .count(),
        2
    );

    // Red cases on the committed catalog: a lost value source, a lost unit, a lost meaning of a
    // structure member, a parameter whose text says open but is verified, an unresolved type.
    let gold = c
        .rpcs
        .iter_mut()
        .find(|r| r.name == "ChangeGoldClinetSend" && r.class == "ModularPlayerCharacter_C")
        .unwrap();
    gold.params[2].value_source = None;
    gold.params[1].unit = None;
    let slot = c
        .structs
        .iter_mut()
        .find(|s| s.name == "SellinPacket")
        .unwrap();
    slot.fields[1].meaning.clear();
    // `ServerBagProcess` served here until the final review moved it to phase 4 (K171 (5)).
    let rob = c
        .rpcs
        .iter_mut()
        .find(|r| {
            r.name == "UpdateInventoryNativeRobItemClinet" && r.class == "ModularPlayerCharacter_C"
        })
        .unwrap();
    rob.params[1].note = Some("its range is open".to_owned());
    let loot = c.rpcs.iter_mut().find(|r| r.name == "LootItem").unwrap();
    loot.params[0].ty = ro_codegen::model::RepTy::Unresolved("IntProperty".to_owned());
    assert_eq!(
        phase_three_udp_gaps(&c, &register),
        [
            "ModularPlayerCharacter_C.ChangeGoldClinetSend newGold: unit",
            "ModularPlayerCharacter_C.ChangeGoldClinetSend CurrentGold: value_source",
            "ModularPlayerCharacter_C.LootItem slot: unresolved type",
            "ModularPlayerCharacter_C.UpdateInventoryNativeRobItemClinet Amount: says open but is verified",
            "struct SellinPacket slot: meaning",
        ]
    );
    // A guess whose register row is gone, and a class field.
    let c = committed().unwrap();
    let unregistered = register
        .lines()
        .filter(|l| !l.contains("`Picket`") && !l.contains("`BoxType`"))
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(
        phase_three_udp_gaps(&c, &unregistered),
        [
            "ModularPlayerCharacter_C.ClientReceiveLoot Picket: guessed without a register row",
            "class DropBox_C BoxType: guessed without a register row",
        ]
    );
}

/// Phase 5 Task 1: every parameter of a Phase 5 RPC and every member of a structure it carries has its
/// meaning, source, unit and range, and each guess a register row.
#[test]
fn phase_five_udp_values_are_complete_and_their_guesses_registered() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let register = std::fs::read_to_string(root.join("docs/phase-3/guessed-values.md")).unwrap();
    let mut c = committed().unwrap();
    assert_eq!(udp_gaps(&c, &register, 5, &[]), [] as [&str; 0]);
    // Vacuum guard: the quest, wheel, skill quest and level streaming RPCs (31 rows with 52
    // parameters; Task 7 adds those of the party), and the quest state behind them.
    let rows = c.rpcs.iter().filter(|r| r.phase == Some(5));
    let (rows, params) = rows.fold((0, 0), |(n, p), r| (n + 1, p + r.params.len()));
    assert!(
        rows >= 31 && params >= 52,
        "{rows} rows, {params} parameters"
    );
    // Red case: a counter of the quest state without its meaning.
    let status = c
        .structs
        .iter_mut()
        .find(|s| s.name == "QuestTaskStatus")
        .unwrap();
    status.fields[1].meaning.clear();
    assert_eq!(
        udp_gaps(&c, &register, 5, &[]),
        ["struct QuestTaskStatus task1: meaning"]
    );
}

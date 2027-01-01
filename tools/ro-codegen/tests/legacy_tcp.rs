//! The legacy TCP converter: field matrix to catalog files, text scrubbing and the Phase 1 marker.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "tests"
)]

mod common;

use std::collections::BTreeMap;
use std::path::Path;

use common::legacy::{field, legacy, message, names, opcode, sample_tcp};
use common::{b, fx};
use ro_codegen::legacy::enums::import_enums;
use ro_codegen::legacy::tcp::{
    Frame, Phase1Rule, TcpImport, import_tcp_with, mark_phase1, phase1_rule,
};
use ro_codegen::legacy::text::{
    guard_hits, sanitize_evidence, scrub_observations, scrub_value_source,
};
use ro_codegen::model::{
    Dir, Encoding, FieldConst, IntTy, LenSpec, Status, TcpField, TcpMessage, TcpTy,
};
use ro_codegen::{Severity, load, validate};

// ---------------------------------------------------------------- TCP

#[test]
fn tcp_sample_converts_with_status() {
    let import = sample_tcp();
    // Passed the pcap round trip: verified.
    let weight = message(&import, 0x12, "item_weight_update");
    assert_eq!(weight.meta.status, Status::Verified);
    assert_eq!(weight.direction, Dir::S2C);
    assert!(
        weight.meta.source.contains("handler"),
        "{}",
        weight.meta.source
    );
    // Never captured (D1): guessed.
    let mount = message(&import, 0x33, "player_change_mount_request");
    assert_eq!(mount.meta.status, Status::Guessed);
    // In the unresolved list: guessed, with the reason in the note.
    let f = field(&mount.fields, "mount_change_type");
    assert_eq!(f.status, Some(Status::Guessed));
    assert!(
        f.note.as_deref().unwrap().contains("unresolved"),
        "{:?}",
        f.note
    );
    assert_eq!(opcode(&import, 0x33).group, "character");
}

#[test]
fn opcode_and_sub_opcode_bytes_are_not_fields() {
    let import = sample_tcp();
    let ack = message(&import, 0x05, "actor_init_ack");
    assert_eq!(ack.sub_id, Some(1));
    assert!(ack.fields.is_empty());
    let ping = message(&import, 0x03, "actor_self_full_request");
    assert_eq!(names(&ping.fields), ["selector", "actor_id"]);
    assert_eq!(ping.fields[1].ty, TcpTy::Int(IntTy::U64));
}

#[test]
fn s2c_0x05_is_one_message_with_a_selector_field() {
    let import = sample_tcp();
    let s2c: Vec<&TcpMessage> = opcode(&import, 0x05)
        .sub_opcodes
        .iter()
        .filter(|m| m.direction == Dir::S2C)
        .collect();
    assert_eq!(s2c.len(), 1);
    let m = s2c[0];
    assert_eq!(m.name, "actor_init_transform");
    assert_eq!(m.sub_id, None);
    assert_eq!(m.meta.status, Status::Verified);
    assert_eq!(m.fields.len(), 12);
    assert_eq!(m.fields[0].name, "actor_kind");
    assert_eq!(m.fields[0].ty, TcpTy::Int(IntTy::U8));
    assert!(
        m.fields[0].meaning.contains("0x64"),
        "{}",
        m.fields[0].meaning
    );
}

#[test]
fn s2c_0x15_becomes_three_messages() {
    let import = sample_tcp();
    let subs: Vec<(Option<u16>, Status)> = opcode(&import, 0x15)
        .sub_opcodes
        .iter()
        .map(|m| (m.sub_id, m.meta.status))
        .collect();
    assert_eq!(
        subs,
        [
            (Some(1), Status::Guessed),
            (Some(2), Status::Verified),
            (Some(3), Status::Guessed)
        ]
    );
    let hp = message(&import, 0x15, "name_message_hp_2");
    let name = field(&hp.fields, "name");
    assert_eq!(name.ty, TcpTy::String);
    assert_eq!(name.len, Some(LenSpec::Prefix(IntTy::U16)));
    assert_eq!(name.encoding, Some(Encoding::Ansi));
    assert_eq!(
        names(&message(&import, 0x15, "name_message_mp").fields).last(),
        Some(&"mp")
    );
}

#[test]
fn renamed_fields_keep_the_matrix_name() {
    let import = sample_tcp();
    let m = message(&import, 0x06, "player_attack_event");
    assert_eq!(
        names(&m.fields),
        [
            "attack_kind",
            "attacker_actor_id",
            "target_registry",
            "target_actor_id",
            "is_random",
            "is_unlock_value"
        ]
    );
    let kind = field(&m.fields, "attack_kind");
    assert_eq!(kind.client_name.as_deref(), Some("flagA"));
    assert_eq!(kind.range.as_deref(), Some("1..=2"));
    // A plain conversion keeps no client name.
    assert_eq!(
        field(&m.fields, "is_random").client_name.as_deref(),
        Some("pairBool")
    );
    let ping = message(&import, 0x03, "actor_self_full_request");
    assert_eq!(field(&ping.fields, "actor_id").client_name, None);
}

#[test]
fn two_layouts_of_one_key_are_told_apart_by_when() {
    let import = sample_tcp();
    let find = message(&import, 0x41, "squad_game_find_match");
    let cancel = message(&import, 0x41, "squad_game_cancel_find_match");
    assert_eq!(find.sub_id, Some(1));
    assert!(find.when.as_ref().unwrap().holds_for(1));
    assert!(cancel.when.as_ref().unwrap().holds_for(2));
    let action = field(&cancel.fields, "squad_action");
    assert_eq!(action.constant, Some(FieldConst::Int(2)));
    let players = field(&find.fields, "players");
    assert_eq!(players.ty, TcpTy::Array("SquadGamePlayerInfo".into()));
    assert_eq!(players.len, Some(LenSpec::Field("player_count".into())));
    let player_name = field(&players.fields, "player_name");
    assert_eq!(player_name.encoding, Some(Encoding::Utf8));
}

#[test]
fn zlib_envelope_and_smooth_sync_blob() {
    let import = sample_tcp();
    let zlib = message(&import, 0x04, "zlib_envelope_s2c");
    let block = field(&zlib.fields, "compressed_block");
    assert_eq!(block.ty, TcpTy::ZlibMessage);
    assert_eq!(block.len, Some(LenSpec::Rest));
    assert_eq!(block.inflated_len.as_deref(), Some("uncompressed_length"));

    let sync = message(&import, 0x02, "position_smoothsync_state");
    assert_eq!(
        names(&sync.fields),
        ["smooth_sync_blob_len", "smooth_sync_state"]
    );
    let state = &sync.fields[1];
    assert_eq!(state.ty, TcpTy::Struct("SmoothSyncState".into()));
    assert_eq!(
        state.len,
        Some(LenSpec::Field("smooth_sync_blob_len".into()))
    );
    let x = field(&state.fields, "position_x");
    assert_eq!(x.cond.as_ref().unwrap().to_string(), "sync_flags & 0x01");
    let angular = field(&state.fields, "angular_velocity_x");
    assert_eq!(angular.status, Some(Status::Guessed));
}

#[test]
fn evidence_is_imported_without_captured_values() {
    let import = sample_tcp();
    let ack = message(&import, 0x05, "actor_init_transform");
    let note = field(&ack.fields, "actor_id").note.clone().unwrap();
    assert!(note.contains("0x145646CC0"), "{note}");
    for (lay, m) in import
        .opcodes
        .iter()
        .flat_map(|o| o.sub_opcodes.iter().map(move |m| (o.id, m)))
    {
        for text in texts(m) {
            assert!(
                guard_hits(&text).is_empty(),
                "{lay:#04x} {}: {text}",
                m.name
            );
        }
    }
}

fn texts(m: &TcpMessage) -> Vec<String> {
    fn walk(fields: &[TcpField], out: &mut Vec<String>) {
        for f in fields {
            out.push(f.meaning.clone());
            out.extend(f.value_source.clone());
            out.extend(f.note.clone());
            walk(&f.fields, out);
        }
    }
    let mut out = vec![m.meta.source.clone()];
    walk(&m.fields, &mut out);
    out
}

#[test]
fn sanitizer_drops_capture_clauses_and_masks_numbers() {
    let text = "reader 0x1457ACC00 writes PS+0x38D (SDK line 33288). Dorion frame 3822 value \"Someone\"; \
                self 100001 = data/plan.json; remote ids 1002..100003.";
    let clean = sanitize_evidence(text).unwrap();
    assert!(clean.contains("0x1457ACC00"), "{clean}");
    assert!(clean.contains("SDK line 33288"), "{clean}");
    for gone in ["3822", "Someone", "100001", "1002", "100003"] {
        assert!(!clean.contains(gone), "{gone} in {clean}");
    }
    assert_eq!(sanitize_evidence("pcap frame 12 \"x\"."), None);
    // `e.g.` does not end the capture clause, and a clause of raw bytes is dropped anyway.
    assert_eq!(
        sanitize_evidence("write 8 bytes; pcap e.g. 01 02 03 04 05 06 07 08."),
        Some("write 8 bytes;".into())
    );
    assert_eq!(sanitize_evidence("bytes: 01 02 03 04 05 06 07 08."), None);
    // Summaries of captured values (`self …; remote …`) go, code descriptions stay.
    assert_eq!(
        sanitize_evidence(
            "self: PS+0x38D = byte. Remote branch packs it. self 3; remote 0 for SomeName."
        ),
        Some("self: PS+0x38D = byte. Remote branch packs it.".into())
    );
}

#[test]
fn meanings_lose_their_capture_remarks() {
    assert_eq!(
        scrub_observations("character row pos X (pcap -105770)"),
        "character row pos X"
    );
    assert_eq!(
        scrub_observations("current weight (+0x12A0). pcap 205 (login), then 1778 / 1891."),
        "current weight (+0x12A0)."
    );
    assert_eq!(
        scrub_observations("ServerZone.m_nZoneNumber (zone id; 7000 = Dorion 1)"),
        "ServerZone.m_nZoneNumber (zone id; 7000 = Dorion 1)"
    );
    assert_eq!(
        scrub_observations(
            "sender time when the state was captured (state +0x08); the receiver orders by it"
        ),
        "sender time when the state was captured (state +0x08); the receiver orders by it"
    );
    assert_eq!(
        scrub_observations(
            "nonce chosen by the server ('ABC' in the capture). In the capture it is never a frame; it is inner."
        ),
        "nonce chosen by the server. it is inner."
    );
    assert_eq!(
        scrub_observations("selector (observed 0x01 and 0x03)"),
        "selector"
    );
    // Nothing but an observation: the text stays, without the remark.
    assert_eq!(scrub_observations("pcap 3 (frame 9)"), "pcap 3");
}

#[test]
fn value_sources_lose_example_values_and_meanings_keep_game_data() {
    assert_eq!(
        scrub_value_source("inventory row durability (12345, 23456 on gear; 0 on stackables)"),
        "inventory row durability (<n>, <n> on gear; 0 on stackables)"
    );
    assert_eq!(
        scrub_value_source("row item id (e.g. 123456789, 987654321)"),
        "row item id"
    );
    assert_eq!(
        scrub_value_source("velocity (128 = standing), family-180"),
        "velocity (128 = standing), family-180"
    );
    assert_eq!(
        scrub_observations("row skill id (e.g. 30000001)"),
        "row skill id"
    );
    assert_eq!(
        scrub_observations("zone id; 7000 = map one, clamped to +-2500"),
        "zone id; 7000 = map one, clamped to +-2500"
    );
}

#[test]
fn heap_addresses_of_the_dumped_process_are_removed() {
    assert_eq!(
        scrub_observations("Type, enum EquipmentType (@0x7FE8DE1A5388, live): 0 Rightear"),
        "Type, enum EquipmentType (live): 0 Rightear"
    );
    assert_eq!(
        sanitize_evidence("parms+4 Type (EnumProperty UserStatus @0x7FE8DE1AA978)").as_deref(),
        Some("parms+4 Type (EnumProperty UserStatus)")
    );
    // Image addresses stay.
    assert_eq!(
        scrub_observations("handler 0x14563BE00 at +0x1054"),
        "handler 0x14563BE00 at +0x1054"
    );
}

#[test]
fn guard_finds_secret_shapes() {
    for (text, what) in [
        ("key 0123abcd-0123-0123-0123-0123456789ab here", "guid"),
        ("host 10.1.2.3 port", "ipv4"),
        ("see wss://example.invalid/x", "url"),
        ("token eyJhbGciOiJIUzI1NiJ9 x", "jwt"),
        ("raw 0x0123456789abcdef01 end", "hex_run"),
        ("bytes 01 02 03 04 05 06 07 08 end", "hex_bytes"),
        ("pcap value \"Name\"", "pcap_literal"),
        ("enum @0x7FE8DE1A5388 live", "heap_address"),
    ] {
        assert_eq!(guard_hits(text), [what], "{text}");
    }
    assert!(guard_hits("handler 0x14563BE00, offset +0x1054, 7 zero bytes 00 00 00").is_empty());
}

#[test]
fn imported_opcode_files_load_and_validate() {
    let dir = tempfile::tempdir().unwrap();
    import_enums(
        &fx("legacy").join("dump-enums-sample.jsonl"),
        &dir.path().join("enums"),
    )
    .unwrap();
    let frames = sample_frames(OWN, true);
    let summary = import_tcp_with(
        &legacy("tcp-field-matrix-sample.json"),
        &frames,
        &dir.path().join("enums"),
        &dir.path().join("tcp/opcodes"),
        &sample_rule(),
    )
    .unwrap();
    assert_eq!(summary.records, 9);
    let catalog = load(dir.path(), &b("2026-12-04")).unwrap();
    let errors: Vec<_> = validate(&catalog)
        .into_iter()
        .filter(|f| f.severity() == Severity::Error)
        .collect();
    assert!(errors.is_empty(), "{errors:#?}");
    let mut converted = sample_tcp();
    mark_phase1(&mut converted.opcodes, &frames, &sample_rule()).unwrap();
    let mut back = catalog.tcp;
    // The loader sorts messages; compare in the same order.
    for o in back.iter_mut().chain(converted.opcodes.iter_mut()) {
        o.sub_opcodes
            .sort_by_key(|m| (m.sub_id, m.direction, m.name.clone()));
    }
    converted.opcodes.sort_by_key(|o| o.id);
    assert_eq!(back, converted.opcodes);
}

#[test]
fn import_is_deterministic_and_reports_stale_files() {
    let run = || {
        let dir = tempfile::tempdir().unwrap();
        import_enums(
            &fx("legacy").join("dump-enums-sample.jsonl"),
            &dir.path().join("enums"),
        )
        .unwrap();
        let out = dir.path().join("tcp/opcodes");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("left_over.toml"), "").unwrap();
        let summary = import_tcp_with(
            &legacy("tcp-field-matrix-sample.json"),
            &sample_frames(OWN, true),
            &dir.path().join("enums"),
            &out,
            &sample_rule(),
        )
        .unwrap();
        let stale: Vec<&String> = summary
            .warnings
            .iter()
            .filter(|w| w.contains("not written by this run"))
            .collect();
        assert_eq!(stale.len(), 1, "{:#?}", summary.warnings);
        assert!(stale[0].starts_with("left_over.toml"), "{}", stale[0]);
        (dir, files_below(&out))
    };
    let (_a, first) = run();
    let (_b, second) = run();
    assert!(first.len() > 1);
    assert_eq!(first, second);
}

/// Relative path → content of every file below `root`.
fn files_below(root: &Path) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                let relative = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(relative, std::fs::read_to_string(&path).unwrap());
            }
        }
    }
    out
}

// ---------------------------------------------------------------- Phase 1

const OWN: u64 = 0x0102_0304;
const OTHER: u64 = 0x0a0b;

fn frame(n: u64, direction: Dir, payload: Vec<u8>) -> Frame {
    Frame {
        frame: n,
        pcap: "synthetic-capture_00001.pcap".into(),
        direction,
        payload,
    }
}

fn transform(actor: u64) -> Vec<u8> {
    let mut p = vec![0x05, 0x03];
    p.extend(actor.to_le_bytes());
    p.extend([0u8; 80]);
    p
}

/// Synthetic frames, not cut from a capture: the own actor id, a zlib envelope around a weight
/// update, a remote actor's placement, the own placement and, after the boundary, a mount message.
fn sample_frames(own: u64, with_boundary: bool) -> Vec<Frame> {
    let mut ping = vec![0x03, 0x01, 0x00];
    ping.extend(own.to_le_bytes());
    let weight = [0x12, 1, 0, 0, 0, 2, 0, 0, 0];
    let mut zlib = vec![0x04];
    zlib.extend(u16::try_from(weight.len()).unwrap().to_le_bytes());
    zlib.extend(ro_zlib::compress_level6(&weight).unwrap());
    let mut frames = vec![
        frame(1, Dir::C2S, ping),
        frame(2, Dir::S2C, zlib),
        frame(3, Dir::S2C, transform(OTHER)),
        frame(4, Dir::C2S, vec![0x05, 0x01]),
        frame(5, Dir::S2C, vec![0x99, 0x00]),
    ];
    if with_boundary {
        frames.push(frame(6, Dir::S2C, transform(own)));
    }
    frames.push(frame(7, Dir::C2S, vec![0x33, 0x01]));
    frames
}

fn sample_rule() -> Phase1Rule {
    let mut rule = phase1_rule().unwrap();
    rule.capture = "synthetic-capture".into();
    rule.required
        .retain(|r| [0x03, 0x04, 0x05, 0x12].contains(&r.opcode));
    rule
}

fn phase1_names(import: &TcpImport) -> Vec<String> {
    import
        .opcodes
        .iter()
        .flat_map(|o| o.sub_opcodes.iter().map(move |m| (o, m)))
        .filter(|(o, m)| m.phase.or(o.phase) == Some(1))
        .map(|(o, m)| format!("{:#04x} {}", o.id, m.name))
        .collect()
}

#[test]
fn phase1_marks_every_layout_up_to_the_own_spawn() {
    let mut import = sample_tcp();
    let report = mark_phase1(
        &mut import.opcodes,
        &sample_frames(OWN, true),
        &sample_rule(),
    )
    .unwrap();
    assert_eq!(report.boundary_frame, 6);
    assert_eq!(report.frames, 6);
    assert_eq!(
        phase1_names(&import),
        [
            "0x03 actor_self_full_request",
            "0x04 zlib_envelope_s2c",
            "0x05 actor_init_ack",
            "0x05 actor_init_transform",
            "0x12 item_weight_update",
        ]
    );
    assert_eq!(
        report.without_layout,
        BTreeMap::from([("0x99 s2c".to_owned(), 1)])
    );
}

#[test]
fn phase1_without_the_own_spawn_fails() {
    let mut import = sample_tcp();
    let err = mark_phase1(
        &mut import.opcodes,
        &sample_frames(OWN, false),
        &sample_rule(),
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("boundary"), "{err}");
}

#[test]
fn phase1_missing_a_required_layout_fails() {
    let mut import = sample_tcp();
    let mut rule = sample_rule();
    rule.required = phase1_rule().unwrap().required;
    let err = mark_phase1(&mut import.opcodes, &sample_frames(OWN, true), &rule)
        .unwrap_err()
        .to_string();
    assert!(err.contains("0x35"), "{err}");
}

#[test]
fn committed_phase1_rule_names_the_dorion_capture() {
    let rule = phase1_rule().unwrap();
    assert_eq!(rule.capture, "zone-20261204-141121-multi");
    let required: Vec<u8> = rule.required.iter().map(|r| r.opcode).collect();
    for op in [0x01, 0x35, 0x08, 0x12, 0x13, 0x03, 0x02, 0x04, 0x05, 0x31] {
        assert!(required.contains(&op), "{op:#04x}");
    }
}

// ---------------------------------------------------------------- full data

/// The committed catalog after the full import.
fn load_after_full_import() -> ro_codegen::Catalog {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../catalog");
    load(&root, &b("2026-12-04")).unwrap()
}

#[test]
#[ignore = "full data; run by the phase0-acceptance script"]
fn full_counts() {
    let c = load_after_full_import();
    // The 2677 imported enums (catalog/enums, spec section 17 Phase 0 scope) and the three engine
    // enums written by hand with the UDP packet layer (catalog/udp/packet.toml, Phase 1 Task 8,
    // commit e0cc9c0).
    let packet_enums = [
        "EHandshakeVersion",
        "EHandshakePacketType",
        "EChannelCloseReason",
    ];
    // The server's own enums of the economy log (catalog/enums/server, Phase 3 Task 15, K133,
    // commit 16c1bd66).
    let server_enums = ["EconomyCounterpartKind", "ServerEconomyReason"];
    // The codes of the client's NPC shop checks, written by hand because no reflected enum names
    // them (catalog/enums/rise/shop_errors.toml, Phase 3 Task 23, commit 589ac79b).
    let shop_enums = ["BuyingErrorCode", "SellingErrorCode"];
    // The cash shop's currency and page (catalog/enums/server/economy.toml, Phase 4 Task 25,
    // commit ea412395).
    let cash_shop_enums = ["CashShopCurrency", "CashShopCategory"];
    // The groups of the auto-loot filter, literals of the client's options window
    // (catalog/enums/server/auto_loot.toml, Phase 4 Task 35).
    let auto_loot_enums = ["AutoLootItemGroup"];
    // The refusal codes of the rune window (catalog/enums/server/rune_errors.toml, Phase 5 Task 3,
    // commit 206edcf9): the client has no enum for them.
    let rune_enums = ["RuneErrorCode"];
    // The server's own enums of the clans and the market (catalog/enums/server/social.toml, Phase 6
    // Tasks 3, 12, 12b and 15): no client enum names them.
    let social_enums = [
        "ServerContainer",
        "MarketClaimReason",
        "ClanCurrency",
        "ClanLogEvent",
        "ClanBuildingEffect",
    ];
    // The reasons of the clan bank and of the equipment information (catalog/enums/server/client_17.toml):
    // client build 2026-12-17 brought them, the older dump does not have them.
    let client_17_enums = [
        "EClanBankaCloseReason",
        "EClanBankaPortalResult",
        "EPlayerEquipmentInfoReason",
        "EClanBankaLogOpType",
        // The server's portal operations and bank log events, read in Ghidra (P11-034, RE 39f6597cc).
        "EClanBankaPortalOp",
        "EClanBankaEventType",
    ];
    // The server's own kinds of an account's violations (catalog/enums/server/moderation.toml, Phase 8) and the
    // events of the quest log (catalog/enums/server/quest_log.toml, P9-356, K388).
    let moderation_enums = ["AccountViolationKind", "QuestLogEvent"];
    assert_eq!(
        c.enums.len(),
        2677 + packet_enums.len()
            + server_enums.len()
            + shop_enums.len()
            + cash_shop_enums.len()
            + auto_loot_enums.len()
            + rune_enums.len()
            + social_enums.len()
            + client_17_enums.len()
            + moderation_enums.len()
    );
    for name in packet_enums
        .into_iter()
        .chain(server_enums)
        .chain(shop_enums)
        .chain(cash_shop_enums)
        .chain(auto_loot_enums)
        .chain(rune_enums)
        .chain(social_enums)
        .chain(client_17_enums)
        .chain(moderation_enums)
    {
        assert!(c.enums.iter().any(|e| e.name == name), "{name}");
    }
    // Phase 3 Task 16 added opcode 0x22 (the c2s buff-cancel request).
    assert_eq!(c.tcp.len(), 45);
    // tcp-field-matrix: 143 layouts; 0x15 split into three (+2), s2c 0x05 merged into one (-1, D2);
    // Phase 2 added gate_teleport_request 0x03 (commit c7d549cc, Task 15) and
    // channel_change_request 0x04 (commit 46072aa3, Task 15 official session 2), both c2s (+2).
    // Phase 3 Task 16 added the c2s 0x06 basic-attack request, the c2s 0x18 subs 0x00, 0x02
    // and 0x03 and the c2s 0x22 buff-cancel request (+5).
    assert_eq!(
        c.tcp.iter().map(|o| o.sub_opcodes.len()).sum::<usize>(),
        151
    );
    // The records Phase 1 owns in the implementation matrix (K112, Task 39b); the capture-derived
    // Phase 1 set of the import had 33 (boundary: frame 3822).
    let phase1 = c
        .tcp
        .iter()
        .flat_map(|o| o.sub_opcodes.iter().map(move |m| m.phase.or(o.phase)))
        .filter(|p| *p == Some(1))
        .count();
    // K115: c2s 0x82 (kept and logged) is a Phase 8 stub.
    assert_eq!(phase1, 25);
    let errors: Vec<_> = validate(&c)
        .into_iter()
        .filter(|f| f.severity() == Severity::Error)
        .collect();
    assert!(errors.is_empty(), "{errors:#?}");
}

#[test]
#[ignore = "full data; run by the phase0-acceptance script"]
fn rerunning_the_import_reproduces_the_committed_catalog() {
    // The legacy sources of the committed catalog (the Node prototype, read-only).
    let legacy_root = &common::legacy_root();
    let catalog = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../catalog");
    let dir = tempfile::tempdir().unwrap();
    let enums = dir.path().join("enums");
    let opcodes = dir.path().join("tcp/opcodes");
    let e = import_enums(
        &legacy_root.join("docs/RiseOnline-Win64-Shipping-dump-20261204-193545-Ingame.jsonl"),
        &enums,
    )
    .unwrap();
    let t = ro_codegen::legacy::tcp::import_tcp(
        &legacy_root.join("data/tcp-field-matrix.json"),
        &legacy_root.join("tests/pcap-golden/frames.jsonl"),
        &enums,
        &opcodes,
    )
    .unwrap();
    assert_eq!((e.records, t.records), (2677, 44));
    assert!(e.warnings.is_empty(), "{:#?}", e.warnings);
    assert!(t.warnings.is_empty(), "{:#?}", t.warnings);
    // The server's own enums (catalog/enums/server: the economy log, Phase 3 Task 15, K133) are
    // written by hand, not imported; so is the file of the client's NPC shop codes
    // (catalog/enums/rise/shop_errors.toml, Phase 3 Task 23), which the import leaves in place.
    let mut committed_enums = files_below(&catalog.join("enums"));
    committed_enums
        .retain(|file, _| !file.starts_with("server/") && file != "rise/shop_errors.toml");
    assert!(!committed_enums.is_empty());
    assert_eq!(files_below(&enums), committed_enums);
    // Every difference between the rerun and the committed files must be a listed hand edit
    // (tests/fixtures/legacy/hand-edits.txt, each traced to its commit or decision).
    let imported = files_below(&opcodes);
    let committed = files_below(&catalog.join("tcp/opcodes"));
    assert_eq!(
        imported.keys().collect::<Vec<_>>(),
        committed.keys().collect::<Vec<_>>()
    );
    let mut actual = std::collections::BTreeSet::new();
    for (file, text) in &imported {
        actual.extend(common::legacy::differences(
            &format!("tcp/opcodes/{file}"),
            text,
            &committed[file],
        ));
    }
    let listed = common::legacy::committed_hand_edits()
        .into_iter()
        .filter(|e| e.starts_with("tcp/"))
        .collect();
    common::legacy::write_actual("tcp", &actual);
    common::legacy::assert_only_hand_edits(&actual, &listed);
}

const RERUN_IMPORTED: &str = "# header

[[opcode]]
id = 0x01
name = \"a\"
source = \"s\"
status = \"guessed\"

[[opcode.sub_opcodes]]
sub_id = 0x02
direction = \"c2s\"
meaning = \"m\"
";
const RERUN_COMMITTED: &str = "# other header

[[opcode]]
id = 0x01
name = \"a\"
phase = 1
impl = \"implemented\"
source = \"s. Owning phase 1 (K112).\"
status = \"verified\"

[[opcode.sub_opcodes]]
sub_id = 0x02
direction = \"c2s\"
meaning = \"m\"
unit = \"id\"
";

#[test]
fn the_rerun_comparison_reports_every_unlisted_difference() {
    let found = common::legacy::differences("tcp/opcodes/x.toml", RERUN_IMPORTED, RERUN_COMMITTED);
    // The matrix keys and the owning-phase note are not differences; the status flip and the
    // added unit are.
    let flip = "tcp/opcodes/x.toml | /opcode[\"a\" 0x01] | status";
    let unit = "tcp/opcodes/x.toml | /opcode[\"a\" 0x01]/sub_opcodes[0x02 \"c2s\"] | unit";
    assert_eq!(found, [flip, unit].map(String::from).into_iter().collect());
    // A list that names only the unit lets the status flip fail the comparison.
    let only_unit = common::legacy::hand_edits(&format!(
        "# commit a664d47: units
{unit} | a664d47
"
    ));
    let caught =
        std::panic::catch_unwind(|| common::legacy::assert_only_hand_edits(&found, &only_unit));
    let message = *caught.unwrap_err().downcast::<String>().unwrap();
    assert!(message.contains(flip), "{message}");
    // The full list passes, and an entry that no longer differs fails.
    let both = common::legacy::hand_edits(&format!(
        "# commit a664d47: units
# commit 0000000: flip
{unit} | a664d47
{flip} | 0000000
"
    ));
    common::legacy::assert_only_hand_edits(&found, &both);
    let extra = common::legacy::hand_edits(&format!(
        "# commit a664d47: units
# commit 0000000: flip
{unit} | a664d47
{flip} | 0000000
tcp/opcodes/x.toml | /opcode[\"a\" 0x01] | meaning | a664d47
"
    ));
    assert!(
        std::panic::catch_unwind(|| common::legacy::assert_only_hand_edits(&found, &extra))
            .is_err()
    );
    // An entry citing a commit the header does not list is refused.
    assert!(
        std::panic::catch_unwind(|| common::legacy::hand_edits(&format!(
            "{unit} | a664d47
"
        )))
        .is_err()
    );
}

#[test]
#[ignore = "full data; run by the phase0-acceptance script"]
fn committed_tcp_files_carry_no_observed_values_and_take_the_renames() {
    let catalog = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../catalog");
    let files = files_below(&catalog.join("tcp/opcodes"));
    for (file, text) in &files {
        for line in text.lines() {
            assert!(guard_hits(line).is_empty(), "{file}: {line}");
        }
        // Example values of the captured character that the source matrix carried.
        for value in ["11945", "12000 on gear", "972000449", "30156120", "202 for"] {
            assert!(!text.contains(value), "{file}: {value}");
        }
    }
    let all: String = files.values().cloned().collect();
    assert!(!all.contains("clan_yetki") && all.contains("name = \"clan_authority\""));
    assert!(!all.contains("builder_const_word4_c") && all.contains("builder_const_word4c"));
    assert!(all.contains("client_name = \"clanYetki\""));
}

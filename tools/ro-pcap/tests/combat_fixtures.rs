//! The committed combat fixtures of `ro-pcap convert-combat` (Phase 3 Task 15a, T4-G1).
//!
//! The golden tests read the fixtures of the twelve kills of
//! `docs/phase-3/observation-offline.md` §1.6 (`tests/golden/2026-12-04/phase3/existing/`); the
//! `full` test converts the official captures again (`RO_LEGACY_ROOT`, default
//! `C:/riseonlinepoc`) and compares byte for byte. The item fixtures of Phase 4 Task 22
//! (`combat-items` of `phase3/official`, `combat-d4d-items` of `phase3/existing`) are checked here
//! the same way.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests"
)]

mod common;

use common::combat_records::FIRST_PLACEHOLDER;
use ro_pcap::{
    CombatConvertOptions, Fixture, PLACEHOLDER_SERIAL_BASE, assert_non_vacuous, convert_combat,
    load_fixture_from,
};
use ro_protocol::enums::{MagicOpcodeBluePrint, UnitType};
use ro_protocol::tcp::NameMessageHp2;
use ro_protocol::{Dir, TcpMessage, decode_tcp};
use std::path::{Path, PathBuf};

fn payload(row: &serde_json::Value) -> Vec<u8> {
    hex::decode(row["payload_hex"].as_str().unwrap()).unwrap()
}

/// The directory of the committed combat fixtures, as `load_fixture_from` takes it.
const GOLDEN_ROOT: &str = "../../tests/golden/2026-12-04/phase3";
const GOLDEN_SET: &str = "existing";

/// Tag and capture of the two fixtures.
const FIXTURES: [(&str, &str); 2] = [
    ("d6b", "proxy-20261206-195717_00001_20261206195720.pcapng"),
    ("s3", "proxy-20261210-220526_00001_20261210220537.pcapng"),
];

/// The movement fixture of Phase 3 Task 20 (`manifest-s3moves.toml`): per kill the kill's attack
/// event and six movement states of the monster.
const MOVE_FIXTURES: [(&str, &str); 1] = [(
    "s3moves",
    "proxy-20261210-220526_00001_20261210220537.pcapng",
)];

/// Records per kill: the monster's spawn entry and the records of
/// `docs/phase-3/observation-offline.md` §1.3. A basic attack (K1 to K11): the c2s 0x06 with the
/// target, s2c 0x34/0x00, c2s 0x18/0x01, s2c 0x15/0x02, s2c 0x06 and the s2c 0x18 with flag 1
/// for the attacker. The skill kill K12: c2s 0x19, s2c 0x19, 0x08/0x01, 0x14, 0x34/0x00, 0x15/0x02 and
/// 0x20.
const EXPECTED: [(&str, &str, usize); 12] = [
    ("d6b", "K1", 7),
    ("d6b", "K2", 7),
    ("d6b", "K3", 7),
    ("s3", "K4", 7),
    ("s3", "K5", 7),
    ("s3", "K6", 7),
    ("s3", "K7", 7),
    ("s3", "K8", 7),
    ("s3", "K9", 7),
    ("s3", "K10", 7),
    ("s3", "K11", 7),
    ("s3", "K12", 8),
];

fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(GOLDEN_ROOT)
}

/// The committed fixture of `tag`; a missing or short fixture fails the test (R-TEST-2).
fn golden(tag: &str) -> Fixture {
    load_fixture_from(&golden_dir(), GOLDEN_SET, &format!("combat-{tag}"))
        .unwrap_or_else(|e| panic!("combat-{tag}: {e}"))
}

/// The committed result of converting the manifests of the existing kills (the conversion itself
/// is the `full` test below, which needs the captures): every record is a kill's, the kills hold
/// the records the manifests name, and no record names an actor other than the monster and the
/// attacker's placeholder.
#[test]
fn combat_manifest_of_the_existing_kills_converts() {
    for (tag, _) in FIXTURES {
        let fixture = golden(tag);
        let mut compared = 0;
        for (_, kill, expected) in EXPECTED.iter().filter(|(t, _, _)| *t == tag) {
            let mine: Vec<_> = fixture
                .records
                .iter()
                .filter(|r| r["kill"] == *kill)
                .collect();
            assert_eq!(mine.len(), *expected, "records of {kill}");
            // The monster's entry first; the attacker is a placeholder wherever a record names
            // it, and every actor is the placeholder or the monster.
            assert_eq!(mine[0]["role"], "spawn", "{kill}");
            let Ok(TcpMessage::ActorSpawnFullList(list)) = decode_tcp(Dir::S2C, &payload(mine[0]))
            else {
                panic!("{kill}: the spawn row is not a spawn list")
            };
            assert_eq!(list.entries.len(), 1, "{kill}");
            let monster = list.entries[0].actor_id;
            assert_eq!(list.entries[0].character.unit_type, UnitType::UnitMonster);
            assert!(monster < FIRST_PLACEHOLDER);
            for row in &mine[1..] {
                assert_eq!(row["role"], "record", "{kill}");
                let bytes = payload(row);
                if row["dir"] == "s2c" {
                    let actors: Vec<u64> = match decode_tcp(Dir::S2C, &bytes).unwrap() {
                        TcpMessage::PlayerAttackEvent(m) => {
                            assert!(m.attacker_actor_id >= FIRST_PLACEHOLDER, "{kill}");
                            vec![m.target_actor_id]
                        }
                        TcpMessage::SkillCastPhaseBroadcast(m) => {
                            assert!(m.caster_actor_id >= FIRST_PLACEHOLDER, "{kill}");
                            m.secondary_target_actor_id.into_iter().collect()
                        }
                        TcpMessage::ActorStateFlagBroadcast(m) => vec![m.actor_id],
                        TcpMessage::ActorSkillEffect(m) => vec![m.actor_id],
                        TcpMessage::NameMessageHp2(m) => vec![m.actor_id],
                        _ => Vec::new(),
                    };
                    for actor in actors {
                        assert!(
                            actor == monster || actor >= FIRST_PLACEHOLDER,
                            "{kill}: an actor that is neither the monster nor the placeholder"
                        );
                    }
                }
                compared += 1;
            }
            compared += 1;
        }
        assert_eq!(
            compared,
            fixture.records.len(),
            "every record of combat-{tag} is a kill's"
        );
        // Vacuum guard (R-TEST-3).
        assert_non_vacuous(compared, &fixture);
    }
}

#[test]
fn the_committed_fixtures_hold_the_facts_of_offline_section_one_three() {
    let d6b = golden("d6b");
    let s3 = golden("s3");
    let decoded = |fixture: &Fixture, kill: &str| -> Vec<TcpMessage> {
        fixture
            .records
            .iter()
            .filter(|r| r["kill"] == kill && r["dir"] == "s2c")
            .map(|r| decode_tcp(Dir::S2C, &payload(r)).unwrap())
            .collect()
    };
    let hp_of = |messages: &[TcpMessage]| -> NameMessageHp2 {
        messages
            .iter()
            .find_map(|m| match m {
                TcpMessage::NameMessageHp2(h) => Some(h.clone()),
                _ => None,
            })
            .unwrap()
    };
    let mut compared = 0;
    // K1 to K11: a Chicken (level 4, HP 20) dies of one basic attack: the HP message carries
    // -20, scope 1 and HP 0; the attack event is a melee event; the weapon (slot 6) wears.
    for (tag, kill, _) in EXPECTED.iter().filter(|(_, kill, _)| *kill != "K12") {
        let fixture = if *tag == "d6b" { &d6b } else { &s3 };
        let messages = decoded(fixture, kill);
        let Some(TcpMessage::ActorSpawnFullList(list)) = messages.first() else {
            panic!("{kill}: no spawn entry")
        };
        let short = list.entries[0].character.short_body.as_ref().unwrap();
        assert_eq!(short.player_name.to_ascii(), Some("Chicken"), "{kill}");
        assert_eq!((short.level, short.max_hp, short.hp), (4, 20, 20), "{kill}");
        let hp = hp_of(&messages);
        assert_eq!(
            (hp.scope, hp.attached_value, hp.hp, hp.event_flag),
            (1, -20, 0, 0),
            "{kill}"
        );
        assert_eq!(hp.name.to_ascii(), Some("Chicken"), "{kill}");
        assert_eq!(hp.actor_id, list.entries[0].actor_id, "{kill}");
        assert!(
            messages.iter().any(|m| matches!(m, TcpMessage::PlayerAttackEvent(a)
                if a.attack_kind == 1 && a.is_unlock_value == 1 && a.target_actor_id == hp.actor_id)),
            "{kill}"
        );
        assert!(
            messages
                .iter()
                .any(|m| matches!(m, TcpMessage::ItemDurabilityUpdateSelf(d)
                if d.slot_index == 6 && d.slot_type == 2)),
            "{kill}"
        );
        assert!(
            messages
                .iter()
                .any(|m| matches!(m, TcpMessage::ActorStateFlagBroadcast(f)
                if f.state_flag == 1 && f.actor_id >= FIRST_PLACEHOLDER)),
            "{kill}: the s2c 0x18 with flag 1 for the attacker"
        );
        compared += messages.len();
    }
    // K12: the skill kill of a Manki (level 10, HP 210), with the hit, the effect, the result
    // and the MP cost of the skill (280).
    let k12 = decoded(&s3, "K12");
    let Some(TcpMessage::ActorSpawnFullList(list)) = k12.first() else {
        panic!("K12: no spawn entry")
    };
    let short = list.entries[0].character.short_body.as_ref().unwrap();
    assert_eq!(short.player_name.to_ascii(), Some("Manki"));
    assert_eq!((short.level, short.max_hp), (10, 210));
    let hp = hp_of(&k12);
    assert_eq!((hp.scope, hp.attached_value, hp.hp), (1, -210, 0));
    assert_eq!(hp.name.to_ascii(), Some("Manki"));
    assert!(
        k12.iter()
            .any(|m| matches!(m, TcpMessage::SkillCastPhaseBroadcast(h)
        if h.phase == MagicOpcodeBluePrint::MagicCasting && h.skill_id == 30_156_912
            && h.has_secondary_target == 1))
    );
    assert!(k12.iter().any(
        |m| matches!(m, TcpMessage::MagicAttackResult(r) if r.is_success && r.skill_no == 30_156_912)
    ));
    assert!(
        k12.iter()
            .any(|m| matches!(m, TcpMessage::ActorSkillEffect(e) if e.effect_flag == 36))
    );
    assert!(k12.iter().any(
        |m| matches!(m, TcpMessage::PartyMemberMpUpdate(u) if (u.max_mp, u.mp) == (3336, 3056))
    ));
    compared += k12.len();
    // The client records without a catalog layout stay raw: K3's c2s 0x06 with the target (11
    // bytes), K12's targeted cast (40 bytes).
    let raw = |fixture: &Fixture, kill: &str, opcode: u64| {
        fixture
            .records
            .iter()
            .find(|r| r["kill"] == kill && r["dir"] == "c2s" && r["opcode"] == opcode)
            .map(payload)
    };
    assert_eq!(raw(&d6b, "K3", 0x06).map(|b| b.len()), Some(11));
    assert_eq!(raw(&s3, "K12", 0x19).map(|b| b.len()), Some(40));
    // Vacuum guard: every server record of both fixtures was decoded and compared.
    let server = |fixture: &Fixture| fixture.records.iter().filter(|r| r["dir"] == "s2c").count();
    assert_eq!(compared, server(&d6b) + server(&s3));
    // Five server records in each of K1 to K11 and seven in K12.
    assert_eq!(compared, 62);
}

/// The movement fixture (Phase 3 Task 20): per kill the monster's entry, the kill's attack event
/// and six states of the monster, each its own (actor kind 1, the monster's actor id), none of a
/// player.
#[test]
fn the_movement_fixture_holds_only_the_monsters_own_states() {
    let fixture = golden("s3moves");
    let mut states = 0;
    for kill in ["K4", "K5", "K6", "K7"] {
        let mine: Vec<_> = fixture
            .records
            .iter()
            .filter(|r| r["kill"] == kill)
            .collect();
        assert_eq!(
            mine.len(),
            8,
            "{kill}: the entry, the attack event and six states"
        );
        let Ok(TcpMessage::ActorSpawnFullList(list)) = decode_tcp(Dir::S2C, &payload(mine[0]))
        else {
            panic!("{kill}: no spawn entry first");
        };
        let monster = list.entries[0].actor_id;
        for row in &mine[1..] {
            match decode_tcp(Dir::S2C, &payload(row)).unwrap() {
                TcpMessage::PositionSmoothsyncBroadcast(state) => {
                    assert_eq!(state.actor_kind, 1, "{kill}");
                    assert_eq!(state.actor_id, monster, "{kill}");
                    states += 1;
                }
                TcpMessage::PlayerAttackEvent(event) => {
                    assert_eq!(event.target_actor_id, monster, "{kill}");
                    assert!(event.attacker_actor_id >= FIRST_PLACEHOLDER, "{kill}");
                }
                other => panic!("{kill}: {other:?}"),
            }
        }
    }
    assert_eq!(states, 24);
    assert_non_vacuous(states, &fixture);
}

// --- the official captures (full data) -----------------------------------------------------

fn legacy(relative: &str) -> PathBuf {
    let root = std::env::var("RO_LEGACY_ROOT").unwrap_or_else(|_| "C:/riseonlinepoc".to_owned());
    Path::new(&root).join(relative)
}

#[test]
#[ignore = "full data: reads captures/ of RO_LEGACY_ROOT (default C:/riseonlinepoc)"]
fn the_official_captures_reproduce_the_committed_combat_fixtures() {
    let committed = golden_dir().join(GOLDEN_SET);
    for (tag, capture) in FIXTURES.into_iter().chain(MOVE_FIXTURES) {
        let fixture = golden(tag);
        let dir = tempfile::tempdir().unwrap();
        std::fs::copy(
            committed.join("fixtures.toml"),
            dir.path().join("fixtures.toml"),
        )
        .unwrap();
        let summary = convert_combat(&CombatConvertOptions {
            capture: legacy(&format!("captures/{capture}")),
            manifest: committed.join(format!("manifest-{tag}.toml")),
            out: dir.path().to_path_buf(),
            min_samples: fixture.min_samples,
        })
        .unwrap();
        assert_eq!(summary.records, fixture.records.len());
        for file in [format!("combat-{tag}.jsonl"), "fixtures.toml".to_owned()] {
            assert_eq!(
                std::fs::read_to_string(dir.path().join(&file)).unwrap(),
                std::fs::read_to_string(committed.join(&file)).unwrap(),
                "{file}"
            );
        }
        assert_non_vacuous(summary.records, &fixture);
    }
}

/// The sit of the official session of 2026-12-12 (Phase 3 Task 29, `manifest-sit.toml` of
/// `phase3/official`): converting it again reproduces the committed fixture and its tables byte for
/// byte.
#[test]
#[ignore = "full data: reads captures/ of RO_LEGACY_ROOT (default C:/riseonlinepoc)"]
fn the_official_capture_reproduces_the_committed_sit_fixture() {
    let committed = golden_dir().join("official");
    let fixture = load_fixture_from(&golden_dir(), "official", "combat-sit").unwrap();
    let dir = tempfile::tempdir().unwrap();
    std::fs::copy(
        committed.join("fixtures.toml"),
        dir.path().join("fixtures.toml"),
    )
    .unwrap();
    let summary = convert_combat(&CombatConvertOptions {
        capture: legacy("captures/phase3-official-20261212-173003_00001_20261212173003.pcapng"),
        manifest: committed.join("manifest-sit.toml"),
        out: dir.path().to_path_buf(),
        min_samples: fixture.min_samples,
    })
    .unwrap();
    assert_eq!(summary.records, fixture.records.len());
    for file in ["combat-sit.jsonl", "fixtures.toml"] {
        assert_eq!(
            std::fs::read_to_string(dir.path().join(file)).unwrap(),
            std::fs::read_to_string(committed.join(file)).unwrap(),
            "{file}"
        );
    }
    assert_non_vacuous(summary.records, &fixture);
}

/// The hits of the tested P-DMG group of the official session of 2026-12-12 (Phase 3 Task 34,
/// `manifest-m1.toml` of `phase3/official`: the level-82 priest at attack 1332 without a buff on
/// Mountain Harpie): converting them again reproduces the committed fixture and its tables byte for
/// byte.
#[test]
#[ignore = "full data: reads captures/ of RO_LEGACY_ROOT (default C:/riseonlinepoc)"]
fn the_official_capture_reproduces_the_committed_parity_hits_fixture() {
    let committed = golden_dir().join("official");
    let fixture = load_fixture_from(&golden_dir(), "official", "combat-m1").unwrap();
    let dir = tempfile::tempdir().unwrap();
    std::fs::copy(
        committed.join("fixtures.toml"),
        dir.path().join("fixtures.toml"),
    )
    .unwrap();
    let summary = convert_combat(&CombatConvertOptions {
        capture: legacy("captures/phase3-official-20261212-173003_00001_20261212173003.pcapng"),
        manifest: committed.join("manifest-m1.toml"),
        out: dir.path().to_path_buf(),
        min_samples: fixture.min_samples,
    })
    .unwrap();
    assert_eq!(summary.records, fixture.records.len());
    for file in ["combat-m1.jsonl", "fixtures.toml"] {
        assert_eq!(
            std::fs::read_to_string(dir.path().join(file)).unwrap(),
            std::fs::read_to_string(committed.join(file)).unwrap(),
            "{file}"
        );
    }
    assert_non_vacuous(summary.records, &fixture);
}

// --- the item records (Phase 4 Task 22) ----------------------------------------------------------

/// The item fixtures: directory, tag, capture (under `RO_LEGACY_ROOT`), and the requests of each
/// kind (moves, unequips, equips).
const ITEM_FIXTURES: [(&str, &str, &str, [usize; 3]); 2] = [
    (
        "official",
        "items",
        "captures/phase3-official-20261212-173003_00001_20261212173003.pcapng",
        [5, 5, 5],
    ),
    (
        "existing",
        "d4d-items",
        "pcap/zone-20261204-141121-multi_00001_20261204141122.pcap",
        [0, 4, 2],
    ),
];

/// Whether the alignment holes of a 0x29 `InventorySlotInfo` are zero.
macro_rules! holes_are_zero {
    ($s:expr) => {
        $s.struct_tail_alignment == [0; 7]
            && [
                (
                    $s.ruin_slot1.slot_type_alignment_byte,
                    $s.ruin_slot1.ruin_flag_alignment_bytes,
                ),
                (
                    $s.ruin_slot2.slot_type_alignment_byte,
                    $s.ruin_slot2.ruin_flag_alignment_bytes,
                ),
                (
                    $s.ruin_slot3.slot_type_alignment_byte,
                    $s.ruin_slot3.ruin_flag_alignment_bytes,
                ),
                (
                    $s.ruin_slot4.slot_type_alignment_byte,
                    $s.ruin_slot4.ruin_flag_alignment_bytes,
                ),
            ] == [(0, 0); 4]
    };
}

/// The `holes` count of the `[combat-<tag>.sanitization]` table: the answers whose holes the
/// converter set to zero.
fn table_holes(dir: &str, tag: &str) -> Option<i64> {
    let text = std::fs::read_to_string(golden_dir().join(dir).join("fixtures.toml")).unwrap();
    let tables: toml::Table = text.parse().unwrap();
    tables[&format!("combat-{tag}")]["sanitization"]["holes"].as_integer()
}

/// Every record of the item fixtures is an item request followed by its answer, both catalog
/// records that encode back to their bytes, every item serial of an answer is 0 (a plain stack) or
/// a placeholder (`PLACEHOLDER_SERIAL_BASE` and up, one per distinct serial), and every alignment
/// hole of a 0x29 answer is zero (the official server's leftover memory is not stored, R-SEC-1;
/// every captured 0x29 answer had some).
#[test]
fn the_item_fixtures_hold_requests_answers_and_placeholder_serials() {
    for (dir, tag, _, expected) in ITEM_FIXTURES {
        let fixture = load_fixture_from(&golden_dir(), dir, &format!("combat-{tag}")).unwrap();
        let mut kinds = [0_usize; 3];
        let mut serials = Vec::new();
        let mut read = 0;
        for pair in fixture.records.chunks(2) {
            let [request, answer] = pair else {
                panic!("{tag}: a request without its answer")
            };
            assert_eq!(request["kill"], answer["kill"], "{tag}");
            assert_eq!(
                (request["dir"].as_str(), answer["dir"].as_str()),
                (Some("c2s"), Some("s2c"))
            );
            let asked = decode_tcp(Dir::C2S, &payload(request)).unwrap();
            let told = decode_tcp(Dir::S2C, &payload(answer)).unwrap();
            for (message, bytes) in [(&asked, payload(request)), (&told, payload(answer))] {
                let mut again = Vec::new();
                message.encode(&mut again).unwrap();
                assert_eq!(again, bytes, "{tag}: encodes back");
            }
            match (asked, told) {
                (
                    TcpMessage::ServerMoveInventoryStack(_),
                    TcpMessage::InventoryMoveStackResult(r),
                ) => {
                    kinds[0] += 1;
                    serials.extend([r.new_slot_serial_num, r.old_slot_serial_num]);
                }
                (TcpMessage::SendUnequipItem(_), TcpMessage::UnequipItemResult(r)) => {
                    let s = &r.returned_item;
                    assert!(holes_are_zero!(s), "{tag}: the holes are zero");
                    kinds[1] += 1;
                    serials.push(r.returned_item.serial_num);
                }
                (TcpMessage::SendEquipItem(_), TcpMessage::EquipItemResult(r)) => {
                    let (left, worn) = (&r.inventory_slot_item, &r.equipped_item);
                    assert!(
                        holes_are_zero!(left) && holes_are_zero!(worn),
                        "{tag}: the holes are zero"
                    );
                    kinds[2] += 1;
                    serials.extend([r.inventory_slot_item.serial_num, r.equipped_item.serial_num]);
                }
                (a, t) => panic!("{tag}: {a:?} answered by {t:?}"),
            }
            read += 2;
        }
        assert_eq!(kinds, expected, "{tag}");
        // The converter wrote the 0x29 alignment holes as zero (leftover memory, R-SEC-1).
        assert_eq!(
            table_holes(dir, tag),
            Some(i64::try_from(kinds[1] + kinds[2]).unwrap()),
            "{tag}"
        );
        let placeholders: std::collections::BTreeSet<i64> =
            serials.iter().copied().filter(|s| *s != 0).collect();
        let first = PLACEHOLDER_SERIAL_BASE;
        let last = first + i64::try_from(placeholders.len()).unwrap();
        assert!(
            placeholders.iter().all(|s| (first..last).contains(s)),
            "{tag}: every serial is 0 or a placeholder of the conversion"
        );
        assert!(!placeholders.is_empty(), "{tag}");
        assert_eq!(read, fixture.records.len(), "{tag}");
        assert_non_vacuous(read, &fixture);
    }
}

/// The item requests and answers (Phase 4 Task 22): converting them again reproduces both committed
/// item fixtures and their tables byte for byte.
#[test]
#[ignore = "full data: reads captures/ and pcap/ of RO_LEGACY_ROOT (default C:/riseonlinepoc)"]
fn the_official_captures_reproduce_the_committed_item_fixtures() {
    for (dir, tag, capture, _) in ITEM_FIXTURES {
        let committed = golden_dir().join(dir);
        let fixture = load_fixture_from(&golden_dir(), dir, &format!("combat-{tag}")).unwrap();
        let out = tempfile::tempdir().unwrap();
        std::fs::copy(
            committed.join("fixtures.toml"),
            out.path().join("fixtures.toml"),
        )
        .unwrap();
        let source = legacy(capture);
        assert!(
            source.is_file(),
            "missing input of this full-data test: {capture}"
        );
        let summary = convert_combat(&CombatConvertOptions {
            capture: source,
            manifest: committed.join(format!("manifest-{tag}.toml")),
            out: out.path().to_path_buf(),
            min_samples: fixture.min_samples,
        })
        .unwrap();
        assert_eq!(summary.records, fixture.records.len(), "{tag}");
        assert!(summary.serials > 0, "{tag}: serials replaced");
        for file in [format!("combat-{tag}.jsonl"), "fixtures.toml".to_owned()] {
            assert_eq!(
                std::fs::read_to_string(out.path().join(&file)).unwrap(),
                std::fs::read_to_string(committed.join(&file)).unwrap(),
                "{file}"
            );
        }
        assert_non_vacuous(summary.records, &fixture);
    }
}

// --- the byte windows of the official session (P11-102) -----------------------------------------

/// The windows of `manifest-windows.toml` (P11-102, G-P3-33): per window its direction, opcode, sub-opcode (none
/// for a record without one) and how many records it holds (the manifest's `first`, the eight buff cancels of W2).
const WINDOWS: [(&str, &str, u8, Option<u8>, usize); 5] = [
    ("W1", "c2s", 0x18, Some(0x00), 2),
    ("W2", "c2s", 0x22, None, 8),
    ("W3", "s2c", 0x21, None, 4),
    ("W4", "s2c", 0x25, Some(0x01), 3),
    ("W5", "s2c", 0x26, None, 3),
];

/// P11-102: the committed byte windows hold, per window, records of its one type only, as many as the manifest takes,
/// each decoding with its catalog layout and encoding back to its bytes; the caster of an arrow is a placeholder.
/// Vacuum guard: every window holds a record.
#[test]
fn the_byte_windows_hold_their_record_types() {
    let fixture = load_fixture_from(&golden_dir(), "official", "combat-windows").unwrap();
    assert_non_vacuous(fixture.records.len(), &fixture);
    for (id, dir, opcode, sub, count) in WINDOWS {
        let rows: Vec<&serde_json::Value> = fixture
            .records
            .iter()
            .filter(|row| row["kill"] == id)
            .collect();
        assert_eq!(rows.len(), count, "{id}");
        for row in rows {
            assert_eq!(row["dir"], dir, "{id}");
            let bytes = payload(row);
            assert_eq!(bytes.first(), Some(&opcode), "{id}");
            if let Some(sub) = sub {
                assert_eq!(bytes.get(1), Some(&sub), "{id}");
            }
            let direction = if dir == "c2s" { Dir::C2S } else { Dir::S2C };
            let message = decode_tcp(direction, &bytes).unwrap();
            let mut again = Vec::new();
            message.encode(&mut again).unwrap();
            assert_eq!(again, bytes, "{id}");
            if let TcpMessage::MagicAttackArrowApply(arrow) = message {
                assert!(
                    arrow.caster_actor_id >= FIRST_PLACEHOLDER,
                    "{id}: the caster is a placeholder"
                );
            }
        }
    }
    assert_eq!(
        fixture.records.len(),
        WINDOWS.iter().map(|(.., count)| count).sum::<usize>(),
        "no record outside the windows"
    );
}

/// P11-102: converting the windows of the official session of 2026-12-12 again reproduces the committed fixture and its
/// tables byte for byte.
#[test]
#[ignore = "full data: reads captures/ of RO_LEGACY_ROOT (default C:/riseonlinepoc)"]
fn the_official_capture_reproduces_the_committed_window_fixture() {
    let committed = golden_dir().join("official");
    let fixture = load_fixture_from(&golden_dir(), "official", "combat-windows").unwrap();
    let dir = tempfile::tempdir().unwrap();
    std::fs::copy(
        committed.join("fixtures.toml"),
        dir.path().join("fixtures.toml"),
    )
    .unwrap();
    let summary = convert_combat(&CombatConvertOptions {
        capture: legacy("captures/phase3-official-20261212-173003_00001_20261212173003.pcapng"),
        manifest: committed.join("manifest-windows.toml"),
        out: dir.path().to_path_buf(),
        min_samples: fixture.min_samples,
    })
    .unwrap();
    assert_eq!(summary.records, fixture.records.len());
    for file in ["combat-windows.jsonl", "fixtures.toml"] {
        assert_eq!(
            std::fs::read_to_string(dir.path().join(file)).unwrap(),
            std::fs::read_to_string(committed.join(file)).unwrap(),
            "{file}"
        );
    }
    assert_non_vacuous(summary.records, &fixture);
}

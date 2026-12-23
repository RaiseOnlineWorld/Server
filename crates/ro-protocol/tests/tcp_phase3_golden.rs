//! Phase 3 TCP records against the captures (plan Phase 3 Task 16, golden): every captured frame of
//! a Phase 3 record decodes as that record and encodes back byte for byte. Two fixture sets carry
//! them: the kills of the earlier official captures that Task 15a converted
//! (`tests/golden/2026-12-04/phase3/existing/combat-*.jsonl`: the c2s 0x06 basic-attack request, the
//! targeted c2s 0x19 cast, the c2s 0x18/0x01 state flag and the server's hit records) and the
//! Phase 1 capture (`tests/golden/2026-12-04/tcp-frames.jsonl`: the c2s 0x19 casts of mode 2, the
//! s2c 0x19 cast phase of self casts, results, buffs and the 0x29 equipment records). The fixtures of
//! Tasks 10b and 11b (the official session of 2026-12-12) are not converted yet.
//!
//! The sample count per record is written first (R-TEST-3): a record that loses or gains a frame,
//! or a frame that decodes as another record, fails.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests"
)]

use ro_pcap::{Fixture, assert_non_vacuous, load_fixture, load_fixture_from};
use ro_protocol::enums::{MagicOpcodeBluePrint, MagicSendType, ReplicationType};
use ro_protocol::{Dir, TcpMessage, decode_tcp, matrix};
use std::collections::BTreeMap;
use std::path::Path;

/// The Phase 3 records of the Task 15a kill fixtures (12 kills, K1 to K12), by record id.
const KILLS: [(&str, usize); 10] = [
    ("tcp:0x06:basic_attack_request", 11),
    ("tcp:0x06:player_attack_event", 11),
    ("tcp:0x14:actor_skill_effect", 1),
    ("tcp:0x15:name_message_hp_2", 12),
    ("tcp:0x18:actor_state_flag_01", 11),
    ("tcp:0x18:actor_state_flag_broadcast", 11),
    ("tcp:0x19:skill_cast", 1),
    ("tcp:0x19:skill_cast_phase_broadcast", 1),
    ("tcp:0x20:magic_attack_result", 1),
    ("tcp:0x34:item_durability_update_self", 12),
];

/// The Phase 3 records of the Phase 1 capture fixture, by record id.
const PHASE_ONE_CAPTURE: [(&str, usize); 14] = [
    ("tcp:0x03:actor_self_setup_complete", 3),
    ("tcp:0x08:party_member_status_update", 3),
    ("tcp:0x11:bp_u8_u32_u8_update", 3),
    ("tcp:0x14:actor_skill_effect", 9),
    ("tcp:0x18:actor_state_flag_01", 9),
    ("tcp:0x18:actor_state_flag_broadcast", 25),
    ("tcp:0x19:skill_cast", 21),
    ("tcp:0x19:skill_cast_phase_broadcast", 13),
    ("tcp:0x20:magic_attack_result", 18),
    ("tcp:0x23:magic_type4_damage", 4),
    ("tcp:0x29:equip_item_result", 6),
    ("tcp:0x29:send_equip_item", 6),
    ("tcp:0x29:send_unequip_item", 12),
    ("tcp:0x29:unequip_item_result", 12),
];

fn total(counts: &[(&str, usize)]) -> usize {
    counts.iter().map(|(_, n)| n).sum()
}

/// The decoded Phase 3 records of `fx`, each checked to encode back to its captured bytes, with
/// their per-record counts. Spawn entries (a Phase 1 record) and the records of other phases are
/// left out.
fn phase_three(fx: &Fixture) -> (BTreeMap<&'static str, usize>, Vec<TcpMessage>) {
    let mut counts = BTreeMap::new();
    let mut messages = Vec::new();
    for r in &fx.records {
        if r.get("role").and_then(|v| v.as_str()) == Some("spawn") {
            continue;
        }
        let dir = match r["dir"].as_str().unwrap() {
            "c2s" => Dir::C2S,
            "s2c" => Dir::S2C,
            other => panic!("direction {other}"),
        };
        let bytes = hex::decode(r["payload_hex"].as_str().unwrap()).unwrap();
        let source = r["source_ref"].as_str().unwrap();
        let msg = decode_tcp(dir, &bytes).unwrap_or_else(|e| panic!("{source}: {e}"));
        let entry = matrix::tcp_record(&msg).expect("every record is a matrix row");
        if entry.phase != 3 {
            continue;
        }
        let mut back = Vec::new();
        msg.encode(&mut back).unwrap();
        assert_eq!(back, bytes, "{source}: {}", entry.id);
        *counts.entry(entry.id).or_default() += 1;
        messages.push(msg);
    }
    (counts, messages)
}

fn kill_fixtures() -> Vec<Fixture> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden/2026-12-04/phase3");
    ["combat-d6b", "combat-s3"]
        .into_iter()
        .map(|name| load_fixture_from(&root, "existing", name).unwrap())
        .collect()
}

#[test]
fn the_phase_three_records_of_the_kill_fixtures_decode_as_themselves_and_roundtrip() {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut messages = Vec::new();
    for fx in kill_fixtures() {
        let (c, m) = phase_three(&fx);
        for (id, n) in c {
            *counts.entry(id).or_default() += n;
        }
        messages.extend(m);
    }
    assert_eq!(counts, BTreeMap::from(KILLS));
    let compared: usize = counts.values().sum();
    assert_non_vacuous(
        compared,
        &Fixture {
            records: Vec::new(),
            min_samples: total(&KILLS),
        },
    );

    // Every basic-attack request names a monster of the AI registry, after the raw byte 1.
    let requests: Vec<_> = messages
        .iter()
        .filter_map(|m| match m {
            TcpMessage::BasicAttackRequest(r) => Some(r),
            _ => None,
        })
        .collect();
    assert_eq!(requests.len(), 11);
    assert!(
        requests
            .iter()
            .all(|r| r.request_flag == 1 && r.target_registry == ReplicationType::AiRep)
    );
    // Each names the target of a server attack event of the same kill set.
    for r in &requests {
        assert!(messages.iter().any(|m| matches!(m,
            TcpMessage::PlayerAttackEvent(e) if e.target_actor_id == r.target_actor_id)));
    }
    // K12: the targeted cast (mode 1, phase 1) and its broadcast name the same skill and target.
    let cast = messages
        .iter()
        .find_map(|m| match m {
            TcpMessage::SkillCast(c) => Some(c),
            _ => None,
        })
        .unwrap();
    assert_eq!(cast.phase, MagicOpcodeBluePrint::MagicCasting);
    assert_eq!(cast.cast_mode, MagicSendType::Target);
    assert_eq!(cast.target_registry, Some(ReplicationType::AiRep));
    // A priest skill: its Location vector is the zero vector (E2E-A m-2).
    assert_eq!(
        (
            cast.target_location_x,
            cast.target_location_y,
            cast.target_location_z
        ),
        (Some(0.0), Some(0.0), Some(0.0))
    );
    let phase = messages
        .iter()
        .find_map(|m| match m {
            TcpMessage::SkillCastPhaseBroadcast(b) => Some(b),
            _ => None,
        })
        .unwrap();
    assert_eq!(phase.phase, MagicOpcodeBluePrint::MagicCasting);
    assert_eq!(phase.skill_id, cast.skill_id);
    assert_eq!(phase.secondary_target_actor_id, cast.target_actor_id);
    // Every s2c 0x18 echoes the flag 1 of its c2s 0x18/0x01.
    assert!(messages.iter().all(|m| !matches!(m,
        TcpMessage::ActorStateFlagBroadcast(b) if b.state_flag != 1)));
}

#[test]
fn the_phase_three_records_of_the_phase_one_capture_decode_as_themselves_and_roundtrip() {
    let fx = load_fixture("2026-12-04", "tcp-frames");
    let (counts, messages) = phase_three(&fx);
    assert_eq!(counts, BTreeMap::from(PHASE_ONE_CAPTURE));
    let compared: usize = counts.values().sum();
    assert_non_vacuous(
        compared,
        &Fixture {
            records: Vec::new(),
            min_samples: total(&PHASE_ONE_CAPTURE),
        },
    );
    // Every cast of this capture is the mode 2 form (31 bytes, a location), phase 1 or 3.
    let casts: Vec<_> = messages
        .iter()
        .filter_map(|m| match m {
            TcpMessage::SkillCast(c) => Some(c),
            _ => None,
        })
        .collect();
    assert_eq!(casts.len(), 21);
    for c in &casts {
        assert_eq!(c.cast_mode, MagicSendType::TargetLocation);
        assert!(matches!(
            c.phase,
            MagicOpcodeBluePrint::MagicCasting | MagicOpcodeBluePrint::MagicEffecting
        ));
        assert!(c.target_actor_id.is_none() && c.target_pos_x.is_some());
    }
    assert!(
        casts
            .iter()
            .any(|c| c.phase == MagicOpcodeBluePrint::MagicEffecting)
    );
    // The broadcasts of these self casts carry no target.
    assert!(messages.iter().all(|m| !matches!(m,
        TcpMessage::SkillCastPhaseBroadcast(b) if b.secondary_target_actor_id.is_some())));
}

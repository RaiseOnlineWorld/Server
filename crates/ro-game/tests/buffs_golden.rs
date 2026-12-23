//! The buff records against the captures (plan Phase 3 Task 28; R-PROTO-8, R-TEST-3/4): every
//! captured s2c 0x23 `magic_type4_damage`, s2c 0x11 buff end and s2c 0x08/0x03
//! `party_member_status_update` of `tests/golden/2026-12-04/tcp-frames.jsonl` is written again by the
//! server's writers (`ro_game::buff::records`) from the values it names, and must be the captured
//! bytes; the order of the end's two records inside their frame is the captured one. No tolerance;
//! the sample counts come first.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "test code"
)]

use std::time::Instant;

use ro_content::MagicId;
use ro_game::buff::{AppliedAmounts, Buff, BuffType, records};
use ro_game::unit::{ActorId, PlayerId, UnitRef};
use ro_pcap::{Fixture, assert_non_vacuous, load_fixture};
use ro_protocol::enums::{ReplicationType, UserStatus, UserStatusBehaviour};
use ro_protocol::{Dir, TcpMessage, decode_tcp};

/// The captured s2c 0x23 of the fixture: `Sprint` (30156120) on a player, in four captures.
const CAPTURED_APPLIED: usize = 4;
/// The captured buff ends (s2c 0x11 `slot_flag` 4), each with its s2c 0x08/0x03 in the same frame.
const CAPTURED_ENDS: usize = 3;

/// Every captured record of `want` in the fixture, with its frame and its bytes.
fn captured(want: impl Fn(&TcpMessage) -> bool) -> (Fixture, Vec<(String, TcpMessage, Vec<u8>)>) {
    let fx = load_fixture("2026-12-04", "tcp-frames");
    let mut out = Vec::new();
    for r in &fx.records {
        if r["dir"] != "s2c" {
            continue;
        }
        let bytes = hex::decode(r["payload_hex"].as_str().unwrap()).unwrap();
        if let Ok(msg) = decode_tcp(Dir::S2C, &bytes)
            && want(&msg)
        {
            out.push((r["source_ref"].as_str().unwrap().to_owned(), msg, bytes));
        }
    }
    (fx, out)
}

fn encode(msg: &TcpMessage) -> Vec<u8> {
    let mut bytes = Vec::new();
    msg.encode(&mut bytes).unwrap();
    bytes
}

/// Golden (R-PROTO-8): every captured s2c 0x23 is written again by [`records::applied`] from the
/// buff it names (the skill, its `BuffType`, its `Speed`, the remaining milliseconds) on the captured
/// actor: the captured bytes, no tolerance.
// covers: tcp:0x23:magic_type4_damage
#[test]
fn captured_0x23_frames_are_written_byte_for_byte() {
    let (fx, all) = captured(|m| matches!(m, TcpMessage::MagicType4Damage(_)));
    assert_eq!(all.len(), CAPTURED_APPLIED);
    let mut compared = 0;
    for (source, msg, bytes) in &all {
        let TcpMessage::MagicType4Damage(theirs) = msg else {
            unreachable!()
        };
        assert!(theirs.stun, "{source}: 1 in every captured frame");
        let buff = Buff {
            magic: MagicId(theirs.skill_id),
            kind: BuffType(i32::from(theirs.magic_type4_kind)),
            ends_at: Instant::now(),
            caster: UnitRef::Player(PlayerId::default()),
            applied: AppliedAmounts::default(),
            debuff: false,
            speed_percent: theirs.speed as i32,
        };
        let actor = (
            ActorId::new(theirs.actor_id).unwrap(),
            ReplicationType::try_from(theirs.actor_realm).unwrap(),
        );
        let ours = records::applied(actor, &buff, theirs.duration as u64).unwrap();
        assert_eq!(&ours, msg, "{source}");
        assert_eq!(&encode(&ours), bytes, "{source}: byte for byte");
        compared += 1;
    }
    assert_non_vacuous(
        compared,
        &Fixture {
            records: Vec::new(),
            min_samples: fx.min_samples.min(CAPTURED_APPLIED),
        },
    );
}

/// Golden: every captured buff end (s2c 0x11 `slot_flag` 4) and every s2c 0x08/0x03 is written again
/// by [`records::ended`] and [`records::speed_cured`]; in each captured frame the 0x11 comes first.
// covers: tcp:0x11:bp_u8_u32_u8_update tcp:0x08:party_member_status_update
#[test]
fn captured_buff_ends_are_written_byte_for_byte_in_their_order() {
    let (fx, ends) = captured(|m| matches!(m, TcpMessage::BpU8U32U8Update(_)));
    let (_, statuses) = captured(|m| matches!(m, TcpMessage::PartyMemberStatusUpdate(_)));
    assert_eq!((ends.len(), statuses.len()), (CAPTURED_ENDS, CAPTURED_ENDS));
    let mut compared = 0;
    for ((end_source, end, end_bytes), (status_source, status, status_bytes)) in
        ends.iter().zip(&statuses)
    {
        assert_eq!(end_source, status_source, "the same frame");
        let TcpMessage::BpU8U32U8Update(e) = end else {
            unreachable!()
        };
        assert_eq!(e.slot_flag, records::SLOT_FLAG_BUFF_END);
        let ours = records::ended(
            MagicId(e.item_instance_id as i32),
            BuffType(i32::from(e.kind)),
        )
        .unwrap();
        assert_eq!(&encode(&ours), end_bytes, "{end_source}");
        let TcpMessage::PartyMemberStatusUpdate(s) = status else {
            unreachable!()
        };
        assert_eq!(
            (s.user_status_type, s.user_status_behaviour),
            (
                UserStatus::UserStatusSpeed,
                UserStatusBehaviour::UserStatusCure
            )
        );
        assert_eq!(&encode(&records::speed_cured(s.character_id)), status_bytes);
        compared += 2;
    }
    // The order inside the frame: the fixture keeps the frame's records in order.
    let fx_all = load_fixture("2026-12-04", "tcp-frames");
    for (source, _, _) in &ends {
        let in_frame: Vec<i64> = fx_all
            .records
            .iter()
            .filter(|r| r["source_ref"].as_str() == Some(source.as_str()) && r["dir"] == "s2c")
            .map(|r| r["opcode"].as_i64().unwrap())
            .collect();
        assert_eq!(in_frame, vec![0x11, 0x08], "{source}");
    }
    assert_non_vacuous(
        compared,
        &Fixture {
            records: Vec::new(),
            min_samples: fx.min_samples.min(2 * CAPTURED_ENDS),
        },
    );
}

//! The byte windows of the official session 2026-12-12 (P11-102, G-P3-33, R-PROTO-8): the records `ro-pcap
//! convert-combat` cut with `manifest-windows.toml` (`tests/golden/2026-12-04/phase3/official/combat-windows.jsonl`),
//! compared byte for byte with what our server writes and reads.
//!
//! - **s2c 0x21** (W3, another player's arrows): [`records::arrow_apply`] with the caster, skill and target the record
//!   carries gives the captured bytes (the caster's actor id is the converter's placeholder, in the input and the
//!   expected bytes alike).
//! - **s2c 0x25/0x01** (W4, a monster's over-time effect on the player): [`records::over_time_self`] with the skill.
//! - **c2s 0x18/0x00** (W1) and **c2s 0x22** (W2): each decodes as the request the server handles (the target
//!   selection, the buff cancel) and encodes back to its bytes.
//!
//! The montage of s2c 0x26 (W5) is written by the monster itself and compared in `npc_wire_golden`
//! (`a_monster_writes_the_captured_window_montages`). Each window's record count is checked first (R-TEST-3).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

use std::path::Path;

use ro_content::MagicId;
use ro_game::magic::records;
use ro_game::unit::ActorId;
use ro_pcap::{Fixture, assert_non_vacuous, load_fixture_from};
use ro_protocol::{Dir, TcpMessage, decode_tcp};

fn phase3() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden/2026-12-04/phase3")
}

fn windows() -> Fixture {
    let fixture = load_fixture_from(&phase3(), "official", "combat-windows").unwrap();
    assert_non_vacuous(fixture.records.len(), &fixture);
    fixture
}

/// The payloads of window `id`, in capture order.
fn window(fixture: &Fixture, id: &str) -> Vec<Vec<u8>> {
    fixture
        .records
        .iter()
        .filter(|row| row["kill"] == id)
        .map(|row| hex::decode(row["payload_hex"].as_str().unwrap()).unwrap())
        .collect()
}

fn encoded(message: &TcpMessage) -> Vec<u8> {
    let mut out = Vec::new();
    message.encode(&mut out).unwrap();
    out
}

// covers: tcp:0x21:magic_attack_arrow_apply
#[test]
fn the_captured_arrows_are_the_records_our_server_writes() {
    let fixture = windows();
    let arrows = window(&fixture, "W3");
    assert_eq!(arrows.len(), 4, "the manifest's first");
    for captured in arrows {
        let Ok(TcpMessage::MagicAttackArrowApply(arrow)) = decode_tcp(Dir::S2C, &captured) else {
            panic!("W3 holds arrows only");
        };
        let caster = (
            ActorId::new(arrow.caster_actor_id).unwrap(),
            arrow.caster_realm,
        );
        let target = arrow
            .target_actor_id
            .zip(arrow.target_realm)
            .map(|(id, realm)| (ActorId::new(id).unwrap(), realm));
        let ours = records::arrow_apply(caster, MagicId(arrow.skill_id), target);
        assert_eq!(encoded(&ours), captured);
    }
}

// covers: tcp:0x25:magic_type3_time_damage_self
#[test]
fn the_captured_over_time_effects_are_the_records_our_server_writes() {
    let fixture = windows();
    let effects = window(&fixture, "W4");
    assert_eq!(effects.len(), 3, "the manifest's first");
    for captured in effects {
        let Ok(TcpMessage::MagicType3TimeDamageSelf(effect)) = decode_tcp(Dir::S2C, &captured)
        else {
            panic!("W4 holds over-time effects only");
        };
        let ours = records::over_time_self(MagicId(effect.skill_id));
        assert_eq!(encoded(&ours), captured);
    }
}

// covers: tcp:0x18:actor_state_flag_00 tcp:0x22:buff_cancel_request
#[test]
fn the_captured_requests_decode_as_the_requests_our_server_handles() {
    let fixture = windows();
    let selections = window(&fixture, "W1");
    let cancels = window(&fixture, "W2");
    assert_eq!((selections.len(), cancels.len()), (2, 8));
    for captured in selections {
        let message = decode_tcp(Dir::C2S, &captured).unwrap();
        assert!(
            matches!(message, TcpMessage::ActorStateFlag00(_)),
            "{message:?}"
        );
        assert_eq!(encoded(&message), captured);
    }
    for captured in cancels {
        let message = decode_tcp(Dir::C2S, &captured).unwrap();
        assert!(
            matches!(message, TcpMessage::BuffCancelRequest(_)),
            "{message:?}"
        );
        assert_eq!(encoded(&message), captured);
    }
}

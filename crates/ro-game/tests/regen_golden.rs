//! Sitting and regeneration against the official sit of 2026-12-12 (plan Phase 3 Task 29, golden;
//! fix round 1, m-4): the records `ro-pcap convert-combat` cut with `manifest-sit.toml`
//! (`tests/golden/2026-12-04/phase3/official/combat-sit.jsonl`, `official-session-mining.md` §7).
//!
//! - **The sit:** the c2s 0x18/0x02 decodes as the sit request, and the server's s2c 0x18 echo is
//!   the record our writer makes for the sitter's actor with flag 2, byte for byte.
//! - **The ticks:** every s2c 0x08/0x00 and 0x08/0x01 is the record our player writes with the
//!   captured values, byte for byte; each HP record comes before its MP record (the body's sitting
//!   order); and every tick after the first is the port of `HPTimeChange` applied to the values
//!   before it (level 82, sitting: +309 HP and +153 MP).
//!
//! The sample count is checked against the fixture's lower bound (R-TEST-3).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

mod common;

use std::path::Path;

use ro_content::PlayerClass;
use ro_game::combat::records::state_flag;
use ro_game::posture::SIT_FLAG;
use ro_game::random_stream::FRandomStream;
use ro_game::regen::{self, RegenInputs, RegenSettings};
use ro_game::unit::ActorId;
use ro_pcap::{assert_non_vacuous, load_fixture_from};
use ro_protocol::enums::PlayerResHpType;
use ro_protocol::{Dir, TcpMessage, decode_tcp};
use ro_util::CharacterId;

/// The level of the observation Priest (`official-session-mining.md` §1).
const LEVEL: u8 = 82;

fn golden_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden/2026-12-04/phase3")
}

fn encode(msg: &TcpMessage) -> Vec<u8> {
    let mut bytes = Vec::new();
    msg.encode(&mut bytes).unwrap();
    bytes
}

/// The port's sitting tick of a level-82 player with HP `hp` of `max_hp` and MP `mp` of `max_mp`.
fn sitting_tick(hp: i32, max_hp: i32, mp: i32, max_mp: i32) -> (i32, i32) {
    let mut unit = common::player(&common::warrior_row(), 1).unit;
    unit.health = hp;
    unit.max_health = max_hp;
    unit.mana = mp;
    unit.max_mana = max_mp;
    let inputs = RegenInputs {
        res_hp_type: PlayerResHpType::PlayerUserSitdown,
        ..RegenInputs::standing(LEVEL, PlayerClass::Paladin)
    };
    let settings = RegenSettings::new(&common::content().mechanics, false);
    let mut stream = FRandomStream::with_seed(1);
    let tick = regen::tick(&unit, &inputs, &mut stream, 0, &settings)
        .unwrap()
        .unwrap();
    (tick.hp, tick.mp)
}

#[test]
fn the_official_sit_and_its_ticks_are_written_and_computed_as_captured() {
    let fx = load_fixture_from(&golden_root(), "official", "combat-sit").unwrap();
    let records: Vec<(Dir, Vec<u8>)> = fx
        .records
        .iter()
        .map(|r| {
            let dir = if r["dir"] == "c2s" {
                Dir::C2S
            } else {
                Dir::S2C
            };
            (
                dir,
                hex::decode(r["payload_hex"].as_str().unwrap()).unwrap(),
            )
        })
        .collect();
    let mut compared = 0;
    // The sit request and its echo.
    let (dir, sit) = &records[0];
    assert_eq!(*dir, Dir::C2S);
    assert!(matches!(
        decode_tcp(Dir::C2S, sit).unwrap(),
        TcpMessage::SitDownRequest(_)
    ));
    compared += 1;
    let TcpMessage::ActorStateFlagBroadcast(echo) = decode_tcp(Dir::S2C, &records[1].1).unwrap()
    else {
        panic!("the second record is the echo");
    };
    let ours = state_flag(ActorId::new(echo.actor_id).unwrap(), SIT_FLAG);
    assert_eq!(encode(&ours), records[1].1, "the echo, byte for byte");
    compared += 1;
    // The ticks: (HP, max HP), then (MP, max MP), five times.
    let mut ticks: Vec<((i32, i32), (i32, i32))> = Vec::new();
    for pair in records[2..].chunks(2) {
        let (TcpMessage::PartyMemberHpUpdate(hp), TcpMessage::PartyMemberMpUpdate(mp)) = (
            decode_tcp(Dir::S2C, &pair[0].1).unwrap(),
            decode_tcp(Dir::S2C, &pair[1].1).unwrap(),
        ) else {
            panic!("an HP record and then its MP record");
        };
        let mut player = common::player(&common::warrior_row(), 1);
        player.character = CharacterId(i64::from(hp.character_id));
        player.unit.max_health = i32::try_from(hp.max_hp).unwrap();
        player.unit.health = i32::try_from(hp.hp).unwrap();
        player.unit.max_mana = i32::try_from(mp.max_mp).unwrap();
        player.unit.mana = i32::try_from(mp.mp).unwrap();
        let hp_ours = TcpMessage::PartyMemberHpUpdate(player.health_update().unwrap());
        let mp_ours = TcpMessage::PartyMemberMpUpdate(player.mana_update().unwrap());
        assert_eq!(encode(&hp_ours), pair[0].1, "an HP tick, byte for byte");
        assert_eq!(encode(&mp_ours), pair[1].1, "an MP tick, byte for byte");
        compared += 2;
        ticks.push((
            (player.unit.health, player.unit.max_health),
            (player.unit.mana, player.unit.max_mana),
        ));
    }
    assert_eq!(ticks.len(), 5, "five sitting ticks");
    for step in ticks.windows(2) {
        let ((hp, max_hp), (mp, max_mp)) = step[0];
        let ((next_hp, _), (next_mp, _)) = step[1];
        let (gain_hp, gain_mp) = sitting_tick(hp, max_hp, mp, max_mp);
        assert_eq!((hp + gain_hp, mp + gain_mp), (next_hp, next_mp));
        compared += 2;
    }
    assert_non_vacuous(compared, &fx);
}

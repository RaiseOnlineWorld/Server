//! `ro-pcap convert-combat` with a manifest of sits (Phase 3 Task 29): a player's sit and its
//! regeneration ticks. The test builds a zone TCP stream with invented values
//! (`common::combat_records`): the own character record, the c2s 0x18/0x02, the s2c 0x18 echo with
//! flag 2 and two s2c 0x08 ticks. The committed fixture of the official sit is tested in
//! `crates/ro-game/tests/regen_golden.rs`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests"
)]

mod common;

use common::combat_records::{
    FIRST_PLACEHOLDER, OWN_ACTOR_ID, OWN_CHARACTER_ID, STRANGER_ACTOR_ID, enc, own_record,
};
use common::tcp_capture::Zone;
use ro_pcap::{CombatConvertOptions, ConvertError, convert_combat};
use ro_protocol::tcp::{ActorStateFlagBroadcast, PartyMemberHpUpdate, PartyMemberMpUpdate};
use ro_protocol::{Dir, TcpMessage, decode_tcp};
use std::path::PathBuf;

fn echo(actor_id: u64) -> Vec<u8> {
    enc(TcpMessage::ActorStateFlagBroadcast(
        ActorStateFlagBroadcast {
            state_flag: 2,
            actor_id,
        },
    ))
}

fn own_hp(hp: u32) -> Vec<u8> {
    enc(TcpMessage::PartyMemberHpUpdate(PartyMemberHpUpdate {
        character_id: OWN_CHARACTER_ID,
        max_hp: 4154,
        hp,
    }))
}

fn own_mp(mp: u32) -> Vec<u8> {
    enc(TcpMessage::PartyMemberMpUpdate(PartyMemberMpUpdate {
        character_id: OWN_CHARACTER_ID,
        max_mp: 3336,
        mp,
        need_equip_repair: 0,
        need_weapon_repair: 0,
    }))
}

struct Built {
    _dir: tempfile::TempDir,
    capture: PathBuf,
    manifest: PathBuf,
    out: PathBuf,
}

/// A capture with one sit; `stranger` adds an echo of another player to the sit's records.
fn build(stranger: bool) -> Built {
    let mut zone = Zone::new(23_000);
    zone.s2c(&own_record());
    let sit = zone.c2s(&[0x18, 0x02]);
    let flag = zone.s2c(&echo(OWN_ACTOR_ID));
    let other = stranger.then(|| zone.s2c(&echo(STRANGER_ACTOR_ID)));
    let hp = zone.s2c(&own_hp(2398));
    let mp = zone.s2c(&own_mp(1216));
    let file = zone.finish();
    let dir = tempfile::tempdir().unwrap();
    let capture = dir.path().join("zone-synthetic.pcapng");
    std::fs::write(&capture, &file).unwrap();
    let extra = other.map_or_else(String::new, |f| format!("\"s2c {f} 0x18\",\n"));
    let text = format!(
        "build = \"2026-12-04\"\ncapture = \"zone-synthetic.pcapng\"\ntag = \"sitx\"\n\n\
         [[sit]]\nid = \"S1\"\nrecords = [\n\"c2s {sit} 0x18/0x02\",\n\"s2c {flag} 0x18\",\n{extra}\"s2c {hp} 0x08/0x00\",\n\"s2c {mp} 0x08/0x01\",\n]\n"
    );
    let manifest = dir.path().join("manifest-sitx.toml");
    std::fs::write(&manifest, text).unwrap();
    let out = dir.path().join("out");
    Built {
        capture,
        manifest,
        out,
        _dir: dir,
    }
}

fn options(built: &Built) -> CombatConvertOptions {
    CombatConvertOptions {
        capture: built.capture.clone(),
        manifest: built.manifest.clone(),
        out: built.out.clone(),
        min_samples: 4,
    }
}

#[test]
fn a_sit_converts_with_the_sitter_and_its_character_replaced() {
    let built = build(false);
    let summary = convert_combat(&options(&built)).unwrap();
    assert_eq!(summary.kills, [("S1".to_owned(), 4)]);
    assert_eq!((summary.actor_ids, summary.character_ids), (1, 2));
    let rows: Vec<serde_json::Value> = std::fs::read_to_string(built.out.join("combat-sitx.jsonl"))
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let payloads: Vec<Vec<u8>> = rows
        .iter()
        .map(|r| hex::decode(r["payload_hex"].as_str().unwrap()).unwrap())
        .collect();
    assert_eq!(payloads[0], [0x18, 0x02], "the client record as captured");
    assert_eq!(
        payloads[1],
        echo(FIRST_PLACEHOLDER),
        "the sitter's placeholder"
    );
    for (payload, dir) in payloads.iter().zip(rows.iter().map(|r| r["dir"].clone())) {
        let own = OWN_CHARACTER_ID.to_le_bytes();
        assert!(!payload.windows(4).any(|w| w == own), "{payload:02x?}");
        assert!(!payload.windows(8).any(|w| w == OWN_ACTOR_ID.to_le_bytes()));
        if dir == "s2c" {
            decode_tcp(Dir::S2C, payload).unwrap();
        }
    }
    let TcpMessage::PartyMemberHpUpdate(hp) = decode_tcp(Dir::S2C, &payloads[2]).unwrap() else {
        panic!()
    };
    assert_eq!((hp.max_hp, hp.hp), (4154, 2398), "the values are kept");
    let tables: toml::Table = std::fs::read_to_string(built.out.join("fixtures.toml"))
        .unwrap()
        .parse()
        .unwrap();
    let table = &tables["combat-sitx"];
    assert_eq!(table["sits"].as_integer(), Some(1));
    assert_eq!(table["records"].as_integer(), Some(4));
    assert_eq!(table["records_per_sit"]["S1"].as_integer(), Some(4));
    assert_eq!(
        table["sanitization"]["sitter_actor_ids"].as_integer(),
        Some(1)
    );
}

#[test]
fn a_sit_naming_another_player_or_no_echo_is_refused_and_nothing_is_written() {
    let built = build(true);
    assert!(matches!(
        convert_combat(&options(&built)),
        Err(ConvertError::Layout { .. })
    ));
    assert!(!built.out.exists(), "nothing was written");
    // Without its echo the sit names no sitter.
    let built = build(false);
    let text = std::fs::read_to_string(&built.manifest).unwrap();
    let without: String = text
        .lines()
        .filter(|l| !l.contains(" 0x18\""))
        .map(|l| format!("{l}\n"))
        .collect();
    std::fs::write(&built.manifest, without).unwrap();
    assert!(matches!(
        convert_combat(&options(&built)),
        Err(ConvertError::Layout { .. })
    ));
    assert!(!built.out.exists());
}

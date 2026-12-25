//! Every name placeholder of every committed fixture has the fixed name form (Phase 3 Task 26 fix
//! round 3, review S-1; K125): `n`, then `x` up to the length, then the name's number. A
//! placeholder that kept the real name's letter case, digits or separators could single the name
//! out in a public list. The names are read where each fixture holds them:
//!
//! - `tcp-frames.jsonl`: the player and clan names the TCP layouts name ([`tcp_name_texts`]);
//! - `sio-chat.jsonl`: the `PlayerName` of each s2c `chatMessage`;
//! - `phase3/official/udp-opens.jsonl`: a loot box's `OwnerID`;
//! - `phase3/existing/udp-death.jsonl`: the two names of each death notice (the official
//!   `udp-death.jsonl` holds none);
//! - `phase3/*/udp-progression.jsonl` (Task 27): no name at all, its RPCs carry integers only;
//! - `phase3/official/udp-loot.jsonl` (Task 30): no name at all: `OpenLootContainer`'s only text
//!   is its title, the empty text (not sent), and the other answers carry numbers and item
//!   records; `LootNotificationMultiCast`, which names the looter, is refused by `convert-loot`;
//! - `phase3/official/combat-sit.jsonl` (Task 29): no name at all: the c2s 0x18/0x02 sit request,
//!   its s2c 0x18 echo and the s2c 0x08/0x00 and 0x08/0x01 ticks carry ids and numbers only;
//! - `phase3/*/combat-*.jsonl` (`convert-combat`, final review C M-4): the name of each s2c 0x15
//!   record, which is either the killed monster's own (kept) or a player's (the fixed form);
//! - `phase3/official/combat-items.jsonl`, `phase3/existing/combat-d4d-items.jsonl` and
//!   `phase3/official/udp-rob-item.jsonl` (Phase 4 Task 22): no name at all: the item requests and
//!   answers (0x30, 0x29) and `UpdateInventoryNativeRobItemClinet` carry slots, item numbers,
//!   amounts and item records, whose layouts hold no text.
//!
//! `tests/golden/2026-12-04/http.jsonl` is a recorded exception (K156; G-P3-142): it is frozen,
//! its inputs are lost, and its `accountName` and `username` placeholder is an account name, not
//! a character name, written before K156 in the earlier per-position form; it is never
//! regenerated, so it is not read here (`docs/tools/ci.md`, the http fixture).
//!
//! `udp-packets.jsonl` and `udp-bunches.jsonl` hold their names at the positions of the prototype's
//! walk, which is not committed: the `full` test
//! `udp_convert::no_identity_decoded_by_the_walk_survives_in_the_udp_fixtures` checks the form
//! there. A failure names the fixture and counts only, never a text.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests"
)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use ro_bitstream::BitReader;
use ro_net_ue::rpc::read_field_header;
use ro_pcap::{
    holds_no_identity, is_name_placeholder, load_fixture, load_fixture_from, tcp_name_texts,
};
use ro_protocol::rep::{RepContext, ReplicatedClass};
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::udp::{self, DropBoxCRep};
use ro_protocol::ue::ObjectRef;
use ro_protocol::{DecodeError, EncodeError, FString};
use serde_json::Value;

/// A `RepContext` that takes every reference.
struct AnyRefs;

impl RepContext for AnyRefs {
    fn object_written(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), EncodeError> {
        Ok(())
    }
    fn object_read(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), DecodeError> {
        Ok(())
    }
}

/// The build of the committed fixtures.
const BUILD: &str = "2026-12-04";

fn phase3() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden/2026-12-04/phase3")
}

/// The names of one fixture: how many were read, how many distinct, how many are not in the fixed
/// form (texts with nothing to hide, such as an underscore, are kept by the sanitizer and pass).
struct Names {
    fixture: &'static str,
    read: usize,
    distinct: BTreeSet<Vec<u8>>,
    shaped: usize,
}

impl Names {
    fn new(fixture: &'static str) -> Self {
        Self {
            fixture,
            read: 0,
            distinct: BTreeSet::new(),
            shaped: 0,
        }
    }

    fn add(&mut self, text: &[u8]) {
        self.read += 1;
        if !holds_no_identity(text) && !is_name_placeholder(text) {
            self.shaped += 1;
        }
        self.distinct.insert(text.to_vec());
    }

    /// No name keeps a shape, and the fixture held names (vacuum guard).
    fn check(&self, at_least: usize) {
        // Counts only: a failure must not print a text.
        assert_eq!(
            self.shaped, 0,
            "{}: {} of {} names are not in the fixed form",
            self.fixture, self.shaped, self.read
        );
        assert!(
            self.distinct.len() >= at_least,
            "{}: {} distinct names read, at least {at_least} expected",
            self.fixture,
            self.distinct.len()
        );
    }
}

fn text_of(name: &FString) -> Vec<u8> {
    name.to_text().unwrap().into_bytes()
}

#[test]
fn the_tcp_frames_hold_their_names_in_the_fixed_form() {
    let fx = load_fixture(BUILD, "tcp-frames");
    let mut names = Names::new("tcp-frames");
    for r in &fx.records {
        let payload = hex::decode(r["payload_hex"].as_str().unwrap()).unwrap();
        for text in tcp_name_texts(r["dir"] == "c2s", &payload).unwrap() {
            names.add(&text);
        }
    }
    names.check(10);
}

#[test]
fn the_chat_payloads_hold_their_names_in_the_fixed_form() {
    let fx = load_fixture(BUILD, "sio-chat");
    let mut names = Names::new("sio-chat");
    for r in &fx.records {
        let payload: Value = serde_json::from_str(r["json"].as_str().unwrap()).unwrap();
        if let Some(name) = payload.get("PlayerName") {
            names.add(name.as_str().unwrap().as_bytes());
        }
    }
    names.check(2);
}

#[test]
fn the_loot_box_owners_are_in_the_fixed_form() {
    let fx = load_fixture_from(&phase3(), "official", "udp-opens").unwrap();
    let mut names = Names::new("udp-opens");
    for r in fx.records.iter().filter(|r| r["class"] == "DropBox_C") {
        let bits = usize::try_from(r["tape_bits"].as_u64().unwrap()).unwrap();
        let tape = hex::decode(r["tape_hex"].as_str().unwrap()).unwrap();
        let read = DropBoxCRep::read_props(&mut BitReader::new(&tape, bits), &mut AnyRefs).unwrap();
        if let Some(owner) = read.values.owner_id.value() {
            names.add(&text_of(owner));
        }
    }
    names.check(2);
}

#[test]
fn the_death_notices_hold_their_names_in_the_fixed_form() {
    let fx = load_fixture_from(&phase3(), "existing", "udp-death").unwrap();
    let mut names = Names::new("udp-death");
    for r in fx
        .records
        .iter()
        .filter(|r| r["rpc"] == "ClinetNativeDeatNotice")
    {
        let bits = usize::try_from(r["bits"].as_u64().unwrap()).unwrap();
        let bytes = hex::decode(r["hex"].as_str().unwrap()).unwrap();
        let mut reader = BitReader::new(&bytes, bits);
        read_field_header(&mut reader, &udp::MODULAR_PLAYER_CHARACTER_C).unwrap();
        let notice = pawn::ClinetNativeDeatNoticeParams::decode(&mut reader).unwrap();
        names.add(&text_of(notice.deat_player_name.as_ref().unwrap()));
        names.add(&text_of(notice.killer_actor.as_ref().unwrap()));
    }
    names.check(2);
}

/// The experience and level fields (Phase 3 Task 27, `ro-pcap convert-progression`) carry no name:
/// every record is one of the five RPCs whose parameters are integers only, and decodes to its last
/// bit, so there is no text to put in the fixed form.
#[test]
fn the_progression_fields_hold_no_name() {
    let mut read = 0;
    for fixture in ["official", "existing"] {
        let fx = load_fixture_from(&phase3(), fixture, "udp-progression").unwrap();
        for r in &fx.records {
            let bits = usize::try_from(r["bits"].as_u64().unwrap()).unwrap();
            let bytes = hex::decode(r["hex"].as_str().unwrap()).unwrap();
            let mut reader = BitReader::new(&bytes, bits);
            read_field_header(&mut reader, &udp::MODULAR_PLAYER_CHARACTER_C).unwrap();
            match r["rpc"].as_str().unwrap() {
                "UpdateExpClinet" => {
                    pawn::UpdateExpClinetParams::decode(&mut reader).unwrap();
                }
                "ChangeExpClinet" => {
                    pawn::ChangeExpClinetParams::decode(&mut reader).unwrap();
                }
                "ChangePlayerLvlMultiCast" => {
                    pawn::ChangePlayerLvlMultiCastParams::decode(&mut reader).unwrap();
                }
                "ChangePlayerLevelMulticast" => {
                    pawn::ChangePlayerLevelMulticastParams::decode(&mut reader).unwrap();
                }
                other => panic!("an unexpected progression record {other}"),
            }
            assert_eq!(reader.remaining(), 0);
            read += 1;
        }
    }
    // Vacuum guard: the 40 official fields and D6B's two.
    assert_eq!(read, 42);
}

/// The loot answers (Phase 3 Task 30, `ro-pcap convert-loot`) carry no name: every record is one of
/// the four RPCs whose parameters are numbers, item records and the empty title (an `FText` that is
/// not sent, P9-278), and decodes to its last bit, so there is no text to put in the fixed form.
#[test]
fn the_loot_answers_hold_no_name() {
    let fx = load_fixture_from(&phase3(), "official", "udp-loot").unwrap();
    let mut read = 0;
    for r in &fx.records {
        let bits = usize::try_from(r["bits"].as_u64().unwrap()).unwrap();
        let bytes = hex::decode(r["hex"].as_str().unwrap()).unwrap();
        let mut reader = BitReader::new(&bytes, bits);
        read_field_header(&mut reader, &udp::MODULAR_PLAYER_CHARACTER_C).unwrap();
        match r["rpc"].as_str().unwrap() {
            "OpenLootContainer" => {
                let open = pawn::OpenLootContainerParams::decode(&mut reader).unwrap();
                assert_eq!(open.name, None, "the title is not sent");
            }
            "DropItemSucces" => {
                pawn::DropItemSuccesParams::decode(&mut reader).unwrap();
            }
            "ClientReceiveLoot" => {
                pawn::ClientReceiveLootParams::decode(&mut reader).unwrap();
            }
            "ChangeGoldClinetSend" => {
                pawn::ChangeGoldClinetSendParams::decode(&mut reader).unwrap();
            }
            other => panic!("an unexpected loot record {other}"),
        }
        assert_eq!(reader.remaining(), 0);
        read += 1;
    }
    // Vacuum guard: the 82 fields of the official session (38 opens, 21 slots taken, 5 items
    // received, 18 gold pick-ups).
    assert_eq!(read, 82);
}

/// The official sit (Phase 3 Task 29, `convert-combat` with a sit manifest) carries no name: every
/// record is the sit request, its echo or an own HP or MP tick, whose layouts hold no text, and
/// each decodes to its whole length.
#[test]
fn the_sit_records_hold_no_name() {
    let fx = load_fixture_from(&phase3(), "official", "combat-sit").unwrap();
    let mut read = 0;
    for r in &fx.records {
        let bytes = hex::decode(r["payload_hex"].as_str().unwrap()).unwrap();
        let dir = if r["dir"] == "c2s" {
            ro_protocol::Dir::C2S
        } else {
            ro_protocol::Dir::S2C
        };
        match ro_protocol::decode_tcp(dir, &bytes).unwrap() {
            ro_protocol::TcpMessage::SitDownRequest(_)
            | ro_protocol::TcpMessage::ActorStateFlagBroadcast(_)
            | ro_protocol::TcpMessage::PartyMemberHpUpdate(_)
            | ro_protocol::TcpMessage::PartyMemberMpUpdate(_) => {}
            other => panic!("an unexpected sit record {other:?}"),
        }
        read += 1;
    }
    // Vacuum guard: the sit, its echo and five HP and five MP ticks.
    assert_eq!(read, 12);
}

/// The name of every s2c 0x15 record of the combat fixtures (`convert-combat`) is the killed
/// monster's own, which the kill's spawn entry carries as the same length-prefixed text, or the
/// fixed-form placeholder of a player's name (K156).
#[test]
fn the_combat_name_records_hold_monster_names_or_the_fixed_form() {
    let mut monsters = 0;
    let mut names = Names::new("combat");
    for (fixture, file) in [
        ("existing", "combat-d6b"),
        ("existing", "combat-s3"),
        ("existing", "combat-s3moves"),
        ("official", "combat-m1"),
    ] {
        let fx = load_fixture_from(&phase3(), fixture, file).unwrap();
        let spawn = |kill: &Value| -> Vec<Vec<u8>> {
            fx.records
                .iter()
                .filter(|r| r["role"] == "spawn" && r["kill"] == *kill)
                .map(|r| hex::decode(r["payload_hex"].as_str().unwrap()).unwrap())
                .collect()
        };
        for r in fx.records.iter().filter(|r| r["dir"] == "s2c") {
            let bytes = hex::decode(r["payload_hex"].as_str().unwrap()).unwrap();
            let name = match ro_protocol::decode_tcp(ro_protocol::Dir::S2C, &bytes).unwrap() {
                ro_protocol::TcpMessage::NameMessageHp1(m) => m.name,
                ro_protocol::TcpMessage::NameMessageHp2(m) => m.name,
                ro_protocol::TcpMessage::NameMessageMp(m) => m.name,
                _ => continue,
            };
            let text = name.as_bytes();
            let length = u16::try_from(text.len()).unwrap().to_le_bytes();
            let prefixed: Vec<u8> = length.iter().chain(text).copied().collect();
            let own = spawn(&r["kill"])
                .iter()
                .any(|entry| entry.windows(prefixed.len()).any(|w| w == prefixed));
            if own {
                monsters += 1;
            } else {
                // Not the monster's own: a player's name, which must be in the fixed form.
                names.add(text);
            }
        }
    }
    // Counts only: a failure must not print a text.
    assert_eq!(
        names.shaped, 0,
        "combat: {} of {} player names are not in the fixed form",
        names.shaped, names.read
    );
    // Vacuum guard: the 43 0x15 records of today's fixtures (D6B 3, S3 9, M1 31) all name their
    // monster.
    assert_eq!((monsters, names.read), (43, 0));
}

#[test]
fn a_shaped_name_is_caught() {
    // The guard's own check: placeholders of the class-keeping form the fixtures had before.
    let mut names = Names::new("synthetic");
    for text in ["Xvfzecl", "Taydwk22", "nxxxx12", "_"] {
        names.add(text.as_bytes());
    }
    assert_eq!((names.read, names.shaped), (4, 2));
}

/// The item records of Phase 4 Task 22 carry no name: every record is an item request or answer
/// (0x30, 0x29/0x00, 0x29/0x01, 0x29/0x03) or an `UpdateInventoryNativeRobItemClinet` field, whose
/// layouts hold no text, and each decodes to its whole length.
#[test]
fn the_item_records_hold_no_name() {
    let mut read = 0;
    for (dir, file) in [
        ("official", "combat-items"),
        ("existing", "combat-d4d-items"),
    ] {
        let fx = load_fixture_from(&phase3(), dir, file).unwrap();
        for r in &fx.records {
            let bytes = hex::decode(r["payload_hex"].as_str().unwrap()).unwrap();
            let dir = if r["dir"] == "c2s" {
                ro_protocol::Dir::C2S
            } else {
                ro_protocol::Dir::S2C
            };
            match ro_protocol::decode_tcp(dir, &bytes).unwrap() {
                ro_protocol::TcpMessage::ServerMoveInventoryStack(_)
                | ro_protocol::TcpMessage::InventoryMoveStackResult(_)
                | ro_protocol::TcpMessage::SendUnequipItem(_)
                | ro_protocol::TcpMessage::UnequipItemResult(_)
                | ro_protocol::TcpMessage::SendEquipItem(_)
                | ro_protocol::TcpMessage::EquipItemResult(_) => {}
                other => panic!("an unexpected item record {other:?}"),
            }
            read += 1;
        }
    }
    let fx = load_fixture_from(&phase3(), "official", "udp-rob-item").unwrap();
    for r in &fx.records {
        let n = usize::try_from(r["bits"].as_u64().unwrap()).unwrap();
        let bytes = hex::decode(r["hex"].as_str().unwrap()).unwrap();
        let mut reader = BitReader::new(&bytes, n);
        let header = read_field_header(&mut reader, &udp::MODULAR_PLAYER_CHARACTER_C).unwrap();
        assert_eq!(header.payload_bits, reader.remaining());
        pawn::UpdateInventoryNativeRobItemClinetParams::decode(&mut reader).unwrap();
        assert_eq!(reader.remaining(), 0);
        read += 1;
    }
    // Vacuum guard: 30 official and 12 D4-D item records, 77 decrements.
    assert_eq!(read, 119);
}

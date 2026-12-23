//! The Phase 3 classes against the captures (plan Phase 3 Task 17, golden): the initial property
//! tapes of the spawned NPCs (`BP_NPC_Base_C`) and the loot boxes (`DropBox_C`) of the official
//! session 2026-12-12, cut by `ro-pcap convert-opens` with the walker of Task 15a
//! (`tests/golden/2026-12-04/phase3/official/udp-opens.jsonl`; a box owner's name replaced in
//! place). Every tape reads with the generated codec to its last bit and writes back bit for bit;
//! every open's archetype export carries the class's checksum and its package is the class path's.
//!
//! The record counts per class are written first (R-TEST-3).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use ro_bitstream::{BitReader, BitWriter};
use ro_pcap::{assert_non_vacuous, load_fixture_from};
use ro_protocol::rep::{FieldMask, RepContext, ReplicatedClass};
use ro_protocol::tables::ClassInfo;
use ro_protocol::udp::{BpNpcBaseCRep, DropBoxCRep};
use ro_protocol::ue::ObjectRef;
use ro_protocol::{DecodeError, EncodeError};
use serde_json::Value;

/// The opens per class: the first 120 spawned NPCs and all 117 loot boxes of the capture.
const OPENS: [(&str, usize); 2] = [("BP_NPC_Base_C", 120), ("DropBox_C", 117)];

/// What every captured open of a spawned NPC carries (ro-pcap walk-zone of the same session).
const NPC_OPEN: [&str; 9] = [
    "RemoteRole",
    "Owner",
    "Role",
    "Instigator",
    "Controller",
    "bProxyIsCharacterMovementActive",
    "IRep",
    "MaxHp",
    "SpawnSSid",
];

/// What every captured open of a loot box carries, and nothing else.
const BOX_OPEN: [&str; 5] = ["RemoteRole", "Role", "Instigator", "OwnerID", "OwnerParty"];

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

fn bits_of(bytes: &[u8], n: usize) -> Vec<bool> {
    let mut r = BitReader::new(bytes, n);
    (0..n).map(|_| r.read_bit().unwrap()).collect()
}

/// Reads a captured tape with `T`'s codec, checks that it writes back bit for bit, and returns the
/// names of the fields it carried.
fn read_and_write_back<T: ReplicatedClass>(record: &Value) -> BTreeSet<&'static str> {
    let source = record["source_ref"].as_str().unwrap();
    let n = usize::try_from(record["tape_bits"].as_u64().unwrap()).unwrap();
    let bytes = hex::decode(record["tape_hex"].as_str().unwrap()).unwrap();
    let mut r = BitReader::new(&bytes, n);
    let tape = T::read_props(&mut r, &mut AnyRefs).unwrap_or_else(|e| panic!("{source}: {e}"));
    assert_eq!(r.remaining(), 0, "{source}: bits left after the tape");
    let mut w = BitWriter::new();
    tape.values
        .write_props(&mut w, &tape.received, &mut AnyRefs)
        .unwrap();
    let m = w.num_bits();
    assert_eq!(
        bits_of(&w.finish(false), m),
        bits_of(&bytes, n),
        "{source}: the tape does not write back"
    );
    received_names(T::CLASS, &tape.received)
}

fn received_names(class: &ClassInfo, mask: &FieldMask) -> BTreeSet<&'static str> {
    mask.iter().map(|i| class.fields[i].name).collect()
}

#[test]
fn the_captured_opens_of_the_spawned_npcs_and_the_loot_boxes_read_and_write_back() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden/2026-12-04/phase3");
    let fx = load_fixture_from(&root, "official", "udp-opens").unwrap();
    let mut per_class: BTreeMap<&str, usize> = BTreeMap::new();
    let mut npc_velocity = 0usize;
    for record in &fx.records {
        let class = match record["class"].as_str().unwrap() {
            "BP_NPC_Base_C" => BpNpcBaseCRep::CLASS,
            "DropBox_C" => DropBoxCRep::CLASS,
            other => panic!("class {other}"),
        };
        *per_class.entry(class.name).or_default() += 1;
        let source = record["source_ref"].as_str().unwrap();
        // The archetype export carries the build layer's checksum; its package is the class's.
        assert_eq!(
            record["archetype_checksum"].as_u64(),
            class.checksum.map(u64::from),
            "{source}"
        );
        let package = record["package"].as_str().unwrap();
        assert_eq!(format!("{package}.{}", class.name), class.path, "{source}");
        let spawn = &record["spawn"];
        assert_eq!(
            spawn["location"], true,
            "{source}: a dynamic open has a location"
        );
        assert_eq!(spawn["rotation"], true, "{source}");
        assert_eq!(spawn["scale"], false, "{source}: the scale is one");
        let fields = if class.name == "BP_NPC_Base_C" {
            let fields = read_and_write_back::<BpNpcBaseCRep>(record);
            for name in NPC_OPEN {
                assert!(fields.contains(name), "{source}: no {name}");
            }
            // Monsters move by TCP 0x02/0x02: no ReplicatedMovement; no mana (owner only).
            for name in ["ReplicatedMovement", "mana", "MaxMana"] {
                assert!(!fields.contains(name), "{source}: {name}");
            }
            if spawn["velocity"] == true {
                npc_velocity += 1;
            }
            fields
        } else {
            let fields = read_and_write_back::<DropBoxCRep>(record);
            assert_eq!(fields, BTreeSet::from(BOX_OPEN), "{source}");
            assert_eq!(spawn["velocity"], false, "{source}: a box does not move");
            fields
        };
        assert!(!fields.is_empty());
    }
    let expected: BTreeMap<&str, usize> = OPENS.into_iter().collect();
    assert_eq!(per_class, expected);
    // A walking monster is opened with its velocity, a standing one without (54 of 120).
    assert_eq!(npc_velocity, 54);
    let compared: usize = per_class.values().sum();
    assert_non_vacuous(compared, &fx);
}

/// The loot answers per RPC of the official session 2026-12-12 (`ro-pcap convert-loot`, Phase 3
/// Task 30): 38 box contents, 21 taken slots, 18 gold pick-ups and 5 received items (3 loot items
/// and the 2 purchases the shop delivers with the same record).
const LOOT: [(&str, usize); 4] = [
    ("ChangeGoldClinetSend", 18),
    ("ClientReceiveLoot", 5),
    ("DropItemSucces", 21),
    ("OpenLootContainer", 38),
];

/// Reads one captured loot field: its parameters (the field's last `param_bits` bits) read with the
/// generated codec to the last bit, and the raw writer gives the captured bits back.
fn loot_params<T>(
    record: &Value,
    decode: impl Fn(&mut BitReader<'_>) -> Result<T, DecodeError>,
    encode: impl Fn(&T, &mut BitWriter) -> Result<(), EncodeError>,
) -> T {
    let source = record["source_ref"].as_str().unwrap();
    let n = usize::try_from(record["bits"].as_u64().unwrap()).unwrap();
    let bytes = hex::decode(record["hex"].as_str().unwrap()).unwrap();
    // The parameters are the field's last bits, after its header (FieldNetIndex, packed size).
    let param_bits = usize::try_from(record["param_bits"].as_u64().unwrap()).unwrap();
    let start = n - param_bits;
    let mut r = BitReader::new(&bytes, n);
    for _ in 0..start {
        r.read_bit().unwrap();
    }
    let value = decode(&mut r).unwrap_or_else(|e| panic!("{source}: {e}"));
    assert_eq!(r.remaining(), 0, "{source}: bits left");
    let mut w = BitWriter::new();
    encode(&value, &mut w).unwrap();
    let m = w.num_bits();
    assert_eq!(m, param_bits, "{source}");
    assert_eq!(
        bits_of(&w.finish(false), m),
        bits_of(&bytes, n)[start..].to_vec(),
        "{source}: written back"
    );
    value
}

#[test]
fn the_captured_loot_answers_read_and_write_back() {
    use ro_protocol::rpcs::modular_player_character_c as pawn;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden/2026-12-04/phase3");
    let fx = load_fixture_from(&root, "official", "udp-loot").unwrap();
    let mut per_rpc: BTreeMap<String, usize> = BTreeMap::new();
    let (mut offered, mut emptied, mut picked) = (0usize, 0usize, 0usize);
    for record in &fx.records {
        let source = record["source_ref"].as_str().unwrap();
        let rpc = record["rpc"].as_str().unwrap();
        *per_rpc.entry(rpc.to_owned()).or_default() += 1;
        match rpc {
            "OpenLootContainer" => {
                let open = loot_params(
                    record,
                    pawn::OpenLootContainerParams::decode,
                    pawn::OpenLootContainerParams::encode,
                );
                // The title is never sent (the empty text, G-P3-35); a box is never special.
                assert!(open.name.is_none(), "{source}");
                assert!(!open.is_special, "{source}");
                assert!(open.location.is_some(), "{source}");
                for entry in open.items_array.unwrap_or_default() {
                    if entry.item_num == 0 {
                        // A taken entry stays in the list as an empty slot.
                        assert_eq!((entry.amount, entry.slot_number), (0, 0), "{source}");
                        emptied += 1;
                    } else {
                        // An entry to take: no slot, no serial, no flag.
                        assert_eq!(entry.slot_number, -1, "{source}");
                        assert_eq!((entry.serial_num, entry.b_flag), (0, 0), "{source}");
                        assert!(entry.amount > 0, "{source}");
                        offered += 1;
                    }
                }
            }
            "DropItemSucces" => {
                let taken = loot_params(
                    record,
                    pawn::DropItemSuccesParams::decode,
                    pawn::DropItemSuccesParams::encode,
                );
                assert!(taken.slot.unwrap_or(0) >= 0, "{source}");
            }
            "ClientReceiveLoot" => {
                let got = loot_params(
                    record,
                    pawn::ClientReceiveLootParams::decode,
                    pawn::ClientReceiveLootParams::encode,
                );
                assert!(got.new_item.is_some_and(|i| i.slot_number >= 0), "{source}");
                if got.picket {
                    picked += 1;
                }
            }
            "ChangeGoldClinetSend" => {
                let gold = loot_params(
                    record,
                    pawn::ChangeGoldClinetSendParams::decode,
                    pawn::ChangeGoldClinetSendParams::encode,
                );
                assert_eq!(gold.type_value, Some(3), "{source}");
            }
            other => panic!("rpc {other}"),
        }
    }
    let expected: BTreeMap<String, usize> =
        LOOT.into_iter().map(|(k, v)| (k.to_owned(), v)).collect();
    assert_eq!(per_rpc, expected);
    // 22 entries offered (gold and items, re-opens included), 14 shown again as taken; the three
    // looted items carry Picket true, the two purchases false.
    assert_eq!((offered, emptied, picked), (22, 14, 3));
    assert_non_vacuous(fx.records.len(), &fx);
}

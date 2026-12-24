//! Recorded calls of client build 2026-12-17 (`tests/golden/2026-12-17/udp-params.jsonl`, decision
//! K238 (3)): the parameter layouts did not change with the build, so the generated readers take
//! every payload to its last bit and write it back bit for bit, whichever build they were generated
//! for. The field indexes of the build are checked where the catalog layer is:
//! `ro-codegen::build_layers`.
//!
//! The record counts per call are written first (R-TEST-3).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests"
)]

use std::collections::BTreeMap;
use std::path::Path;

use ro_bitstream::{BitReader, BitWriter};
use ro_pcap::{assert_non_vacuous, load_fixture_from};
use ro_protocol::bits::BitCodec;
use ro_protocol::rep::{RepContext, Rpc};
use ro_protocol::rpcs::{RPCS, modular_player_character_c as pawn};
use ro_protocol::tables::RpcInfo;
use ro_protocol::ue::{ObjectRef, SoftObjectPath, SourceText};
use ro_protocol::{DecodeError, EncodeError, FString};

const CALLS: [(&str, usize); 13] = [
    ("AcceptQuest", 5),
    ("AddInfoLogWindow", 4),
    ("ChangePlayerLvlClinet", 12),
    ("ClinetCoplateAcceptQuest", 5),
    ("ClinetNewAcceptQuest", 5),
    ("DestroyInventoryStack", 5),
    ("DestroyInventoryStackClinet", 5),
    ("LootItem", 5),
    ("OpenLootContainer", 5),
    ("SendClinetUpdateQuestTask", 5),
    ("ServerBagProcess", 5),
    ("Server_TeleportQuestSlot", 5),
    ("TurnInQuest", 5),
];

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

fn pawn_row(name: &str) -> &'static RpcInfo {
    let mut rows = RPCS.iter().filter(|r| r.name == name);
    rows.find(|r| r.class == "ModularPlayerCharacter_C")
        .unwrap()
}

fn roundtrip<T: Rpc>(bytes: &[u8], n: usize, source: &str) -> &'static str {
    let mut r = BitReader::new(bytes, n);
    let call = T::read_params(&mut r, &mut AnyRefs).unwrap_or_else(|e| panic!("{source}: {e}"));
    assert_eq!(r.remaining(), 0, "{source}: bits left over");
    let mut w = BitWriter::new();
    call.write_params(&mut w, &mut AnyRefs).unwrap();
    let written = w.num_bits();
    assert_eq!(
        bits_of(&w.finish(false), written),
        bits_of(bytes, n),
        "{source}: the call does not write back"
    );
    T::INFO.name
}

// covers: rpc:ModularPlayerCharacter_C.AcceptQuest rpc:ModularPlayerCharacter_C.ChangePlayerLvlClinet
// covers: rpc:ModularPlayerCharacter_C.ClinetCoplateAcceptQuest rpc:ModularPlayerCharacter_C.ClinetNewAcceptQuest
// covers: rpc:ModularPlayerCharacter_C.DestroyInventoryStack rpc:ModularPlayerCharacter_C.DestroyInventoryStackClinet
// covers: rpc:ModularPlayerCharacter_C.LootItem rpc:ModularPlayerCharacter_C.OpenLootContainer
// covers: rpc:ModularPlayerCharacter_C.SendClinetUpdateQuestTask rpc:ModularPlayerCharacter_C.ServerBagProcess
// covers: rpc:ModularPlayerCharacter_C.Server_TeleportQuestSlot rpc:ModularPlayerCharacter_C.TurnInQuest
#[test]
fn the_recorded_calls_of_the_new_build_read_and_write_back() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden");
    let fx = load_fixture_from(&root, "2026-12-17", "udp-params").unwrap();
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for record in &fx.records {
        let source = record["source_ref"].as_str().unwrap();
        let n = usize::try_from(record["param_bits"].as_u64().unwrap()).unwrap();
        let bytes = hex::decode(record["param_hex"].as_str().unwrap()).unwrap();
        let name = record["rpc"].as_str().unwrap();
        let read: fn(&[u8], usize, &str) -> &'static str = match name {
            "AcceptQuest" => roundtrip::<pawn::AcceptQuestParams>,
            // Its text parameter has no codec yet. When it gets one, this fails: add the reader here.
            "AddInfoLogWindow" => |_: &[u8], _: usize, source: &str| {
                let row = pawn_row("AddInfoLogWindow");
                assert!(!row.has_codec, "{source}: read it");
                row.name
            },
            "ChangePlayerLvlClinet" => roundtrip::<pawn::ChangePlayerLvlClinetParams>,
            "ClinetCoplateAcceptQuest" => roundtrip::<pawn::ClinetCoplateAcceptQuestParams>,
            "ClinetNewAcceptQuest" => roundtrip::<pawn::ClinetNewAcceptQuestParams>,
            "DestroyInventoryStack" => roundtrip::<pawn::DestroyInventoryStackParams>,
            "DestroyInventoryStackClinet" => roundtrip::<pawn::DestroyInventoryStackClinetParams>,
            "LootItem" => roundtrip::<pawn::LootItemParams>,
            "OpenLootContainer" => roundtrip::<pawn::OpenLootContainerParams>,
            "SendClinetUpdateQuestTask" => roundtrip::<pawn::SendClinetUpdateQuestTaskParams>,
            "ServerBagProcess" => roundtrip::<pawn::ServerBagProcessParams>,
            "Server_TeleportQuestSlot" => roundtrip::<pawn::ServerTeleportQuestSlotParams>,
            "TurnInQuest" => roundtrip::<pawn::TurnInQuestParams>,
            other => panic!("{source}: call {other}"),
        };
        assert_eq!(read(&bytes, n, source), name, "{source}");
        *counts.entry(name).or_default() += 1;
    }
    assert_eq!(counts, CALLS.into_iter().collect());
    assert_non_vacuous(counts.values().sum(), &fx);
}

/// Reads a value to its last bit and writes it back bit for bit.
fn value_roundtrip<T: BitCodec>(bytes: &[u8], n: usize, source: &str) -> T {
    let mut r = BitReader::new(bytes, n);
    let value = T::read(&mut r, "value").unwrap_or_else(|e| panic!("{source}: {e}"));
    assert_eq!(r.remaining(), 0, "{source}: bits left over");
    let mut w = BitWriter::new();
    value.write(&mut w, "value").unwrap();
    let written = w.num_bits();
    assert_eq!(
        bits_of(&w.finish(false), written),
        bits_of(bytes, n),
        "{source}: the value does not write back"
    );
    value
}

/// The two wire types the town NPCs of the new build brought: a class by its path and a source text.
#[test]
fn the_recorded_npc_windows_and_texts_read_and_write_back() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden");
    let fx = load_fixture_from(&root, "2026-12-17", "npc-values").unwrap();
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for record in &fx.records {
        let source = record["source_ref"].as_str().unwrap();
        let n = usize::try_from(record["value_bits"].as_u64().unwrap()).unwrap();
        let bytes = hex::decode(record["value_hex"].as_str().unwrap()).unwrap();
        let expected = &record["value"];
        let field = record["field"].as_str().unwrap();
        match field {
            "NpcWidget" => {
                let read: SoftObjectPath = value_roundtrip(&bytes, n, source);
                assert_eq!(read.0, FString::new(expected.as_str().unwrap()), "{source}");
            }
            "NpcDescriptionMsg" => {
                let read: SourceText = value_roundtrip(&bytes, n, source);
                let part = |key: &str| FString::new(expected[key].as_str().unwrap());
                assert_eq!(u64::from(read.flags), expected["flags"].as_u64().unwrap());
                // Empty, but sent with its terminator.
                assert_eq!(expected["namespace"], "", "{source}");
                assert_eq!(read.namespace.ansi_units(), Some(&[0][..]), "{source}");
                assert_eq!(read.key, part("key"), "{source}");
                assert_eq!(read.source, part("source"), "{source}");
            }
            other => panic!("{source}: field {other}"),
        }
        *counts.entry(field).or_default() += 1;
    }
    assert_eq!(
        counts,
        BTreeMap::from([("NpcDescriptionMsg", 46), ("NpcWidget", 24)])
    );
    assert_non_vacuous(counts.values().sum(), &fx);
}

/// The forms nobody has seen are refused, not guessed.
#[test]
fn other_forms_of_a_soft_pointer_and_of_a_text_are_refused() {
    let mut w = BitWriter::new();
    w.write_bit(false);
    w.write_int_packed(6);
    let (n, bytes) = (w.num_bits(), w.finish(false));
    let read = SoftObjectPath::read(&mut BitReader::new(&bytes, n), "window");
    assert!(
        matches!(read, Err(DecodeError::Unsupported { .. })),
        "{read:?}"
    );
    // Flags 0, history type 255 (`None`), no string.
    let bytes = [0, 0, 0, 0, 0xff, 0, 0, 0, 0];
    let read = SourceText::read(&mut BitReader::new(&bytes, 72), "text");
    assert!(
        matches!(read, Err(DecodeError::Unsupported { .. })),
        "{read:?}"
    );
}

//! Records of the official recordings that no other golden holds (plan Phase 8 Task 28a, golden;
//! G-P3-33, G-P3-48): `tests/golden/2026-12-04/phase8/`, cut by `tools/drop-tables/cut_goldens.py`
//! with every actor, character, user and party id replaced by a made-up number.
//!
//! - `tcp-rows`: each payload decodes as the record it was cut as and encodes back byte for byte.
//! - `npc-updates`: each property update of a spawned monster (a hit, a regeneration tick, the
//!   death, the corpse's end, the respawn) reads to its last bit and writes back bit for bit, and
//!   carries `hp`, `bHidden` or both, nothing else.
//!
//! The record counts are written first (R-TEST-3).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests"
)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ro_bitstream::{BitReader, BitWriter};
use ro_pcap::{assert_non_vacuous, load_fixture_from};
use ro_protocol::rep::{RepContext, Replicated, ReplicatedClass};
use ro_protocol::udp::BpNpcBaseCRep;
use ro_protocol::ue::ObjectRef;
use ro_protocol::{DecodeError, Dir, EncodeError, decode_tcp, matrix};

/// The zone TCP records of `tcp-rows`, by the last segment of the record id.
const TCP_ROWS: [(&str, usize); 14] = [
    ("actor_state_flag_00", 10),
    ("ai_play_montage", 5),
    ("buff_cancel_request", 5),
    ("event_score_update", 5),
    ("magic_attack_arrow_apply", 5),
    ("magic_type3_time_damage_self", 5),
    ("party_invite", 2),
    ("party_member_remove_skill", 1),
    ("party_membership_set", 5),
    ("party_seeking_set", 3),
    ("send_remove_skill_lock", 6),
    ("skill_lock_removed_broadcast", 10),
    ("stand_up_request", 1),
    ("town_teleport_reject", 6),
];

/// The property updates of `npc-updates`, by the fields they carry.
const NPC_UPDATES: [(&str, usize); 3] = [("bHidden", 12), ("bHidden+hp", 12), ("hp", 24)];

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

fn golden_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden/2026-12-04")
}

fn bits_of(bytes: &[u8], n: usize) -> Vec<bool> {
    let mut r = BitReader::new(bytes, n);
    (0..n).map(|_| r.read_bit().unwrap()).collect()
}

fn expected(counts: &[(&'static str, usize)]) -> BTreeMap<String, usize> {
    counts.iter().map(|(k, n)| ((*k).to_owned(), *n)).collect()
}

#[test]
fn the_recorded_tcp_rows_decode_as_themselves_and_roundtrip() {
    let fx = load_fixture_from(&golden_root(), "phase8", "tcp-rows").unwrap();
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for r in &fx.records {
        let source = r["source_ref"].as_str().unwrap();
        let dir = match r["dir"].as_str().unwrap() {
            "c2s" => Dir::C2S,
            "s2c" => Dir::S2C,
            other => panic!("direction {other}"),
        };
        let bytes = hex::decode(r["payload_hex"].as_str().unwrap()).unwrap();
        let message = decode_tcp(dir, &bytes).unwrap_or_else(|e| panic!("{source}: {e}"));
        let id = matrix::tcp_record(&message).unwrap().id;
        let name = id.rsplit(':').next().unwrap();
        assert_eq!(name, r["record"].as_str().unwrap(), "{source}");
        let mut back = Vec::new();
        message.encode(&mut back).unwrap();
        assert_eq!(back, bytes, "{source}: {id}");
        *counts.entry(name.to_owned()).or_default() += 1;
    }
    assert_eq!(counts, expected(&TCP_ROWS));
    assert_non_vacuous(counts.values().sum(), &fx);
}

#[test]
fn the_recorded_updates_of_the_monsters_read_and_write_back() {
    let fx = load_fixture_from(&golden_root(), "phase8", "npc-updates").unwrap();
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for r in &fx.records {
        let source = r["source_ref"].as_str().unwrap();
        let n = usize::try_from(r["tape_bits"].as_u64().unwrap()).unwrap();
        let bytes = hex::decode(r["tape_hex"].as_str().unwrap()).unwrap();
        let mut reader = BitReader::new(&bytes, n);
        let tape = BpNpcBaseCRep::read_props(&mut reader, &mut AnyRefs)
            .unwrap_or_else(|e| panic!("{source}: {e}"));
        assert_eq!(reader.remaining(), 0, "{source}: bits left after the tape");
        let mut w = BitWriter::new();
        tape.values
            .write_props(&mut w, &tape.received, &mut AnyRefs)
            .unwrap();
        let written = w.num_bits();
        assert_eq!(
            bits_of(&w.finish(false), written),
            bits_of(&bytes, n),
            "{source}: the tape does not write back"
        );
        let mut fields: Vec<&str> = tape
            .received
            .iter()
            .map(|i| BpNpcBaseCRep::CLASS.fields[i].name)
            .collect();
        fields.sort_unstable();
        *counts.entry(fields.join("+")).or_default() += 1;
    }
    assert_eq!(counts, expected(&NPC_UPDATES));
    assert_non_vacuous(counts.values().sum(), &fx);
}

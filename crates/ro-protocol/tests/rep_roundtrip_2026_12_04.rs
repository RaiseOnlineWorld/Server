//! The open tapes the prototype decoded from the captures of client build 2026-12-04, round-tripped by
//! the generated replicated classes (`ro_protocol::udp::<Class>Rep`) of that build (P9-538). The served
//! build 17.0.1 changed the layout of `ModularPlayerCharacter_C` ("property handle 92 is not valid
//! here", handle 28 too), so the binary is in the `build-2026-12-04` category, whose scope generates
//! that build's code first (`docs/tools/ci.md`).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests"
)]

use ro_bitstream::{BitReader, BitWriter};
use ro_protocol::rep::{RepContext, ReplicatedClass};
use ro_protocol::udp::{MerchantProxyLiteCRep, ModularPlayerCharacterCRep, SocialGameStateCRep};
use ro_protocol::ue::ObjectRef;
use ro_protocol::{DecodeError, EncodeError};

/// Records the object references the codecs pass to the package map.
#[derive(Debug, Default)]
struct Ctx {
    written: Vec<u64>,
    read: Vec<u64>,
}

impl RepContext for Ctx {
    fn object_written(
        &mut self,
        object: &ObjectRef,
        _field: &'static str,
    ) -> Result<(), EncodeError> {
        self.written.push(object.net_guid);
        Ok(())
    }
    fn object_read(&mut self, object: &ObjectRef, _field: &'static str) -> Result<(), DecodeError> {
        self.read.push(object.net_guid);
        Ok(())
    }
}

/// One decoded tape of the prototype: read, re-encode with the received fields, compare bits.
fn roundtrip_captured<T: ReplicatedClass>(bytes: &[u8], tape_bits: usize) -> Result<(), String> {
    let mut r = BitReader::new(bytes, tape_bits);
    let decoded = T::read_props(&mut r, &mut Ctx::default()).map_err(|e| e.to_string())?;
    if r.position() != tape_bits {
        return Err(format!("read {} of {tape_bits} bits", r.position()));
    }
    let mut w = BitWriter::new();
    decoded
        .values
        .write_props(&mut w, &decoded.received, &mut Ctx::default())
        .map_err(|e| e.to_string())?;
    if w.num_bits() != tape_bits {
        return Err(format!("wrote {} bits for {tape_bits}", w.num_bits()));
    }
    let mut original = BitReader::new(bytes, tape_bits);
    let written = w.finish(false);
    let mut again = BitReader::new(&written, tape_bits);
    for bit in 0..tape_bits {
        if original.read_bit().ok() != again.read_bit().ok() {
            return Err(format!("bit {bit} differs"));
        }
    }
    Ok(())
}

/// Round-trips one captured tape of a class by its client class name.
fn roundtrip_class(class: &str, bytes: &[u8], tape_bits: usize) -> Result<(), String> {
    use ro_protocol::udp::{
        ChatAreaBaseCRep, ChatAreaMaradonCRep, MmoPlayerControllerCRep, MmoPlayerStateCRep,
        NpcCRep, WorldSettingsRep,
    };
    match class {
        "ChatArea_Base_C" => roundtrip_captured::<ChatAreaBaseCRep>(bytes, tape_bits),
        "ChatAreaMaradon_C" => roundtrip_captured::<ChatAreaMaradonCRep>(bytes, tape_bits),
        "MMOPlayerController_C" => roundtrip_captured::<MmoPlayerControllerCRep>(bytes, tape_bits),
        "MMOPlayerState_C" => roundtrip_captured::<MmoPlayerStateCRep>(bytes, tape_bits),
        "MerchantProxyLite_C" => roundtrip_captured::<MerchantProxyLiteCRep>(bytes, tape_bits),
        "ModularPlayerCharacter_C" => {
            roundtrip_captured::<ModularPlayerCharacterCRep>(bytes, tape_bits)
        }
        "NPC_C" => roundtrip_captured::<NpcCRep>(bytes, tape_bits),
        "SocialGameState_C" => roundtrip_captured::<SocialGameStateCRep>(bytes, tape_bits),
        "WorldSettings" => roundtrip_captured::<WorldSettingsRep>(bytes, tape_bits),
        other => Err(format!("no Rep type for class {other}")),
    }
}

/// Round-trips every record of a prototype walk file whose `ok` is not false; `bits_key` names the
/// field with the tape length. Returns the classes compared, one entry per record.
fn roundtrip_walk(
    path: &std::path::Path,
    bits_key: &str,
    failures: &mut Vec<String>,
) -> Vec<String> {
    let text = std::fs::read_to_string(path).unwrap();
    let mut compared = Vec::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let record: serde_json::Value = serde_json::from_str(line).unwrap();
        if record["ok"] == serde_json::Value::Bool(false) {
            continue;
        }
        let class = record["className"].as_str().unwrap();
        let bytes = hex::decode(record["payloadHex"].as_str().unwrap()).unwrap();
        let tape_bits = usize::try_from(record[bits_key].as_u64().unwrap()).unwrap();
        match roundtrip_class(class, &bytes, tape_bits) {
            Ok(()) => compared.push(class.to_owned()),
            Err(e) => failures.push(format!(
                "{} frame {} {class}: {e}",
                path.display(),
                record["frame"]
            )),
        }
    }
    compared
}

/// The property tapes of the capture as the prototype decoded them: every one decodes with the
/// generated reader and re-encodes to the same bits. Reads the prototype's files at run time; no
/// bytes are copied. `pcap-tape-walk.jsonl` has 114 tapes (100 opens and 14 updates of 7 classes;
/// `ChatAreaMaradon_C` is walked there as `ChatArea_Base_C`); `pcap-actor-opens-walk.jsonl` has the
/// 695 open payloads of all 8 Phase 1 classes (629 `MerchantProxyLite_C`, 52
/// `ModularPlayerCharacter_C`, 9 `NPC_C`, one of each other class). No captured tape carries
/// `ReplicatedMovement` or root motion; those are covered by the round trips above.
#[test]
#[ignore = "full data: reads data/pcap-tape-walk.jsonl and pcap-actor-opens-walk.jsonl of RO_LEGACY_ROOT (default C:/riseonlinepoc)"]
fn captured_open_tapes_roundtrip_bit_exact() {
    // The prototype checkout (read-only, K2): `RO_LEGACY_ROOT`, by default `C:/riseonlinepoc`
    // (G-P8-04). Missing fails (R-TEST-2).
    let data = std::env::var_os("RO_LEGACY_ROOT")
        .filter(|v| !v.is_empty())
        .map_or_else(
            || std::path::PathBuf::from("C:/riseonlinepoc"),
            std::path::PathBuf::from,
        )
        .join("data");
    let mut failures = Vec::new();
    let tapes = roundtrip_walk(
        &data.join("pcap-tape-walk.jsonl"),
        "tapeEndBit",
        &mut failures,
    );
    let opens = roundtrip_walk(
        &data.join("pcap-actor-opens-walk.jsonl"),
        "numPayloadBits",
        &mut failures,
    );
    assert!(failures.is_empty(), "{failures:#?}");
    // Vacuum guards: the record counts of both files and every Phase 1 class.
    assert!(tapes.len() >= 114, "vacuum: only {} tapes", tapes.len());
    assert!(opens.len() >= 695, "vacuum: only {} opens", opens.len());
    for class in [
        "ChatAreaMaradon_C",
        "MMOPlayerController_C",
        "MMOPlayerState_C",
        "MerchantProxyLite_C",
        "ModularPlayerCharacter_C",
        "NPC_C",
        "SocialGameState_C",
        "WorldSettings",
    ] {
        assert!(
            opens.iter().any(|c| c == class),
            "vacuum: no captured open of {class}"
        );
    }
}

//! Golden test of the zone change answer `MMOPlayerState_C.TeleportUserSucces` (plan Phase 2 Task
//! 34 step 3; `docs/phase-2/blockers.md` R-05 #3) against the two changes of official session 2,
//! `tests/golden/2026-12-04/udp-teleport.jsonl` (`ro-pcap convert-teleport`): Dorion 1 to Dorion 2
//! (the channel change, frame 5314) and Dorion 2 to Lunaskar Kingdom 1 (the zone change, frame
//! 7990). Each record is the captured RPC field, field header and parameters, with the members
//! that carry a secret or an identity replaced in place by placeholders of the same length
//! (`TeleportGuid`, `PlayerID`, `PlayerSesIdx`, `ZoneAdress`); every other bit is as captured.
//!
//! Our writer (`write_rpc`: the field header from the class net cache and `Rpc::write_params`, the
//! engine's send rules), fed the captured values and those placeholders, writes each field bit for
//! bit, and the field reads back as the same values with nothing left. The values are constructed
//! here, never read from the fixture (R-PROTO-9); the comparison is exact (R-TEST-4).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests"
)]

use ro_bitstream::{BitReader, BitWriter};
use ro_net_ue::rpc::{class_info, read_field_header, write_rpc};
use ro_pcap::{assert_non_vacuous, load_fixture};
use ro_protocol::rep::{RepContext, Rpc};
use ro_protocol::rpcs::mmo_player_state_c::TeleportUserSuccesParams;
use ro_protocol::structs::BeaconTeleportUser;
use ro_protocol::ue::ObjectRef;
use ro_protocol::{DecodeError, EncodeError, FString};

/// The parameters reference no object.
struct NoRefs;

impl RepContext for NoRefs {
    fn object_written(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), EncodeError> {
        Ok(())
    }
    fn object_read(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), DecodeError> {
        Ok(())
    }
}

/// One captured change: its frame and the values of its answer. The secret and identity members
/// hold the fixture's placeholders (`ro-pcap convert-teleport`).
struct Change {
    frame: &'static str,
    /// `TeleportGuid` placeholder (the captured token has 35 characters).
    guid: &'static str,
    /// `PlayerSesIdx` placeholder.
    session: i32,
    /// Destination zone number and UDP port (byte-exact in the capture: R-05 #3).
    zone: i32,
    /// `ZoneAdress` placeholder (the destination server's address has 12 characters).
    address: &'static str,
    /// `ZoneNamePacket`: the destination level package.
    level: &'static str,
}

/// `PlayerID` placeholder: the same character in both changes.
const PLAYER_ID: i32 = 100_001;

/// `ZoneKanalID`: 1 in both changes (R-05 #3, observed; not the destination channel).
const ZONE_KANAL_ID: i32 = 1;

const CHANGES: [Change; 2] = [
    Change {
        frame: "#5314",
        guid: "teleport-guid-placeholder-000000001",
        session: 1,
        zone: 7001,
        address: "203.0.113.11",
        level: "L_Dorion",
    },
    Change {
        frame: "#7990",
        guid: "teleport-guid-placeholder-000000002",
        session: 2,
        zone: 2000,
        address: "203.0.113.12",
        level: "L_LunaskarKingdom",
    },
];

fn params(change: &Change) -> TeleportUserSuccesParams {
    TeleportUserSuccesParams {
        teleport_info: Some(BeaconTeleportUser {
            teleport_error: FString::default(),
            teleport_guid: FString::new(change.guid),
            player_id: PLAYER_ID,
            player_ses_idx: change.session,
            zone_id: change.zone,
            zone_port: change.zone,
            zone_adress: FString::new(change.address),
            zone_kanal_id: ZONE_KANAL_ID,
        }),
        zone_name_packet: Some(FString::new(change.level)),
    }
}

/// Our field for `p` and its bit count.
fn ours(p: &TeleportUserSuccesParams) -> (Vec<u8>, usize) {
    let class = class_info(TeleportUserSuccesParams::CLASS).unwrap();
    let mut w = BitWriter::new();
    write_rpc(p, class, &mut NoRefs, &mut w).unwrap();
    let bits = w.num_bits();
    (w.finish(false), bits)
}

fn int(record: &serde_json::Value, name: &str) -> usize {
    usize::try_from(record[name].as_u64().unwrap()).unwrap()
}

// covers: rpc:MMOPlayerState_C.TeleportUserSucces
#[test]
fn our_teleport_answers_are_the_captured_fields_bit_for_bit() {
    let fx = load_fixture("2026-12-04", "udp-teleport");
    let class = class_info(TeleportUserSuccesParams::CLASS).unwrap();
    let mut matched = Vec::new();
    for record in &fx.records {
        let at = record["source_ref"].as_str().unwrap();
        assert_eq!(record["dir"], "s2c", "{at}");
        assert_eq!(record["class"], TeleportUserSuccesParams::CLASS, "{at}");
        assert_eq!(record["rpc"], TeleportUserSuccesParams::NAME, "{at}");
        let change = CHANGES
            .iter()
            .find(|c| at.ends_with(c.frame))
            .unwrap_or_else(|| panic!("{at}: not a change this test knows"));
        let bytes = hex::decode(record["hex"].as_str().unwrap()).unwrap();
        let bits = int(record, "bits");

        // Our writer gives the captured field, bit for bit.
        let (our_bytes, our_bits) = ours(&params(change));
        assert_eq!(our_bits, bits, "{at}: field length");
        assert_eq!(our_bytes, bytes, "{at}");

        // The captured field reads back as the same values, nothing left.
        let mut r = BitReader::new(&bytes, bits);
        let header = read_field_header(&mut r, class).unwrap();
        assert_eq!(
            Some(header.index),
            TeleportUserSuccesParams::INFO.index.map(u32::from),
            "{at}"
        );
        assert_eq!(
            header.index,
            u32::try_from(int(record, "field_index")).unwrap()
        );
        assert_eq!(header.payload_bits, int(record, "param_bits"), "{at}");
        let back = TeleportUserSuccesParams::read_params(&mut r, &mut NoRefs).unwrap();
        assert_eq!(back, params(change), "{at}");
        assert_eq!(r.remaining(), 0, "{at}");
        matched.push(change.frame);
    }
    matched.sort_unstable();
    assert_eq!(matched, ["#5314", "#7990"], "every captured change, once");

    // Not vacuous: a one-value change (ZoneKanalID 2, the destination channel of the first change)
    // is a different field.
    let mut other = params(&CHANGES[0]);
    other.teleport_info.as_mut().unwrap().zone_kanal_id = 2;
    let first = fx
        .records
        .iter()
        .find(|r| {
            r["source_ref"]
                .as_str()
                .unwrap()
                .ends_with(CHANGES[0].frame)
        })
        .unwrap();
    assert_ne!(
        ours(&other).0,
        hex::decode(first["hex"].as_str().unwrap()).unwrap()
    );

    assert_non_vacuous(matched.len(), &fx);
}

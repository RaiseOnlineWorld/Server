//! Phase 2 UDP records against the reference capture (plan Phase 2 Task 16, golden): the
//! parameters of `SocialSystemComponent_C.Client_ReceiveSystemMessage`, built from constructed
//! values with the generated codec, appear bit for bit in the captured zone-entry line
//! (`zone-20261204-141121-multi` frame 1547, the PlayerController channel's partial bunches
//! ch_seq 845 and 846 of `tests/golden/2026-12-04/udp-bunches.jsonl`). Values are constructed, never
//! read from the capture (R-PROTO-9); the comparison is exact (R-TEST-4).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests"
)]

use ro_bitstream::{BitReader, BitWriter};
use ro_pcap::{Fixture, assert_non_vacuous, load_fixture};
use ro_protocol::FString;
use ro_protocol::enums::MmoESystemMessageType;
use ro_protocol::rpcs::social_system_component_c::ClientReceiveSystemMessageParams;
use serde_json::Value;

/// The capture frame of the zone-entry line and the PlayerController channel's sequence numbers of
/// its partial bunch (prototype data/pcap-rpc-sequence.jsonl line 21).
const FRAME: &str = "#1547\"";
const CHANNEL: u64 = 3;
const CH_SEQS: [u64; 2] = [845, 846];

fn int(record: &Value, name: &str) -> u64 {
    record[name]
        .as_u64()
        .unwrap_or_else(|| panic!("{name} in {record}"))
}

/// The payload bits of one fixture bunch record: the last `data_bits` of its `bits`.
fn payload_bits(record: &Value) -> Vec<bool> {
    let bytes = hex::decode(record["hex"].as_str().unwrap()).unwrap();
    let total = usize::try_from(int(record, "bits")).unwrap();
    let data = usize::try_from(int(record, "data_bits")).unwrap();
    let mut r = BitReader::new(&bytes, total);
    for _ in 0..total - data {
        r.read_bit().unwrap();
    }
    (0..data).map(|_| r.read_bit().unwrap()).collect()
}

/// The bits a writer holds.
fn bits_of(w: BitWriter) -> Vec<bool> {
    let n = w.num_bits();
    let bytes = w.finish(false);
    let mut r = BitReader::new(&bytes, n);
    (0..n).map(|_| r.read_bit().unwrap()).collect()
}

#[test]
fn zone_entry_system_message_params_match_the_capture() {
    let fx = load_fixture("2026-12-04", "udp-bunches");
    // The partial bunch of the zone-entry line, reassembled in sequence order.
    let mut pieces: Vec<&Value> = fx
        .records
        .iter()
        .filter(|r| {
            // Unreliable bunches have no ch_seq.
            r["dir"] == "s2c"
                && int(r, "channel") == CHANNEL
                && r["ch_seq"]
                    .as_u64()
                    .is_some_and(|seq| CH_SEQS.contains(&seq))
                && r["source_ref"].to_string().contains(FRAME)
        })
        .collect();
    pieces.sort_by_key(|r| int(r, "ch_seq"));
    assert_eq!(
        pieces.iter().map(|r| int(r, "ch_seq")).collect::<Vec<_>>(),
        CH_SEQS
    );
    assert!(pieces[0]["partial_initial"].as_bool().unwrap());
    assert!(pieces[1]["partial_final"].as_bool().unwrap());
    let captured: Vec<bool> = pieces.iter().flat_map(|r| payload_bits(r)).collect();

    // Our parameters, from constructed values.
    let params = ClientReceiveSystemMessageParams {
        system_message_type: Some(MmoESystemMessageType::Alert),
        message: Some(FString::new("You have entered Dorion 1")),
    };
    let mut w = BitWriter::new();
    params.encode(&mut w).unwrap();
    let ours = bits_of(w);
    assert_eq!(ours.len(), 246, "the captured parameter block is 246 bits");

    // They occur exactly once in the captured payload, bit for bit.
    let at: Vec<usize> = captured
        .windows(ours.len())
        .enumerate()
        .filter(|(_, window)| *window == ours.as_slice())
        .map(|(i, _)| i)
        .collect();
    assert_eq!(at.len(), 1, "matches at {at:?} in {} bits", captured.len());

    // A one-bit change (another enum value) is not found: the comparison is not vacuous.
    let mut w = BitWriter::new();
    ClientReceiveSystemMessageParams {
        system_message_type: Some(MmoESystemMessageType::Normal),
        ..params
    }
    .encode(&mut w)
    .unwrap();
    let other = bits_of(w);
    assert!(
        !captured
            .windows(other.len())
            .any(|window| window == other.as_slice())
    );

    assert_non_vacuous(
        at.len(),
        &Fixture {
            records: Vec::new(),
            min_samples: 1,
        },
    );
}

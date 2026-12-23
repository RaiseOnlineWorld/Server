//! Phase 2 TCP records against the captures (plan Phase 2 Task 15, golden): every captured frame of
//! a server-form record Phase 2 sends decodes as that record and encodes back byte for byte
//! (`tests/golden/2026-12-04/tcp-frames.jsonl`): s2c 0x02/0x02 movement broadcast, 0x03/0x06 remote
//! spawn, 0x05 transform, 0x09 state delta and 0x29/0x02 equipment visual. The generic byte round
//! trip of every frame is `tcp_roundtrip.rs`; this test pins the record each frame decodes as, and
//! checks each record has captured samples (vacuum guard).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests"
)]

use ro_pcap::{Fixture, assert_non_vacuous, load_fixture};
use ro_protocol::{Dir, TcpMessage, decode_tcp};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// The captured s2c frames of the Phase 2 server records: 0x02/0x02 376, 0x03/0x06 9, 0x05 6, 0x09 10
/// and 0x29/0x02 43.
const PHASE_TWO_SERVER_FRAMES: usize = 376 + 9 + 6 + 10 + 43;

/// The record a Phase 2 server frame decodes as, by opcode and first byte after it.
fn expected(opcode: u8, sub: Option<u8>) -> Option<&'static str> {
    match (opcode, sub) {
        (0x02, Some(0x02)) => Some("position_smoothsync_broadcast"),
        (0x03, Some(0x06)) => Some("actor_spawn_compact_remote_list"),
        (0x05, _) => Some("actor_init_transform"),
        (0x09, _) => Some("actor_state_delta"),
        (0x29, Some(0x02)) => Some("equip_item_visual_multicast"),
        _ => None,
    }
}

fn name(msg: &TcpMessage) -> &'static str {
    match msg {
        TcpMessage::PositionSmoothsyncBroadcast(_) => "position_smoothsync_broadcast",
        TcpMessage::ActorSpawnCompactRemoteList(_) => "actor_spawn_compact_remote_list",
        TcpMessage::ActorInitTransform(_) => "actor_init_transform",
        TcpMessage::ActorStateDelta(_) => "actor_state_delta",
        TcpMessage::EquipItemVisualMulticast(_) => "equip_item_visual_multicast",
        _ => "other",
    }
}

#[test]
fn phase_two_server_records_decode_as_themselves_and_roundtrip() {
    let fx = load_fixture("2026-12-04", "tcp-frames");
    let mut compared: BTreeMap<&str, usize> = BTreeMap::new();
    for r in &fx.records {
        if r["dir"] != "s2c" {
            continue;
        }
        let bytes = hex::decode(r["payload_hex"].as_str().unwrap()).unwrap();
        let Some(record) = expected(bytes[0], bytes.get(1).copied()) else {
            continue;
        };
        let source = r["source_ref"].as_str().unwrap();
        let msg = decode_tcp(Dir::S2C, &bytes).unwrap_or_else(|e| panic!("{source}: {e}"));
        assert_eq!(name(&msg), record, "{source}");
        let mut back = Vec::new();
        msg.encode(&mut back).unwrap();
        assert_eq!(back, bytes, "{source}");
        *compared.entry(record).or_default() += 1;
    }
    // Every record has captured samples: 376, 9, 6, 10 and 43 frames.
    assert_eq!(
        compared.keys().copied().collect::<Vec<_>>(),
        [
            "actor_init_transform",
            "actor_spawn_compact_remote_list",
            "actor_state_delta",
            "equip_item_visual_multicast",
            "position_smoothsync_broadcast",
        ]
    );
    let total: usize = compared.values().sum();
    // The vacuum guard with the fixed bound of the captured Phase 2 server frames (not the computed
    // count; the fixture's own `min_samples` counts every frame of both directions). It also writes
    // the compared count for the acceptance report.
    assert_non_vacuous(
        total,
        &Fixture {
            records: Vec::new(),
            min_samples: PHASE_TWO_SERVER_FRAMES,
        },
    );
    assert_eq!(total, PHASE_TWO_SERVER_FRAMES, "{compared:?}");
}

/// The client requests of official session 2 (Phase 2 Task 15 review M-3; full data, read-only):
/// every c2s 0x05 frame of the peer's decoded zone TCP streams (`logs/decoded/official-*-c2s.jsonl`
/// of `RO_LEGACY_ROOT`, by default `C:/riseonlinepoc`, K2) decodes as its record and encodes back
/// byte for byte: the gate requests 0x05/0x03, the in-zone teleport acknowledgements 0x05/0x01 and
/// the channel change request 0x05/0x04 (`docs/phase-2/official-session.md` S2.1/S2.2). Only these
/// frames are read; a failure names the stream and the frame's position, never its bytes (the other
/// frames of these streams hold credentials, R-SEC-1; the gate GUID text stays out of logs).
#[test]
#[ignore = "full data: reads logs/decoded/official-*-c2s.jsonl of RO_LEGACY_ROOT (default C:/riseonlinepoc)"]
fn official_session_two_client_requests_decode_and_roundtrip() {
    // The streams are named `official-<server address>-<zone TCP port>-c2s.jsonl`; they are found
    // by port so that the official server addresses stay out of the repository. Dorion channels 1
    // and 2 (27000, 27001) and Lunaskar (22000).
    const PORTS: [u16; 3] = [27000, 27001, 22000];
    let root = std::env::var_os("RO_LEGACY_ROOT")
        .map_or_else(|| PathBuf::from("C:/riseonlinepoc"), PathBuf::from);
    let decoded = root.join("logs").join("decoded");
    let names: Vec<String> = std::fs::read_dir(&decoded)
        .unwrap_or_else(|e| panic!("{}: {e}", decoded.display()))
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    let mut compared: BTreeMap<&str, usize> = BTreeMap::new();
    let mut kinds = Vec::new();
    let mut destinations = Vec::new();
    for port in PORTS {
        let suffix = format!("-{port}-c2s.jsonl");
        let matching: Vec<&String> = names
            .iter()
            .filter(|name| {
                name.strip_prefix("official-")
                    .and_then(|rest| rest.strip_suffix(suffix.as_str()))
                    .is_some_and(|addr| addr.parse::<std::net::Ipv4Addr>().is_ok())
            })
            .collect();
        assert_eq!(
            matching.len(),
            1,
            "one session-2 stream for port {port}: {matching:?}"
        );
        let stream = matching[0].as_str();
        let path = decoded.join(stream);
        let text =
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        for (line, raw) in text.lines().enumerate() {
            let record: serde_json::Value = serde_json::from_str(raw).unwrap();
            if record["dir"] != "c2s" || record["op"] != 5 {
                continue;
            }
            let bytes = hex::decode(record["hex"].as_str().unwrap()).unwrap();
            let msg = decode_tcp(Dir::C2S, &bytes)
                .unwrap_or_else(|e| panic!("{stream} line {}: {e}", line + 1));
            let name = match &msg {
                TcpMessage::GateTeleportRequest(m) => {
                    kinds.push(m.destination_index);
                    "gate_teleport_request"
                }
                TcpMessage::TownReturnRequest(_) => "town_return_request",
                TcpMessage::ChannelChangeRequest(m) => {
                    destinations.push(m.destination_zone);
                    "channel_change_request"
                }
                _ => panic!("{stream} line {}: another record", line + 1),
            };
            let mut back = Vec::new();
            msg.encode(&mut back).unwrap();
            assert!(back == bytes, "{stream} line {}: not byte-exact", line + 1);
            *compared.entry(name).or_default() += 1;
        }
    }
    let total: usize = compared.values().sum();
    assert_non_vacuous(
        total,
        &Fixture {
            records: Vec::new(),
            min_samples: OFFICIAL_SESSION_TWO_REQUESTS,
        },
    );
    assert_eq!(
        compared.into_iter().collect::<Vec<_>>(),
        [
            ("channel_change_request", 1),
            ("gate_teleport_request", 4),
            ("town_return_request", 2),
        ]
    );
    // The observed kind bytes and the destination (Dorion channel 2).
    kinds.sort_unstable();
    assert_eq!(kinds, [0, 2, 2, 3]);
    assert_eq!(destinations, [7001]);
}

/// The c2s 0x05 frames of official session 2: 2 acknowledgements, 1 channel change, 4 gate requests.
const OFFICIAL_SESSION_TWO_REQUESTS: usize = 2 + 1 + 4;

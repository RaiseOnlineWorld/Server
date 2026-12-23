//! Golden test of the level-range gate refusal (Phase 2, gate level text; R-PROTO-8, R-TEST-3/4):
//! the player entity writes s2c 0x27/0x15 `write_log_from_server` for the captured destination's
//! level range, and its bytes are the official frame of `tests/golden/2026-12-04/tcp-gate-text.jsonl`
//! (official session 2, frame 20903) byte for byte; the captured frame decodes as that record. The
//! text is rendered from the catalog template with the levels the fixture names, never copied into
//! the server (R-PROTO-9). No tolerance.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{player, warrior_row};
use ro_pcap::{assert_non_vacuous, load_fixture};
use ro_protocol::{Dir, TcpMessage, decode_tcp};

// covers: tcp:0x27:write_log_from_server
#[test]
fn the_level_refusal_is_the_official_frame() {
    let fx = load_fixture("2026-12-04", "tcp-gate-text");
    let requester = player(&warrior_row(), 1);
    let mut compared = 0;
    for record in &fx.records {
        assert_eq!(record["dir"], "s2c");
        let source = record["source_ref"].as_str().unwrap();
        let captured = hex::decode(record["payload_hex"].as_str().unwrap()).unwrap();
        let minimum = i32::try_from(record["min_level"].as_i64().unwrap()).unwrap();
        let maximum = i32::try_from(record["max_level"].as_i64().unwrap()).unwrap();
        let ours = TcpMessage::WriteLogFromServer(requester.gate_level_refusal(minimum, maximum));
        let mut bytes = Vec::new();
        ours.encode(&mut bytes).unwrap();
        assert_eq!(hex::encode(&bytes), hex::encode(&captured), "{source}");
        assert_eq!(decode_tcp(Dir::S2C, &captured).unwrap(), ours, "{source}");
        compared += 1;
    }
    assert_non_vacuous(compared, &fx);
}

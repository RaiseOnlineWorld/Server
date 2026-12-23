//! Golden compression envelope (R-TEST-3, R-TEST-4): every s2c 0x04 record of the sanitized
//! fixture `tests/golden/2026-12-04/tcp-frames.jsonl` is inflated to its inner payload and wrapped
//! again with `wrap_compressed`; the result must equal the captured payload byte for byte (catalog
//! `tcp.zlib.*`: compress2 level 6 of zlib 1.3.1, u16le uncompressed length).
//!
//! The records also check the send rule: each inner payload is at or above the threshold
//! `tcp.zlib.server_send_min_body` and is one of the two opcodes the server compresses.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ro_net_tcp::{FrameType, should_compress, wrap_compressed};
use ro_pcap::{assert_non_vacuous, load_fixture};
use ro_protocol::facts;

/// Envelopes in the fixture: `zlib_frames_reencoded` of `fixtures.toml` (the sanitizer inflated,
/// sanitized and recompressed them with stock zlib level 6). The `min_samples` floor of the
/// fixture counts all frames, so this test also requires every envelope to be compared.
const ENVELOPES_IN_FIXTURE: usize = 65;

#[test]
fn every_captured_envelope_is_rewrapped_byte_exact() {
    let fx = load_fixture("2026-12-04", "tcp-frames");
    let compressed_opcodes = [
        facts::TCP_ZLIB_SERVER_COMPRESSED_OPCODE_ACTOR_SPAWN,
        facts::TCP_ZLIB_SERVER_COMPRESSED_OPCODE_INVENTORY_SYNC,
    ];
    let mut compared = 0usize;
    let mut scanned = 0usize;
    for r in &fx.records {
        scanned += 1;
        if r["dir"].as_str().unwrap() != "s2c"
            || r["opcode"].as_i64().unwrap() != facts::TCP_ZLIB_OPCODE
        {
            continue;
        }
        let source = r["source_ref"].as_str().unwrap();
        let captured = hex::decode(r["payload_hex"].as_str().unwrap()).unwrap();
        let len = usize::from(u16::from_le_bytes([captured[1], captured[2]]));
        let inner = ro_zlib::decompress(&captured[3..], len).unwrap();

        let frame = wrap_compressed(&inner).unwrap();
        assert_eq!(frame.frame_type, FrameType::Plain, "{source}");
        assert!(
            frame.payload.as_ref() == captured.as_slice(),
            "{source}: re-wrapped envelope differs from the capture"
        );
        assert!(
            should_compress(inner.len()),
            "{source}: {} bytes",
            inner.len()
        );
        assert!(
            compressed_opcodes.contains(&i64::from(inner[0])),
            "{source}: inner opcode {:#04x}",
            inner[0]
        );
        compared += 1;
    }
    assert_eq!(
        compared, ENVELOPES_IN_FIXTURE,
        "every envelope of the fixture"
    );
    assert_non_vacuous(scanned, &fx);
}

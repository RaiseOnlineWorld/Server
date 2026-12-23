//! Golden framing test (R-TEST-3, R-TEST-4): every payload of the sanitized fixture
//! `tests/golden/2026-12-04/tcp-frames.jsonl` is wrapped in a frame, the frames of one direction are
//! written into one byte stream, and the stream is re-split with read sizes that cut through headers,
//! payloads and trailers. Every payload must come back exactly once, in order, with its frame type.
//!
//! The fixture holds payloads (opcode + body), not the type byte. The type is chosen as the client
//! does when sending (catalog `tcp.frame.type_plain`): compressed frames (`tcp.zlib.opcode`) are plain,
//! every other frame is a cipher frame. The type is carried through the codec, not compared with the
//! capture.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use bytes::{Bytes, BytesMut};
use ro_net_tcp::{Frame, FrameCodec, FrameType};
use ro_pcap::{assert_non_vacuous, load_fixture};
use ro_protocol::facts;
use serde_json::Value;
use tokio_util::codec::{Decoder, Encoder};

/// Read sizes cycled over the stream: single bytes, sizes inside the 4 byte header and the 3 byte
/// trailer, and sizes larger than most frames.
const READ_SIZES: [usize; 9] = [1, 3, 5, 2, 64, 7, 1500, 4, 9000];

fn frames_of(records: &[Value], dir: &str) -> Vec<Frame> {
    records
        .iter()
        .filter(|r| r["dir"].as_str().unwrap() == dir)
        .map(|r| {
            let payload = hex::decode(r["payload_hex"].as_str().unwrap()).unwrap();
            let opcode = i64::from(payload[0]);
            assert_eq!(opcode, r["opcode"].as_i64().unwrap(), "{}", r["source_ref"]);
            let frame_type = if opcode == facts::TCP_ZLIB_OPCODE {
                FrameType::Plain
            } else {
                FrameType::Cipher
            };
            Frame {
                frame_type,
                payload: Bytes::from(payload),
            }
        })
        .collect()
}

/// Encodes the frames into one stream and decodes it again in reads of `READ_SIZES`.
fn reframe(frames: &[Frame]) -> Vec<Frame> {
    let mut codec = FrameCodec::new(u16::MAX);
    let mut wire = BytesMut::new();
    let mut expected_len = 0usize;
    for f in frames {
        expected_len += f.payload.len() + 7;
        codec.encode(f.clone(), &mut wire).unwrap();
    }
    assert_eq!(wire.len(), expected_len, "7 bytes of overhead per frame");

    let mut buf = BytesMut::new();
    let mut out = Vec::with_capacity(frames.len());
    let mut rest = wire.as_ref();
    for size in READ_SIZES.iter().cycle() {
        if rest.is_empty() {
            break;
        }
        let (head, tail) = rest.split_at((*size).min(rest.len()));
        rest = tail;
        buf.extend_from_slice(head);
        while let Some(f) = codec.decode(&mut buf).unwrap() {
            out.push(f);
        }
    }
    assert!(codec.decode_eof(&mut buf).unwrap().is_none());
    assert!(buf.is_empty(), "{} bytes left over", buf.len());
    out
}

#[test]
fn every_fixture_payload_survives_framing_and_resplitting() {
    let fx = load_fixture("2026-12-04", "tcp-frames");
    let mut compared = 0usize;
    for dir in ["c2s", "s2c"] {
        let sent = frames_of(&fx.records, dir);
        assert!(!sent.is_empty(), "no {dir} records");
        let received = reframe(&sent);
        assert_eq!(received.len(), sent.len(), "{dir}: frame count");
        for (i, (got, want)) in received.iter().zip(&sent).enumerate() {
            assert_eq!(got, want, "{dir} frame {i}");
            compared += 1;
        }
    }
    assert_eq!(compared, fx.records.len(), "every record is c2s or s2c");
    assert_non_vacuous(compared, &fx);
}

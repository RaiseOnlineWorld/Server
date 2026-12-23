//! Stream boundaries of the zone TCP frame codec (plan Review Focus 4, R-PROTO-7): split and
//! coalesced frames decode exactly once; garbage before STX, a wrong ETX, an unknown type byte and a
//! length above the limit are errors, never a panic or an allocation of the claimed length.
//!
//! Frame layout (catalog/tcp/facts.toml, `tcp.frame.*`): STX `74 19`, len (u16le, counts the
//! payload), payload (opcode + body), type (u8), ETX `19 74`. The literal bytes below cross-check the
//! generated facts against that documented layout.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use bytes::{Bytes, BytesMut};
use proptest::prelude::*;
use ro_net_tcp::{Frame, FrameCodec, FrameError, FrameType};
use tokio_util::codec::{Decoder, Encoder};

use FrameType::{Cipher, Plain};

/// Inbound limit used by these tests (the real one comes from config, Task 18).
const MAX: u16 = 8192;

fn frame(frame_type: FrameType, payload: &[u8]) -> Frame {
    Frame {
        frame_type,
        payload: Bytes::copy_from_slice(payload),
    }
}

fn encode_all(frames: &[Frame]) -> Vec<u8> {
    let mut codec = FrameCodec::new(MAX);
    let mut buf = BytesMut::new();
    for f in frames {
        codec.encode(f.clone(), &mut buf).unwrap();
    }
    buf.to_vec()
}

/// Feeds `chunks` one after the other and drains every complete frame after each read.
fn decode_chunks(chunks: &[&[u8]]) -> (Vec<Frame>, BytesMut) {
    let mut codec = FrameCodec::new(MAX);
    let mut buf = BytesMut::new();
    let mut out = Vec::new();
    for chunk in chunks {
        buf.extend_from_slice(chunk);
        while let Some(f) = codec.decode(&mut buf).unwrap() {
            out.push(f);
        }
    }
    (out, buf)
}

fn decode_in_two_reads(wire: &[u8], cut: usize) -> Vec<Frame> {
    let (frames, rest) = decode_chunks(&[&wire[..cut], &wire[cut..]]);
    assert!(rest.is_empty(), "cut {cut}: {} bytes left over", rest.len());
    frames
}

fn decode(bytes: &[u8]) -> Result<Option<Frame>, FrameError> {
    FrameCodec::new(MAX).decode(&mut BytesMut::from(bytes))
}

#[test]
fn encoded_frame_has_the_documented_layout() {
    let wire = encode_all(&[frame(Cipher, b"\x01abc"), frame(Plain, b"\x04")]);
    assert_eq!(
        wire,
        [
            0x74, 0x19, 0x04, 0x00, 0x01, b'a', b'b', b'c', 0x00, 0x19,
            0x74, // type 0 = cipher
            0x74, 0x19, 0x01, 0x00, 0x04, 0x01, 0x19, 0x74, // type 1 = plain
        ]
    );
}

#[test]
fn frame_split_at_every_byte_boundary_decodes_once() {
    let sent = [frame(Cipher, b"\x01abc"), frame(Plain, b"\x04xyz")];
    let wire = encode_all(&sent);
    for cut in 0..=wire.len() {
        let frames = decode_in_two_reads(&wire, cut);
        assert_eq!(frames.len(), 2, "cut {cut}");
        assert_eq!(frames, sent, "cut {cut}");
    }
}

#[test]
fn frame_fed_one_byte_at_a_time_decodes_once() {
    let sent = [frame(Cipher, b"\x02\x00\x01\x02"), frame(Plain, b"\x03")];
    let wire = encode_all(&sent);
    let chunks: Vec<&[u8]> = wire.chunks(1).collect();
    let (frames, rest) = decode_chunks(&chunks);
    assert!(rest.is_empty());
    assert_eq!(frames, sent);
}

#[test]
fn coalesced_frames_in_one_read_decode_in_order() {
    let sent = [
        frame(Cipher, b"\x01first"),
        frame(Plain, b"\x04second"),
        frame(Cipher, b"\x02"),
        frame(Cipher, &[0x35; 300]),
    ];
    let wire = encode_all(&sent);
    let (frames, rest) = decode_chunks(&[&wire]);
    assert!(rest.is_empty());
    assert_eq!(frames, sent);
}

#[test]
fn incomplete_header_waits_for_more_bytes() {
    for prefix in [&b""[..], b"\x74", b"\x74\x19", b"\x74\x19\x04"] {
        assert!(matches!(decode(prefix), Ok(None)), "{prefix:02x?}");
    }
}

#[test]
fn incomplete_frame_waits_and_keeps_its_bytes() {
    let wire = encode_all(&[frame(Cipher, b"\x01abc")]);
    let mut codec = FrameCodec::new(MAX);
    let mut buf = BytesMut::from(&wire[..wire.len() - 1]);
    assert!(codec.decode(&mut buf).unwrap().is_none());
    assert_eq!(
        buf.len(),
        wire.len() - 1,
        "nothing consumed before the frame is complete"
    );
}

#[test]
fn bytes_before_stx_are_a_framing_error() {
    assert!(matches!(
        decode(b"\x00\x74\x19\x01\x00\x01\x00\x19\x74"),
        Err(FrameError::BadStx {
            found: [0x00, 0x74]
        })
    ));
}

#[test]
fn swapped_markers_are_a_framing_error() {
    // ETX bytes where STX belongs: the markers are not interchangeable.
    assert!(matches!(
        decode(b"\x19\x74\x01\x00\x01\x00\x74\x19"),
        Err(FrameError::BadStx {
            found: [0x19, 0x74]
        })
    ));
}

#[test]
fn wrong_etx_is_an_error() {
    assert!(matches!(
        decode(b"\x74\x19\x01\x00\x01\x00\x19\x75"),
        Err(FrameError::BadEtx {
            found: [0x19, 0x75]
        })
    ));
    // A length one byte too short puts the type byte and ETX in the wrong place.
    assert!(matches!(
        decode(b"\x74\x19\x01\x00\x01\x02\x00\x19\x74"),
        Err(FrameError::BadEtx {
            found: [0x00, 0x19]
        })
    ));
}

#[test]
fn length_above_limit_is_refused_before_allocation() {
    let mut buf = BytesMut::from(&b"\x74\x19\xff\xff"[..]);
    let capacity = buf.capacity();
    let result = FrameCodec::new(MAX).decode(&mut buf);
    assert!(
        matches!(
            result,
            Err(FrameError::TooLong {
                len: 0xffff,
                max: MAX
            })
        ),
        "{result:?}"
    );
    assert_eq!(buf.capacity(), capacity, "the claimed length was reserved");
}

#[test]
fn length_at_limit_is_accepted() {
    let limit = 16u16;
    let mut payload = vec![0x07u8; usize::from(limit)];
    payload[0] = 0x01;
    let mut codec = FrameCodec::new(limit);
    let mut buf = BytesMut::new();
    codec.encode(frame(Cipher, &payload), &mut buf).unwrap();
    let decoded = codec.decode(&mut buf).unwrap().unwrap();
    assert_eq!(decoded.payload.as_ref(), payload.as_slice());

    let mut over = BytesMut::new();
    FrameCodec::new(MAX)
        .encode(frame(Cipher, &[0x01; 17]), &mut over)
        .unwrap();
    assert!(matches!(
        FrameCodec::new(limit).decode(&mut over),
        Err(FrameError::TooLong { len: 17, max: 16 })
    ));
}

#[test]
fn unknown_type_byte_is_an_error() {
    assert!(matches!(
        decode(b"\x74\x19\x01\x00\x01\x02\x19\x74"),
        Err(FrameError::UnknownType(2))
    ));
    assert!(matches!(
        decode(b"\x74\x19\x01\x00\x01\xff\x19\x74"),
        Err(FrameError::UnknownType(0xff))
    ));
}

#[test]
fn frame_type_bytes_come_from_the_facts() {
    assert_eq!(Cipher.to_byte(), 0);
    assert_eq!(Plain.to_byte(), 1);
    assert_eq!(FrameType::from_byte(0), Some(Cipher));
    assert_eq!(FrameType::from_byte(1), Some(Plain));
    assert_eq!(FrameType::from_byte(2), None);
}

#[test]
fn payload_that_does_not_fit_the_length_field_is_not_encoded() {
    let mut buf = BytesMut::new();
    let result = FrameCodec::new(MAX).encode(frame(Cipher, &vec![0u8; 0x1_0000]), &mut buf);
    assert!(
        matches!(result, Err(FrameError::PayloadTooLarge { len: 0x1_0000 })),
        "{result:?}"
    );
    assert!(buf.is_empty(), "nothing written for a refused frame");
}

#[test]
fn frame_debug_shows_type_length_and_opcode_but_never_the_payload() {
    // A decrypted c2s 0x01 holds the SessionKey (R-SEC-1): Debug must not print payload bytes.
    let f = frame(Cipher, b"\x01SessionKey=secretvalue");
    let text = format!("{f:?}");
    assert!(text.contains("Cipher"), "{text}");
    assert!(text.contains("len: 24"), "{text}");
    assert!(text.contains("opcode: Some(1)"), "{text}");
    assert!(!text.contains("secret"), "{text}");
    assert!(!text.contains("83, 101"), "no byte list: {text}");
}

#[test]
fn encoder_does_not_apply_the_inbound_limit() {
    // The server sends payloads larger than the inbound limit (compressed inventory sync).
    let mut buf = BytesMut::new();
    FrameCodec::new(16)
        .encode(frame(Plain, &[0x04; 100]), &mut buf)
        .unwrap();
    assert_eq!(buf.len(), 100 + 7);
}

#[test]
fn stream_ending_inside_a_frame_is_an_error() {
    let wire = encode_all(&[frame(Cipher, b"\x01abc")]);
    let mut buf = BytesMut::from(&wire[..5]);
    let result = FrameCodec::new(MAX).decode_eof(&mut buf);
    assert!(matches!(result, Err(FrameError::Io(_))), "{result:?}");
}

proptest! {
    #[test]
    fn any_frames_survive_any_chunking(
        frames in proptest::collection::vec(
            (any::<bool>(), proptest::collection::vec(any::<u8>(), 1..600)),
            1..12,
        ),
        cuts in proptest::collection::vec(1usize..700, 0..20),
    ) {
        let sent: Vec<Frame> = frames
            .iter()
            .map(|(plain, payload)| frame(if *plain { Plain } else { Cipher }, payload))
            .collect();
        let wire = encode_all(&sent);
        let mut chunks: Vec<&[u8]> = Vec::new();
        let mut rest = wire.as_slice();
        for cut in &cuts {
            let (head, tail) = rest.split_at((*cut).min(rest.len()));
            chunks.push(head);
            rest = tail;
        }
        chunks.push(rest);
        let (decoded, left) = decode_chunks(&chunks);
        prop_assert!(left.is_empty());
        prop_assert_eq!(decoded, sent);
    }

    #[test]
    fn bytes_after_a_start_marker_never_panic(
        bytes in proptest::collection::vec(any::<u8>(), 0..64),
        limit in 0u16..64,
    ) {
        // STX first, so the length, limit, type and ETX checks are reached, not only the STX check.
        let mut buf = BytesMut::from(&[0x74u8, 0x19][..]);
        buf.extend_from_slice(&bytes);
        let mut codec = FrameCodec::new(limit);
        while let Ok(Some(f)) = codec.decode(&mut buf) {
            prop_assert!(f.payload.len() <= usize::from(limit));
        }
    }

    #[test]
    fn garbage_never_panics(bytes in proptest::collection::vec(any::<u8>(), 0..64)) {
        let mut codec = FrameCodec::new(MAX);
        let mut buf = BytesMut::from(bytes.as_slice());
        // Drain until an error or until the codec needs more bytes.
        while let Ok(Some(_)) = codec.decode(&mut buf) {}
    }
}

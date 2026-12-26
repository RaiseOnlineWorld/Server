//! Everything a stranger can write into a zone TCP connection before the login (Phase 8 Task 34,
//! R-PROTO-7): garbage instead of the first frame, frames that lie about their length, damaged frames
//! after the nonce, compression bombs. Nothing panics, every connection ends, and nothing larger than
//! the inbound limit is ever built.
//!
//! The generated cases have a fixed seed, so every run sees the same ones.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::num::{NonZeroU32, NonZeroUsize};
use std::sync::Arc;
use std::time::Duration;

use bytes::{Bytes, BytesMut};
use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::{RngAlgorithm, TestRng, TestRunner};
use rand::SeedableRng;
use rand::rngs::SmallRng;
use ro_net_tcp::{
    CipherKey, ConnError, FRAME_OVERHEAD, Frame, FrameCodec, FrameError, FrameType, RateLimit,
    SessionCipher, TcpConn, TcpLimits, TcpReader, TcpWriter, ZLIB_OPCODE, read_nonce_frame,
};
use ro_protocol::TcpMessage;
use ro_protocol::tcp::LoginPush;
use ro_util::ManualClock;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_util::codec::{Decoder, Encoder};

/// Generated connections per test.
const CASES: usize = 4096;
/// The inbound limit: that of the server (`TcpLimits::default`).
const MAX_PAYLOAD: u16 = 4096;
/// Holds every generated input, so that writing it never waits.
const PIPE: usize = 256 * 1024;
/// No case takes this long; only a hanging one does.
const WAIT: Duration = Duration::from_secs(10);

fn runner() -> TestRunner {
    TestRunner::new_with_rng(
        ProptestConfig {
            failure_persistence: None,
            ..ProptestConfig::default()
        },
        TestRng::deterministic_rng(RngAlgorithm::ChaCha),
    )
}

/// The rate limit is out of the way: these tests are about the bytes.
fn conn() -> TcpConn {
    let many = NonZeroU32::new(u32::MAX).unwrap();
    TcpConn::new(
        CipherKey::from_facts(),
        TcpLimits {
            max_payload_len: MAX_PAYLOAD,
            inbound: RateLimit {
                packets_per_s: many,
                bytes_per_s: many,
                burst: many,
                flood_grace_ms: many,
            },
            outbound_queue: NonZeroUsize::new(4).unwrap(),
        },
        Arc::new(ManualClock::new(0)),
    )
}

fn frame(frame_type: FrameType, payload: &[u8]) -> Vec<u8> {
    let mut wire = BytesMut::new();
    FrameCodec::new(MAX_PAYLOAD)
        .encode(
            Frame {
                frame_type,
                payload: Bytes::copy_from_slice(payload),
            },
            &mut wire,
        )
        .unwrap();
    wire.to_vec()
}

fn login_push() -> Vec<u8> {
    let mut payload = Vec::new();
    TcpMessage::LoginPush(LoginPush {})
        .encode(&mut payload)
        .unwrap();
    payload
}

/// What the server makes of a client that writes `wire` and closes.
async fn handshake_of(wire: &[u8]) -> Result<(TcpReader, TcpWriter), ConnError> {
    let (server, mut client) = tokio::io::duplex(PIPE);
    client.write_all(wire).await.unwrap();
    client.shutdown().await.unwrap();
    let accept = conn().accept(server, &mut SmallRng::seed_from_u64(7));
    tokio::time::timeout(WAIT, accept)
        .await
        .expect("the handshake hangs")
}

/// Reads the connection to its end; the results by kind.
async fn drain(mut reader: TcpReader, wire_len: usize) -> BTreeMap<&'static str, usize> {
    let mut seen = BTreeMap::new();
    // Every result but the last takes at least one frame off the wire.
    let most = wire_len / FRAME_OVERHEAD + 1;
    let mut results = 0;
    loop {
        let next = tokio::time::timeout(WAIT, reader.next())
            .await
            .expect("the reader hangs");
        let Some(result) = next else { break };
        results += 1;
        assert!(results <= most, "{results} results from {wire_len} bytes");
        if let Some(refused) = reader.refused_payload() {
            assert!(refused.len() <= usize::from(MAX_PAYLOAD));
        }
        *seen.entry(kind(&result)).or_default() += 1;
        if result.is_err_and(|error| error.is_fatal()) {
            assert!(reader.next().await.is_none(), "it goes on after its end");
            break;
        }
    }
    seen
}

fn kind(result: &Result<TcpMessage, ConnError>) -> &'static str {
    match result {
        Ok(_) => "message",
        Err(ConnError::Frame(FrameError::Io(_))) => "cut",
        Err(ConnError::Frame(_)) => "frame",
        Err(ConnError::Io(_)) => "io",
        Err(ConnError::HandshakeExpected { .. }) => "handshake",
        Err(ConnError::UnexpectedCompressed) => "compressed",
        Err(ConnError::UnexpectedPlain { .. }) => "plain",
        Err(ConnError::UnknownOpcode { .. }) => "unknown",
        Err(ConnError::NoCodec { .. }) => "no_codec",
        Err(ConnError::Malformed { .. }) => "malformed",
        Err(other) => panic!("a stranger's bytes cannot cause {other:?}"),
    }
}

// --- The first frame -------------------------------------------------------------------------------

/// The nasty first bytes, each with the exact refusal.
#[tokio::test]
async fn a_wrong_first_frame_is_refused_with_its_reason() {
    type Check = fn(&ConnError) -> bool;
    let push = login_push();
    let mut push_and_more = push.clone();
    push_and_more.push(0);
    let cases: [(&str, Vec<u8>, Check); 12] = [
        ("nothing", Vec::new(), |e| matches!(e, ConnError::Io(_))),
        ("half a marker", vec![0x74], |e| {
            matches!(e, ConnError::Frame(FrameError::Io(_)))
        }),
        ("http", b"GET / HTTP/1.1\r\nHost: x\r\n\r\n".to_vec(), |e| {
            matches!(e, ConnError::Frame(FrameError::BadStx { .. }))
        }),
        (
            "a tls hello",
            vec![0x16, 0x03, 0x01, 0x02, 0x00, 0x01],
            |e| matches!(e, ConnError::Frame(FrameError::BadStx { .. })),
        ),
        ("the longest length", vec![0x74, 0x19, 0xff, 0xff], |e| {
            matches!(
                e,
                ConnError::Frame(FrameError::TooLong {
                    len: 0xffff,
                    max: MAX_PAYLOAD
                })
            )
        }),
        ("one above the limit", vec![0x74, 0x19, 0x01, 0x10], |e| {
            matches!(
                e,
                ConnError::Frame(FrameError::TooLong {
                    len: 4097,
                    max: MAX_PAYLOAD
                })
            )
        }),
        (
            "the limit and no payload",
            vec![0x74, 0x19, 0x00, 0x10],
            |e| matches!(e, ConnError::Frame(FrameError::Io(_))),
        ),
        ("an empty payload", frame(FrameType::Cipher, &[]), |e| {
            matches!(e, ConnError::HandshakeExpected { opcode: None })
        }),
        (
            "the push as a plain frame",
            frame(FrameType::Plain, &push),
            |e| matches!(e, ConnError::HandshakeExpected { opcode: Some(0x79) }),
        ),
        (
            "the push with a byte more",
            frame(FrameType::Cipher, &push_and_more),
            |e| matches!(e, ConnError::HandshakeExpected { opcode: Some(0x79) }),
        ),
        (
            "a login before the nonce",
            frame(FrameType::Cipher, b"\x01?LoginType=1"),
            |e| matches!(e, ConnError::HandshakeExpected { opcode: Some(0x01) }),
        ),
        // Refused by its opcode, never inflated.
        ("a bomb", frame(FrameType::Plain, &bomb(MAX_PAYLOAD)), |e| {
            matches!(
                e,
                ConnError::HandshakeExpected {
                    opcode: Some(ZLIB_OPCODE)
                }
            )
        }),
    ];
    for (what, wire, is_expected) in cases {
        let error = handshake_of(&wire).await.expect_err(what);
        assert!(is_expected(&error), "{what}: {error:?}");
        assert!(error.is_fatal(), "{what}: {error:?}");
    }
}

/// Random bytes, valid frames with a random payload, and either with a few bytes changed or cut off.
fn first_bytes() -> impl Strategy<Value = Vec<u8>> {
    let framed = (any::<bool>(), payload()).prop_map(|(plain, payload)| {
        frame(
            if plain {
                FrameType::Plain
            } else {
                FrameType::Cipher
            },
            &payload,
        )
    });
    prop_oneof![
        1 => prop::collection::vec(any::<u8>(), 0..64),
        1 => prop::collection::vec(any::<u8>(), 0..64).prop_map(|bytes| {
            [&[0x74, 0x19][..], &bytes].concat()
        }),
        2 => framed,
        2 => damaged(Just(login_push()).prop_map(|p| frame(FrameType::Cipher, &p))),
    ]
}

/// An opcode with a body: random, or an envelope that announces any length over any stream.
fn payload() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        4 => prop::collection::vec(any::<u8>(), 0..200),
        1 => prop::collection::vec(any::<u8>(), 3000..4000),
        1 => (any::<u16>(), prop::collection::vec(any::<u8>(), 0..64)).prop_map(|(len, stream)| {
            [&[ZLIB_OPCODE][..], &len.to_le_bytes(), &stream].concat()
        }),
        1 => any::<u16>().prop_map(bomb),
    ]
}

/// `wire` with up to three bytes changed and perhaps its end missing.
fn damaged(wire: impl Strategy<Value = Vec<u8>>) -> impl Strategy<Value = Vec<u8>> {
    (
        wire,
        prop::collection::vec((any::<usize>(), any::<u8>()), 0..4),
        prop::option::of(any::<usize>()),
    )
        .prop_map(|(mut wire, changes, cut)| {
            for (at, byte) in changes {
                let at = at % wire.len().max(1);
                if let Some(slot) = wire.get_mut(at) {
                    *slot = byte;
                }
            }
            if let Some(cut) = cut {
                wire.truncate(cut % (wire.len() + 1));
            }
            wire
        })
}

/// An envelope of a few hundred bytes whose stream holds 256 KiB and announces `announced`.
fn bomb(announced: u16) -> Vec<u8> {
    let stream = ro_zlib::compress_level6(&vec![0u8; 256 * 1024]).unwrap();
    [&[ZLIB_OPCODE][..], &announced.to_le_bytes(), &stream].concat()
}

#[tokio::test]
async fn zone_tcp_first_frame_survives_hostile_input() {
    let mut runner = runner();
    let strategy = first_bytes();
    let (mut accepted, mut refused) = (0, 0);
    for _ in 0..CASES {
        let wire = strategy.new_tree(&mut runner).unwrap().current();
        match handshake_of(&wire).await {
            Ok((reader, writer)) => {
                drop(writer);
                accepted += 1;
                drain(reader, wire.len()).await;
            }
            Err(error) => {
                assert!(error.is_fatal(), "{wire:02x?}: {error:?}");
                assert_ne!(kind(&Err(error)), "message");
                refused += 1;
            }
        }
    }
    eprintln!("first frames: {accepted} accepted, {refused} refused");
    assert_eq!(accepted + refused, CASES);
    // Undamaged pushes are among them, so both ends of the handshake are reached.
    assert!(accepted >= 50, "vacuum: {accepted} accepted");
    assert!(refused >= 2000, "vacuum: {refused} refused");
}

/// A length within the limit reserves no more than the frame it announces.
#[test]
fn a_claimed_length_reserves_at_most_one_frame() {
    for len in [0u16, 1, 100, MAX_PAYLOAD - 1, MAX_PAYLOAD] {
        let mut buf = BytesMut::from(&[0x74, 0x19][..]);
        buf.extend_from_slice(&len.to_le_bytes());
        let decoded = FrameCodec::new(MAX_PAYLOAD).decode(&mut buf).unwrap();
        assert!(decoded.is_none(), "{len}");
        let largest = usize::from(MAX_PAYLOAD) + FRAME_OVERHEAD;
        assert!(buf.capacity() <= 2 * largest, "{len}: {}", buf.capacity());
    }
}

// --- After the nonce -------------------------------------------------------------------------------

/// A frame of a client that has its nonce.
#[derive(Debug, Clone)]
struct Sent {
    frame_type: FrameType,
    payload: Vec<u8>,
    /// Sent through the cipher, as the client does with type 0.
    enciphered: bool,
}

fn sent() -> impl Strategy<Value = Sent> {
    (
        prop::bool::weighted(0.3),
        payload(),
        prop::bool::weighted(0.9),
    )
        .prop_map(|(plain, payload, enciphered)| Sent {
            frame_type: if plain {
                FrameType::Plain
            } else {
                FrameType::Cipher
            },
            enciphered: enciphered && !plain,
            payload,
        })
}

/// Runs the handshake, then writes `frames` (damaged by `damage`) and closes; what the reader saw.
async fn after_the_nonce(
    frames: &[Sent],
    damage: impl FnOnce(Vec<u8>) -> Vec<u8>,
) -> BTreeMap<&'static str, usize> {
    let (server, mut client) = tokio::io::duplex(PIPE);
    let accept = conn().accept(server, &mut SmallRng::seed_from_u64(7));
    let push = frame(FrameType::Cipher, &login_push());
    client.write_all(&push).await.unwrap();
    let (reader, writer) = accept.await.expect("an ordinary handshake");
    let mut buf = BytesMut::new();
    let nonce_frame = loop {
        if let Some(frame) = FrameCodec::new(u16::MAX).decode(&mut buf).unwrap() {
            break frame;
        }
        assert_ne!(client.read_buf(&mut buf).await.unwrap(), 0);
    };
    let nonce = read_nonce_frame(&nonce_frame).unwrap();
    let cipher = SessionCipher::new(&CipherKey::from_facts(), &nonce);
    let mut wire = Vec::new();
    for sent in frames {
        let mut payload = sent.payload.clone();
        if sent.enciphered {
            cipher.apply(&mut payload);
        }
        wire.extend(frame(sent.frame_type, &payload));
    }
    let wire = damage(wire);
    client.write_all(&wire).await.unwrap();
    client.shutdown().await.unwrap();
    let seen = drain(reader, wire.len()).await;
    drop(writer);
    seen
}

#[tokio::test]
async fn zone_tcp_after_the_nonce_survives_hostile_input() {
    let mut runner = runner();
    let strategy = (
        prop::collection::vec(sent(), 1..6),
        prop::option::weighted(0.3, (any::<usize>(), any::<u8>())),
        prop::option::weighted(0.2, any::<usize>()),
    );
    let mut seen: BTreeMap<&'static str, usize> = BTreeMap::new();
    for _ in 0..CASES {
        let (frames, change, cut) = strategy.new_tree(&mut runner).unwrap().current();
        let kinds = after_the_nonce(&frames, |mut wire| {
            if let Some((at, byte)) = change {
                let at = at % wire.len().max(1);
                if let Some(slot) = wire.get_mut(at) {
                    *slot = byte;
                }
            }
            if let Some(cut) = cut {
                wire.truncate(cut % (wire.len() + 1));
            }
            wire
        })
        .await;
        for (kind, count) in kinds {
            *seen.entry(kind).or_default() += count;
        }
    }
    eprintln!("after the nonce: {seen:?}");
    // Every way to refuse a frame was taken.
    for (kind, least) in [
        ("cut", 20),
        ("frame", 5),
        ("plain", 20),
        ("unknown", 20),
        ("malformed", 20),
    ] {
        let count = seen.get(kind).copied().unwrap_or_default();
        assert!(count >= least, "vacuum: {count} of {kind} in {seen:?}");
    }
}

/// A bomb costs what it announces at most, and what it announces is bounded by the inbound limit.
#[tokio::test]
async fn a_compression_bomb_ends_its_connection() {
    for announced in [0, 1, 100, 101, MAX_PAYLOAD, MAX_PAYLOAD + 1, u16::MAX] {
        let sent = Sent {
            frame_type: FrameType::Plain,
            payload: bomb(announced),
            enciphered: false,
        };
        let seen = after_the_nonce(&[sent], |wire| wire).await;
        assert_eq!(
            seen,
            BTreeMap::from([("malformed", 1)]),
            "announced {announced}"
        );
    }
}

/// An envelope through the cipher is refused before it is inflated.
#[tokio::test]
async fn an_enciphered_envelope_is_refused() {
    let sent = Sent {
        frame_type: FrameType::Cipher,
        payload: bomb(MAX_PAYLOAD),
        enciphered: true,
    };
    let seen = after_the_nonce(&[sent], |wire| wire).await;
    assert_eq!(seen, BTreeMap::from([("compressed", 1)]));
}

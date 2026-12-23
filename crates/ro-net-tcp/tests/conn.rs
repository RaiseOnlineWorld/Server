//! Zone TCP connection over an in-memory duplex stream (spec §10, R-PROTO-7, R-SEC-3, K94 P3):
//! handshake order, the three outbound framings, refusal of client-compressed and plain frames,
//! the inbound rate limit, the bounded outbound queue and malformed input.
//!
//! The test plays the client with the public codec of the crate: `FrameCodec`, `SessionCipher` and
//! `read_nonce_frame`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::num::{NonZeroU32, NonZeroUsize};
use std::sync::Arc;
use std::time::Duration;

use bytes::{Bytes, BytesMut};
use rand::SeedableRng;
use rand::rngs::SmallRng;
use ro_net_tcp::{
    CipherKey, ConnError, Frame, FrameCodec, FrameType, Framing, OutboundTcp, PeerViolation,
    RateLimit, SendError, SessionCipher, TcpConn, TcpLimits, TcpReader, TcpWriter,
    read_nonce_frame, wrap_compressed,
};
use ro_protocol::tcp::{
    ChatPartyMessage, ChatSaySend, LoginPush, PartyMemberMpUpdate, PingKeepalive, Pong,
};
use ro_protocol::{DecodeError, TcpMessage, constants, facts};
use ro_util::{Clock, ManualClock};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio_util::codec::{Decoder, Encoder};

/// Duplex buffer of the tests that do not test backpressure.
const DUPLEX_BUF: usize = 64 * 1024;

fn limits() -> TcpLimits {
    TcpLimits {
        max_payload_len: 4096,
        inbound: RateLimit {
            packets_per_s: NonZeroU32::new(1000).unwrap(),
            bytes_per_s: NonZeroU32::new(1_000_000).unwrap(),
            burst: NonZeroU32::new(1000).unwrap(),
            flood_grace_ms: NonZeroU32::new(1000).unwrap(),
        },
        outbound_queue: NonZeroUsize::new(64).unwrap(),
    }
}

fn encode(msg: &TcpMessage) -> Vec<u8> {
    let mut out = Vec::new();
    msg.encode(&mut out).unwrap();
    out
}

fn pong() -> TcpMessage {
    TcpMessage::Pong(Pong {
        sub_op: 2,
        qpc_ticks: 0x0102_0304_0506_0708,
        widget_ping: false,
    })
}

fn keepalive(ticks: u64) -> TcpMessage {
    TcpMessage::PingKeepalive(PingKeepalive { qpc_ticks: ticks })
}

/// A chat message whose payload is above the compression threshold.
fn large_chat() -> TcpMessage {
    TcpMessage::ChatPartyMessage(ChatPartyMessage {
        sender_name: "Sender".into(),
        message_text: "a message long enough to be compressed by the server, "
            .repeat(4)
            .as_str()
            .into(),
        party_id: 7,
        my_player_id: 42,
        user_nation: ro_protocol::enums::Nation::Karus,
    })
}

/// The client side of a connection.
struct Client {
    io: DuplexStream,
    codec: FrameCodec,
    buf: BytesMut,
    cipher: Option<SessionCipher>,
}

impl Client {
    fn new(io: DuplexStream) -> Self {
        Self {
            io,
            codec: FrameCodec::new(u16::MAX),
            buf: BytesMut::new(),
            cipher: None,
        }
    }

    async fn send_raw(&mut self, bytes: &[u8]) {
        self.io.write_all(bytes).await.unwrap();
    }

    async fn send_frame(&mut self, frame_type: FrameType, payload: &[u8]) {
        let mut wire = BytesMut::new();
        self.codec
            .encode(
                Frame {
                    frame_type,
                    payload: Bytes::copy_from_slice(payload),
                },
                &mut wire,
            )
            .unwrap();
        self.send_raw(&wire).await;
    }

    /// Sends a type-0 frame, encrypted once the client has the nonce (as the client does).
    async fn send_cipher(&mut self, payload: &[u8]) {
        let mut payload = payload.to_vec();
        if let Some(cipher) = &self.cipher {
            cipher.apply(&mut payload);
        }
        self.send_frame(FrameType::Cipher, &payload).await;
    }

    /// The next frame, or `None` when the server closed the stream.
    async fn recv_frame(&mut self) -> Option<Frame> {
        loop {
            if let Some(frame) = self.codec.decode(&mut self.buf).unwrap() {
                return Some(frame);
            }
            if self.io.read_buf(&mut self.buf).await.unwrap() == 0 {
                return None;
            }
        }
    }

    /// The payload of a received frame as the client reads it: decrypted for type 0.
    fn open(&self, frame: &Frame) -> Vec<u8> {
        let mut payload = frame.payload.to_vec();
        if frame.frame_type == FrameType::Cipher {
            self.cipher.as_ref().unwrap().apply(&mut payload);
        }
        payload
    }
}

/// Connects a client, runs the handshake (c2s 0x79, s2c nonce frame) and returns both sides.
async fn connect_with(
    limits: TcpLimits,
    clock: Arc<dyn Clock>,
    duplex_buf: usize,
) -> (Client, TcpReader, TcpWriter) {
    let (server_io, client_io) = tokio::io::duplex(duplex_buf);
    let conn = TcpConn::new(CipherKey::from_facts(), limits, clock);
    let accept = tokio::spawn(conn.accept(server_io, &mut SmallRng::seed_from_u64(7)));
    let mut client = Client::new(client_io);
    client
        .send_cipher(&encode(&TcpMessage::LoginPush(LoginPush {})))
        .await;
    let nonce_frame = client.recv_frame().await.expect("nonce frame");
    let nonce = read_nonce_frame(&nonce_frame).expect("the first server frame is the nonce frame");
    client.cipher = Some(SessionCipher::new(&CipherKey::from_facts(), &nonce));
    let (reader, writer) = accept.await.unwrap().unwrap();
    (client, reader, writer)
}

async fn connect() -> (Client, TcpReader, TcpWriter) {
    connect_with(limits(), Arc::new(ManualClock::new(0)), DUPLEX_BUF).await
}

/// Asserts that `result` is a fatal error with `violation`, and that the reader has ended.
async fn assert_fatal(
    reader: &mut TcpReader,
    result: Option<Result<TcpMessage, ConnError>>,
    violation: PeerViolation,
) -> ConnError {
    let err = match result {
        Some(Err(err)) => err,
        other => panic!("expected an error, got {other:?}"),
    };
    assert!(err.is_fatal(), "{err:?} closes the connection");
    assert_eq!(err.violation(), Some(violation), "{err:?}");
    assert!(reader.next().await.is_none(), "reader ends after {err:?}");
    err
}

#[test]
fn frame_kinds_come_from_the_catalog_constants() {
    // K94 P3: 0x08 in the login burst leaves as plain type 1.
    assert_eq!(
        Framing::from_fact(constants::TCP_FRAME_TYPE_PARTY_MEMBER_MP_UPDATE),
        Framing::Plain
    );
    assert_eq!(
        Framing::from_fact(constants::TCP_FRAME_TYPE_LOGIN_RESULT),
        Framing::Cipher
    );
    assert_eq!(
        Framing::from_fact(constants::TCP_FRAME_TYPE_INVENTORY_FULL_SYNC),
        Framing::Compressed
    );
    assert_eq!(Framing::try_from_fact("lz4"), None);
}

// covers: tcp:0x79:login_push tcp:0x78:login_sub_tunnel
#[tokio::test]
async fn nonce_frame_is_first_and_cipher_starts_after_it() {
    let (mut client, mut reader, writer) = connect().await;
    // connect() already checked that the first server frame is the nonce frame.
    let sender = writer.sender();
    let writing = tokio::spawn(writer.run());

    sender
        .try_send(OutboundTcp::Message {
            msg: pong(),
            framing: Framing::Cipher,
        })
        .unwrap();
    let frame = client.recv_frame().await.unwrap();
    assert_eq!(frame.frame_type, FrameType::Cipher);
    let plain = encode(&pong());
    assert_ne!(
        frame.payload.as_ref(),
        plain.as_slice(),
        "encrypted on the wire"
    );
    assert_eq!(client.open(&frame), plain);

    // c2s: the client encrypts from now on; the reader decrypts.
    client.send_cipher(&encode(&keepalive(99))).await;
    match reader.next().await {
        Some(Ok(msg)) => assert_eq!(msg, keepalive(99)),
        other => panic!("{other:?}"),
    }

    sender.try_send(OutboundTcp::Close).unwrap();
    writing.await.unwrap().unwrap();
    assert!(client.recv_frame().await.is_none(), "closed after Close");
    assert!(reader.next().await.is_none());
}

#[tokio::test]
async fn first_frame_other_than_the_login_push_fails_the_handshake() {
    let (server_io, client_io) = tokio::io::duplex(DUPLEX_BUF);
    let conn = TcpConn::new(
        CipherKey::from_facts(),
        limits(),
        Arc::new(ManualClock::new(0)),
    );
    let accept = tokio::spawn(conn.accept(server_io, &mut SmallRng::seed_from_u64(1)));
    let mut client = Client::new(client_io);
    client.send_cipher(&encode(&keepalive(1))).await;
    let err = accept.await.unwrap().expect_err("handshake refused");
    assert!(
        matches!(err, ConnError::HandshakeExpected { opcode: Some(0x80) }),
        "{err:?}"
    );
    assert_eq!(err.violation(), Some(PeerViolation::UnexpectedMessage));
    assert!(
        client.recv_frame().await.is_none(),
        "no nonce frame, closed"
    );
}

#[tokio::test]
async fn plain_frame_is_type_1_without_cipher() {
    let (mut client, _reader, writer) = connect().await;
    let sender = writer.sender();
    tokio::spawn(writer.run());
    let msg = TcpMessage::PartyMemberMpUpdate(PartyMemberMpUpdate {
        character_id: 5,
        max_mp: 100,
        mp: 50,
        need_equip_repair: 0,
        need_weapon_repair: 0,
    });
    sender
        .try_send(OutboundTcp::Message {
            msg: msg.clone(),
            framing: Framing::from_fact(constants::TCP_FRAME_TYPE_PARTY_MEMBER_MP_UPDATE),
        })
        .unwrap();
    let frame = client.recv_frame().await.unwrap();
    assert_eq!(frame.frame_type, FrameType::Plain);
    assert_eq!(
        frame.frame_type.to_byte(),
        u8::try_from(facts::TCP_FRAME_TYPE_PLAIN).unwrap()
    );
    assert_eq!(
        frame.payload.as_ref(),
        encode(&msg).as_slice(),
        "neither encrypted nor compressed"
    );
}

// covers: tcp:0x04:zlib_envelope_s2c
#[tokio::test]
async fn compressed_framing_wraps_large_messages_and_ciphers_small_ones() {
    let (mut client, _reader, writer) = connect().await;
    let sender = writer.sender();
    tokio::spawn(writer.run());

    let large = encode(&large_chat());
    assert!(large.len() >= usize::try_from(facts::TCP_ZLIB_SERVER_SEND_MIN_BODY).unwrap());
    sender
        .try_send(OutboundTcp::Message {
            msg: large_chat(),
            framing: Framing::Compressed,
        })
        .unwrap();
    let frame = client.recv_frame().await.unwrap();
    assert_eq!(
        frame.frame_type,
        FrameType::Plain,
        "compressed frames are type 1"
    );
    let payload = frame.payload.as_ref();
    assert_eq!(i64::from(payload[0]), facts::TCP_ZLIB_OPCODE);
    let len = usize::from(u16::from_le_bytes([payload[1], payload[2]]));
    assert_eq!(len, large.len());
    assert_eq!(ro_zlib::decompress(&payload[3..], len).unwrap(), large);
    assert_eq!(payload, wrap_compressed(&large).unwrap().payload.as_ref());

    // Below the threshold the message leaves as a cipher frame, like the client's send path.
    sender
        .try_send(OutboundTcp::Message {
            msg: pong(),
            framing: Framing::Compressed,
        })
        .unwrap();
    let frame = client.recv_frame().await.unwrap();
    assert_eq!(frame.frame_type, FrameType::Cipher);
    assert_eq!(client.open(&frame), encode(&pong()));
}

/// `tcp.zlib.client_send_min_body`: the smallest payload the client compresses.
fn client_threshold() -> usize {
    usize::try_from(facts::TCP_ZLIB_CLIENT_SEND_MIN_BODY).unwrap()
}

/// A c2s chat message whose payload is exactly `len` bytes (opcode, sub-opcode, u16 length, text).
fn chat_of_len(len: usize) -> TcpMessage {
    let msg = TcpMessage::ChatSaySend(ChatSaySend {
        message: "x".repeat(len - 4).as_str().into(),
    });
    assert_eq!(encode(&msg).len(), len);
    msg
}

/// A c2s envelope as the client builds it: header and zlib stream, `announced` as the length.
fn envelope(announced: u16, inflated: &[u8]) -> Vec<u8> {
    let mut payload = vec![u8::try_from(facts::TCP_ZLIB_OPCODE).unwrap()];
    payload.extend_from_slice(&announced.to_le_bytes());
    payload.extend_from_slice(&ro_zlib::compress_level6(inflated).unwrap());
    payload
}

// covers: tcp:0x04:zlib_envelope_c2s
#[tokio::test]
async fn compressed_c2s_message_is_delivered() {
    // K104: the client may compress; the type-1 envelope's inner payload is plaintext. The
    // smallest payload it compresses is the client's threshold.
    let (mut client, mut reader, _writer) = connect().await;
    let threshold = client_threshold();
    let envelope = wrap_compressed(&encode(&chat_of_len(threshold))).unwrap();
    client.send_frame(FrameType::Plain, &envelope.payload).await;
    client.send_cipher(&encode(&keepalive(4))).await;
    assert_eq!(
        reader.next().await.unwrap().unwrap(),
        chat_of_len(threshold)
    );
    assert_eq!(
        reader.next().await.unwrap().unwrap(),
        keepalive(4),
        "connection kept"
    );
}

#[tokio::test]
async fn zip_bomb_envelope_is_refused_as_malformed() {
    let bomb = vec![0u8; 60_000];
    // A stream that inflates far beyond the announced length: inflating stops one byte past it.
    let (mut client, mut reader, _writer) = connect().await;
    client
        .send_frame(FrameType::Plain, &envelope(200, &bomb))
        .await;
    let next = reader.next().await;
    let err = assert_fatal(&mut reader, next, PeerViolation::MalformedPacket).await;
    assert!(
        matches!(
            err,
            ConnError::Malformed {
                opcode: Some(0x04),
                ..
            }
        ),
        "{err:?}"
    );

    // An announced length above the inbound limit is refused before anything is inflated.
    let (mut client, mut reader, _writer) = connect().await;
    client
        .send_frame(FrameType::Plain, &envelope(60_000, &bomb))
        .await;
    let next = reader.next().await;
    let err = assert_fatal(&mut reader, next, PeerViolation::MalformedPacket).await;
    assert!(
        matches!(
            err,
            ConnError::Malformed {
                opcode: Some(0x04),
                ..
            }
        ),
        "{err:?}"
    );

    // An envelope inside an envelope.
    let (mut client, mut reader, _writer) = connect().await;
    let mut nested = vec![0u8; 120];
    nested[0] = u8::try_from(facts::TCP_ZLIB_OPCODE).unwrap();
    client
        .send_frame(FrameType::Plain, &envelope(120, &nested))
        .await;
    let next = reader.next().await;
    let err = assert_fatal(&mut reader, next, PeerViolation::MalformedPacket).await;
    assert!(
        matches!(
            err,
            ConnError::Malformed {
                source: DecodeError::NestingTooDeep { .. },
                ..
            }
        ),
        "{err:?}"
    );

    // A header cut short.
    let (mut client, mut reader, _writer) = connect().await;
    client.send_frame(FrameType::Plain, &[0x04, 0x10]).await;
    let next = reader.next().await;
    assert_fatal(&mut reader, next, PeerViolation::MalformedPacket).await;
}

#[tokio::test]
async fn compressed_c2s_message_below_the_client_threshold_is_refused() {
    // The client never compresses a payload shorter than its threshold: such an envelope is not
    // client output, so the unencrypted path does not take it.
    let (mut client, mut reader, _writer) = connect().await;
    let short = encode(&chat_of_len(client_threshold() - 1));
    let envelope = wrap_compressed(&short).unwrap();
    client.send_frame(FrameType::Plain, &envelope.payload).await;
    let next = reader.next().await;
    let err = assert_fatal(&mut reader, next, PeerViolation::MalformedPacket).await;
    assert!(
        matches!(
            err,
            ConnError::Malformed {
                opcode: Some(0x04),
                source: DecodeError::NonCanonical { .. },
            }
        ),
        "{err:?}"
    );
}

#[tokio::test]
async fn plain_c2s_frame_other_than_the_envelope_stays_fatal() {
    // Any other type-1 frame would skip the cipher.
    let (mut client, mut reader, _writer) = connect().await;
    client
        .send_frame(FrameType::Plain, &encode(&keepalive(4)))
        .await;
    let next = reader.next().await;
    let err = assert_fatal(&mut reader, next, PeerViolation::UnexpectedMessage).await;
    assert!(
        matches!(err, ConnError::UnexpectedPlain { opcode: Some(0x80) }),
        "{err:?}"
    );

    // The client forces type 1 for every envelope: one inside a cipher frame is refused.
    let (mut client, mut reader, _writer) = connect().await;
    let envelope = wrap_compressed(&encode(&keepalive(3))).unwrap();
    client.send_cipher(&envelope.payload).await;
    let next = reader.next().await;
    let err = assert_fatal(&mut reader, next, PeerViolation::UnexpectedMessage).await;
    assert!(matches!(err, ConnError::UnexpectedCompressed), "{err:?}");
}

#[test]
fn message_without_a_codec_is_our_gap_not_a_violation() {
    let err = ConnError::NoCodec {
        opcode: 0x01,
        sub: None,
    };
    assert!(!err.is_fatal());
    assert_eq!(err.violation(), None);
}

#[tokio::test]
async fn unknown_c2s_opcode_is_reported_and_the_connection_kept() {
    // K91 (3): UnknownOpcode violation, frame dropped, connection kept.
    let (mut client, mut reader, _writer) = connect().await;
    client.send_cipher(&[0xEE, 0x01, 0x02]).await;
    client.send_cipher(&encode(&keepalive(5))).await;
    match reader.next().await {
        Some(Err(err)) => {
            assert!(
                matches!(err, ConnError::UnknownOpcode { opcode: 0xEE, .. }),
                "{err:?}"
            );
            assert!(!err.is_fatal());
            assert_eq!(err.violation(), Some(PeerViolation::UnknownOpcode));
        }
        other => panic!("{other:?}"),
    }
    match reader.next().await {
        Some(Ok(msg)) => assert_eq!(msg, keepalive(5)),
        other => panic!("{other:?}"),
    }
}

/// G-Q-63: the plaintext of a frame that does not decode stays readable until the next call, for
/// the development wire log; a message, or a frame refused before the decoder, leaves none.
#[tokio::test]
async fn a_frame_that_does_not_decode_leaves_its_plaintext() {
    let (mut client, mut reader, _writer) = connect().await;
    assert_eq!(reader.refused_payload(), None, "before the first frame");
    // A sub-opcode the catalog does not model: dropped, the connection kept.
    client.send_cipher(&[0x05, 0x02, 0xaa]).await;
    client.send_cipher(&encode(&keepalive(5))).await;
    let next = reader.next().await;
    assert!(
        matches!(
            next,
            Some(Err(ConnError::UnknownOpcode {
                opcode: 0x05,
                sub: Some(0x02)
            }))
        ),
        "{next:?}"
    );
    assert_eq!(reader.refused_payload(), Some(&[0x05, 0x02, 0xaa][..]));
    assert_eq!(reader.next().await.unwrap().unwrap(), keepalive(5));
    assert_eq!(reader.refused_payload(), None, "a message leaves none");

    // Inside a compression envelope: the inflated payload.
    let inner = vec![0xEE; client_threshold()];
    client
        .send_frame(
            FrameType::Plain,
            &envelope(u16::try_from(inner.len()).unwrap(), &inner),
        )
        .await;
    let next = reader.next().await;
    assert!(
        matches!(
            next,
            Some(Err(ConnError::UnknownOpcode { opcode: 0xEE, .. }))
        ),
        "{next:?}"
    );
    assert_eq!(reader.refused_payload(), Some(&inner[..]));

    // A known message whose bytes do not decode: fatal, its plaintext readable before the end.
    client.send_cipher(&[0x05, 0x01, 0xff]).await;
    let next = reader.next().await;
    assert_eq!(reader.refused_payload(), Some(&[0x05, 0x01, 0xff][..]));
    assert_fatal(&mut reader, next, PeerViolation::MalformedPacket).await;
    assert_eq!(
        reader.refused_payload(),
        None,
        "the ended reader leaves none"
    );

    // An envelope that does not inflate: nothing reached the decoder.
    let (mut client, mut reader, _writer) = connect().await;
    client.send_frame(FrameType::Plain, &[0x04, 0x10]).await;
    let next = reader.next().await;
    assert_eq!(reader.refused_payload(), None);
    assert_fatal(&mut reader, next, PeerViolation::MalformedPacket).await;

    // A plain frame other than the envelope is refused before the decoder too.
    let (mut client, mut reader, _writer) = connect().await;
    client
        .send_frame(FrameType::Plain, &encode(&keepalive(4)))
        .await;
    let next = reader.next().await;
    assert_eq!(reader.refused_payload(), None);
    assert_fatal(&mut reader, next, PeerViolation::UnexpectedMessage).await;
}

#[tokio::test]
async fn flooding_client_is_rate_limited_then_dropped() {
    let clock = Arc::new(ManualClock::new(0));
    let mut l = limits();
    l.inbound = RateLimit {
        packets_per_s: NonZeroU32::new(2).unwrap(),
        bytes_per_s: NonZeroU32::new(1_000_000).unwrap(),
        burst: NonZeroU32::new(3).unwrap(),
        flood_grace_ms: NonZeroU32::new(1000).unwrap(),
    };
    let (mut client, mut reader, _writer) = connect_with(l, clock.clone(), DUPLEX_BUF).await;
    // The 0x79 of the handshake took one token: 2 of the burst of 3 are left.
    for i in 0..8 {
        client.send_cipher(&encode(&keepalive(i))).await;
    }
    for i in 0..2 {
        assert_eq!(reader.next().await.unwrap().unwrap(), keepalive(i));
    }
    // Over the limit: the frame is dropped with a violation, the connection stays.
    let err = reader.next().await.unwrap().unwrap_err();
    assert!(matches!(err, ConnError::RateLimited), "{err:?}");
    assert!(!err.is_fatal());
    assert_eq!(err.violation(), Some(PeerViolation::FloodRate));

    // 500 ms later one token has come back: one frame passes, the next is dropped again.
    clock.advance(Duration::from_millis(500));
    assert_eq!(reader.next().await.unwrap().unwrap(), keepalive(3));
    assert!(matches!(
        reader.next().await,
        Some(Err(ConnError::RateLimited))
    ));

    // Still flooding a grace period after the first drop: the connection is dropped.
    clock.advance(Duration::from_millis(500));
    assert_eq!(reader.next().await.unwrap().unwrap(), keepalive(5));
    let next = reader.next().await;
    let err = assert_fatal(&mut reader, next, PeerViolation::FloodRate).await;
    assert!(matches!(err, ConnError::Flood), "{err:?}");
}

#[tokio::test]
async fn short_burst_after_a_quiet_grace_period_is_not_dropped() {
    let clock = Arc::new(ManualClock::new(0));
    let mut l = limits();
    l.inbound = RateLimit {
        packets_per_s: NonZeroU32::new(1).unwrap(),
        bytes_per_s: NonZeroU32::new(1_000_000).unwrap(),
        burst: NonZeroU32::new(2).unwrap(),
        flood_grace_ms: NonZeroU32::new(1000).unwrap(),
    };
    let (mut client, mut reader, _writer) = connect_with(l, clock.clone(), DUPLEX_BUF).await;
    for i in 0..4 {
        client.send_cipher(&encode(&keepalive(i))).await;
    }
    assert_eq!(reader.next().await.unwrap().unwrap(), keepalive(0));
    assert!(matches!(
        reader.next().await,
        Some(Err(ConnError::RateLimited))
    ));
    // Quiet for longer than the grace period: the episode is over, a new drop starts a new one.
    clock.advance(Duration::from_millis(1500));
    assert_eq!(reader.next().await.unwrap().unwrap(), keepalive(2));
    assert!(matches!(
        reader.next().await,
        Some(Err(ConnError::RateLimited))
    ));
}

#[tokio::test]
async fn byte_rate_is_limited_too() {
    let clock = Arc::new(ManualClock::new(0));
    let mut l = limits();
    // Room for the 8 byte 0x79 frame and one 17 byte keepalive frame, not for a second one.
    l.max_payload_len = 16;
    l.inbound.bytes_per_s = NonZeroU32::new(30).unwrap();
    let (mut client, mut reader, _writer) = connect_with(l, clock, DUPLEX_BUF).await;
    client.send_cipher(&encode(&keepalive(1))).await;
    client.send_cipher(&encode(&keepalive(2))).await;
    assert_eq!(reader.next().await.unwrap().unwrap(), keepalive(1));
    assert!(matches!(
        reader.next().await,
        Some(Err(ConnError::RateLimited))
    ));
}

#[tokio::test]
async fn slow_consumer_is_dropped_when_outbound_is_full() {
    let mut l = limits();
    l.outbound_queue = NonZeroUsize::new(2).unwrap();
    let (mut client, mut reader, writer) =
        connect_with(l, Arc::new(ManualClock::new(0)), DUPLEX_BUF).await;
    let sender = writer.sender();
    // The writer task is not running yet: nothing drains the queue.
    let msg = || OutboundTcp::Message {
        msg: pong(),
        framing: Framing::Cipher,
    };
    sender.try_send(msg()).unwrap();
    sender.try_send(msg()).unwrap();
    assert_eq!(sender.try_send(msg()), Err(SendError::SlowConsumer));
    assert!(sender.is_closed());
    assert_eq!(sender.try_send(msg()), Err(SendError::Closed));

    // The connection is closed in both directions.
    assert!(reader.next().await.is_none());
    writer.run().await.unwrap();
    assert!(
        client.recv_frame().await.is_none(),
        "nothing written after the close"
    );
}

#[tokio::test]
async fn writer_blocked_by_a_peer_that_does_not_read_ends_on_slow_consumer() {
    let mut l = limits();
    l.outbound_queue = NonZeroUsize::new(1).unwrap();
    // A tiny duplex buffer: the writer blocks on the first large frame.
    let (_client, mut reader, writer) = connect_with(l, Arc::new(ManualClock::new(0)), 64).await;
    let sender = writer.sender();
    let writing = tokio::spawn(writer.run());
    let mut refused = None;
    for _ in 0..16 {
        match sender.try_send(OutboundTcp::Message {
            msg: large_chat(),
            framing: Framing::Plain,
        }) {
            Ok(()) => tokio::task::yield_now().await,
            Err(e) => {
                refused = Some(e);
                break;
            }
        }
    }
    assert_eq!(refused, Some(SendError::SlowConsumer));
    writing.await.unwrap().unwrap();
    assert!(reader.next().await.is_none());
}

#[tokio::test]
async fn writer_ends_when_every_sender_is_dropped() {
    let (mut client, _reader, writer) = connect().await;
    let sender = writer.sender();
    let writing = tokio::spawn(writer.run());
    drop(sender);
    writing.await.unwrap().unwrap();
    assert!(client.recv_frame().await.is_none());
}

#[tokio::test]
async fn malformed_payload_closes_with_violation_not_panic() {
    // A zero-length frame: decode_tcp refuses it.
    let (mut client, mut reader, _writer) = connect().await;
    client.send_cipher(&[]).await;
    let next = reader.next().await;
    let err = assert_fatal(&mut reader, next, PeerViolation::MalformedPacket).await;
    assert!(
        matches!(err, ConnError::Malformed { opcode: None, .. }),
        "{err:?}"
    );

    // A known message cut short.
    let (mut client, mut reader, _writer) = connect().await;
    let mut short = encode(&keepalive(9));
    short.truncate(short.len() - 3);
    client.send_cipher(&short).await;
    let next = reader.next().await;
    let err = assert_fatal(&mut reader, next, PeerViolation::MalformedPacket).await;
    assert!(
        matches!(
            err,
            ConnError::Malformed {
                opcode: Some(0x80),
                ..
            }
        ),
        "{err:?}"
    );

    // Garbage instead of a frame.
    let (mut client, mut reader, _writer) = connect().await;
    client.send_raw(&[0xDE, 0xAD, 0xBE, 0xEF]).await;
    let next = reader.next().await;
    assert_fatal(&mut reader, next, PeerViolation::MalformedPacket).await;

    // A length above the inbound limit.
    let (mut client, mut reader, _writer) = connect().await;
    client.send_raw(&[0x74, 0x19, 0xFF, 0xFF]).await;
    let next = reader.next().await;
    assert_fatal(&mut reader, next, PeerViolation::MalformedPacket).await;
}

#[tokio::test]
async fn peer_closing_mid_frame_is_an_error_without_violation() {
    let (mut client, mut reader, _writer) = connect().await;
    client.send_raw(&[0x74, 0x19, 0x05]).await;
    drop(client);
    match reader.next().await {
        Some(Err(err)) => {
            assert!(err.is_fatal());
            assert_eq!(err.violation(), None, "{err:?}");
        }
        other => panic!("{other:?}"),
    }
    assert!(reader.next().await.is_none());
}

#[tokio::test]
async fn peer_closing_between_frames_ends_the_reader() {
    let (client, mut reader, _writer) = connect().await;
    drop(client);
    assert!(reader.next().await.is_none());
}

#[test]
fn limits_validation_requires_room_for_one_largest_frame() {
    let mut l = limits();
    assert!(l.validate().is_ok());
    l.inbound.bytes_per_s = NonZeroU32::new(u32::from(l.max_payload_len)).unwrap();
    assert!(
        l.validate().is_err(),
        "a frame of max_payload_len would never pass"
    );
    assert!(TcpLimits::default().validate().is_ok());
}

#[test]
fn zero_flood_grace_is_refused_by_the_config() {
    let parsed = serde_json::from_str::<TcpLimits>(r#"{"inbound": {"flood_grace_ms": 0}}"#);
    assert!(parsed.is_err());
}

#[test]
fn limits_deserialize_with_defaults_and_refuse_unknown_fields() {
    let parsed: TcpLimits = serde_json::from_str(r#"{"max_payload_len": 2048}"#).unwrap();
    assert_eq!(parsed.max_payload_len, 2048);
    assert_eq!(parsed.inbound, TcpLimits::default().inbound);
    assert!(serde_json::from_str::<TcpLimits>(r#"{"max_payload": 1}"#).is_err());
}

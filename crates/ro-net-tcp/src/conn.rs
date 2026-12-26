//! One zone TCP connection (spec §7, §10): the nonce handshake, the inbound reader with its rate
//! limit and the outbound writer task behind a bounded queue.
//!
//! Handshake (catalog `tcp.cipher.*`): the client opens with c2s 0x79 (`login_push`, one byte, sent
//! before the cipher exists, so a plain type-0 frame); the server answers with the nonce frame
//! (`tcp.cipher.nonce_opcode`) and from then on both directions encrypt every type-0 frame with the
//! session cipher (`tcp.cipher.start = after-nonce-frame`). The order c2s 0x79, then the nonce frame,
//! holds in every captured session (fact comment of `tcp.cipher.start`; tcp-frames.jsonl records
//! #1074/#1075 and their two siblings) and is what the client expects: its 0x79 sender schedules a
//! retry until the 0x78 answer arrives (prototype `docs/pcap-c2s-parser-spec.md`, 0x79 at
//! 0x145653970). The server therefore waits for 0x79 before it sends the nonce frame.
//!
//! Inbound ([`TcpReader`]): frames are rate limited (spec §10), type-0 frames are decrypted and
//! decoded with `decode_tcp(Dir::C2S, ..)`. The only type-1 frame accepted is the compression
//! envelope (K104): the client compresses from the plaintext and forces type 1 (catalog
//! `zlib_envelope_c2s`, client 0x1456CA3A0), so its inner payload is not encrypted, exactly as in
//! the s2c envelope. It is inflated within bounded limits and its inner message is handled like any
//! other, and every accepted one is logged at `info` (inner opcode and sizes only). Any other
//! type-1 frame is refused, so the cipher cannot be bypassed, and so is an envelope inside a cipher
//! frame, which the client never sends. Errors carry the violation they stand for
//! ([`ConnError::violation`]); the caller records it (R-SEC-3), because this crate knows no game
//! types (R-ARCH-5). [`ConnError::is_fatal`] says whether the connection ends.
//!
//! Outbound ([`TcpWriter`]): the entity writes its message (R-PROTO-6) into an [`OutboundTcp`]; the
//! writer task encodes it, applies the framing of its catalog frame kind (K94 P3) and writes the
//! frame. The queue is bounded; a full queue is a slow consumer and closes the connection (spec
//! §10), because a TCP frame cannot be dropped without breaking the stream.
//!
//! Logging (R-LOG-3, target prefix `tcp`): lifecycle at `debug`, never a payload byte (R-SEC-1: a
//! decrypted c2s 0x01 holds the SessionKey). The plaintext of a frame that did not decode is kept
//! for the caller ([`TcpReader::refused_payload`]) so that the development wire log can write it
//! (G-Q-63) under the catalog's `secret` marks; this crate never logs it.

use std::future::Future;
use std::io;
use std::num::NonZeroUsize;
use std::sync::Arc;

use bytes::BytesMut;
use ro_protocol::{DecodeError, Dir, EncodeError, TcpMessage, decode_tcp, facts};
use ro_util::Clock;
use serde::Deserialize;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::mpsc;
use tokio::sync::mpsc::error::TrySendError;
use tokio_util::codec::Decoder;
use tokio_util::sync::CancellationToken;

use crate::compress::{
    CompressError, ZLIB_OPCODE, should_compress, unwrap_compressed, wrap_compressed,
};
use crate::frame::write_frame;
use crate::{
    CipherKey, FRAME_OVERHEAD, Frame, FrameCodec, FrameError, FrameType, Nonce, SessionCipher,
    fact_is, nonce_frame,
};
use ro_util::{RateLimit, RateLimiter, RateVerdict};

const _: () = assert!(
    fact_is(facts::TCP_CIPHER_START, "after-nonce-frame"),
    "the session cipher starts after the nonce frame"
);
const _: () = assert!(
    facts::TCP_CIPHER_NONCE_FRAME_BEFORE_START,
    "the nonce frame itself is not encrypted with the session cipher"
);

/// Initial size of the read buffer; the frame codec grows it up to the inbound limit.
const READ_BUF_LEN: usize = 4096;

type BoxRead = Box<dyn AsyncRead + Send + Unpin>;
type BoxWrite = Box<dyn AsyncWrite + Send + Unpin>;

/// How an s2c message leaves (K94 P3). Each message's kind is the catalog constant
/// `ro_protocol::constants::TCP_FRAME_TYPE_<MESSAGE>`; callers take it from there with
/// [`Framing::from_fact`], never choose it ad hoc.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Framing {
    /// Type 0, encrypted with the session cipher.
    Cipher,
    /// Type 1, neither encrypted nor compressed (server broadcasts such as 0x08).
    Plain,
    /// The compression envelope (type 1) from `tcp.zlib.server_send_min_body` up, a cipher frame
    /// below it.
    Compressed,
}

impl Framing {
    /// The framing of a catalog frame kind (`cipher`, `plain` or `compressed`), `None` for another.
    #[must_use]
    pub const fn try_from_fact(kind: &str) -> Option<Self> {
        if fact_is(kind, "cipher") {
            Some(Self::Cipher)
        } else if fact_is(kind, "plain") {
            Some(Self::Plain)
        } else if fact_is(kind, "compressed") {
            Some(Self::Compressed)
        } else {
            None
        }
    }

    /// The framing of a catalog frame kind. Meant for `const` items
    /// (`const F: Framing = Framing::from_fact(constants::TCP_FRAME_TYPE_PONG);`), where an unknown
    /// kind fails the build; `ro-codegen` checks that every constant holds one of the three kinds.
    #[must_use]
    pub const fn from_fact(kind: &str) -> Self {
        let parsed = Self::try_from_fact(kind);
        assert!(parsed.is_some(), "unknown frame kind");
        match parsed {
            Some(framing) => framing,
            // Unreachable after the assert above.
            None => Self::Cipher,
        }
    }
}

/// One item of the outbound queue.
#[derive(Debug, Clone, PartialEq)]
#[allow(
    clippy::large_enum_variant,
    reason = "the message is moved once through the queue; boxing would allocate per message"
)]
pub enum OutboundTcp {
    /// Encode `msg` and send it with `framing`.
    Message {
        /// The message, written by its entity (R-PROTO-6).
        msg: TcpMessage,
        /// Its catalog frame kind.
        framing: Framing,
    },
    /// Send what is queued before this item, then close the connection.
    Close,
}

/// Limits of one connection (config). Defaults are guessed (docs/phase-1/guessed-values.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TcpLimits {
    /// Largest c2s payload accepted; a longer frame is refused before its bytes are buffered.
    pub max_payload_len: u16,
    /// Inbound rate limit.
    pub inbound: RateLimit,
    /// Capacity of the outbound queue.
    pub outbound_queue: NonZeroUsize,
}

/// Guessed: about three times the largest c2s payload of the captures (1260 bytes, 0x01 login).
const DEFAULT_MAX_PAYLOAD_LEN: u16 = 4096;
/// Guessed: room for the login burst and several ticks of broadcasts.
const DEFAULT_OUTBOUND_QUEUE: NonZeroUsize = match NonZeroUsize::new(1024) {
    Some(v) => v,
    None => NonZeroUsize::MIN,
};

impl Default for TcpLimits {
    fn default() -> Self {
        Self {
            max_payload_len: DEFAULT_MAX_PAYLOAD_LEN,
            inbound: RateLimit::default(),
            outbound_queue: DEFAULT_OUTBOUND_QUEUE,
        }
    }
}

/// Limits that cannot work together.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LimitsError {
    /// `max_payload_len` is zero: every frame would be refused.
    #[error("tcp max_payload_len is zero")]
    ZeroPayloadLimit,
    /// The byte bucket cannot hold one frame of `max_payload_len`, which would never pass.
    #[error("tcp bytes_per_s {bytes_per_s} is below the largest frame of {largest_frame} bytes")]
    ByteRateBelowFrame {
        /// Configured bytes per second (the byte bucket size).
        bytes_per_s: u32,
        /// `max_payload_len` plus the frame overhead.
        largest_frame: usize,
    },
}

impl TcpLimits {
    /// Checks that the limits admit the largest frame they allow. Call once at boot.
    ///
    /// # Errors
    /// [`LimitsError`] for limits that cannot work together.
    pub fn validate(&self) -> Result<(), LimitsError> {
        if self.max_payload_len == 0 {
            return Err(LimitsError::ZeroPayloadLimit);
        }
        let largest_frame = usize::from(self.max_payload_len).saturating_add(FRAME_OVERHEAD);
        let bytes_per_s = self.inbound.bytes_per_s.get();
        if usize::try_from(bytes_per_s).unwrap_or(usize::MAX) < largest_frame {
            return Err(LimitsError::ByteRateBelowFrame {
                bytes_per_s,
                largest_frame,
            });
        }
        Ok(())
    }
}

/// The violation an inbound error stands for; the caller maps it to `ViolationKind` of the same
/// name and records it (R-SEC-3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PeerViolation {
    /// Bytes that are not a valid frame or message.
    MalformedPacket,
    /// A c2s opcode without a known layout (K91 (3)).
    UnknownOpcode,
    /// The inbound rate was exceeded (spec §10).
    FloodRate,
    /// A well-formed frame the client never sends: a plain frame other than the envelope, an
    /// envelope in a cipher frame, or a first frame other than the handshake.
    UnexpectedMessage,
}

/// Why a frame was refused or the connection failed.
#[derive(Debug, thiserror::Error)]
pub enum ConnError {
    /// The stream is not a valid frame sequence, or it ended inside a frame.
    #[error("framing: {0}")]
    Frame(#[from] FrameError),
    /// Reading or writing the socket failed.
    #[error("tcp io: {0}")]
    Io(#[from] io::Error),
    /// The first frame was not the c2s login push (0x79).
    #[error("handshake: first frame has opcode {opcode:#04x?}, not the login push")]
    HandshakeExpected {
        /// Opcode of the first frame (`None` for an empty payload).
        opcode: Option<u8>,
    },
    /// A compression envelope inside a cipher frame: the client forces type 1 for every envelope
    /// (`tcp.frame.type_plain`, client 0x1456CA530).
    #[error("compression envelope in a cipher frame")]
    UnexpectedCompressed,
    /// A plain (type 1) c2s frame other than the compression envelope, which would skip the cipher.
    #[error("plain c2s frame with opcode {opcode:#04x?}")]
    UnexpectedPlain {
        /// The plaintext opcode.
        opcode: Option<u8>,
    },
    /// A c2s opcode or sub-opcode without a layout; the frame is dropped, the connection kept (K91).
    #[error("unknown c2s opcode {opcode:#04x}, sub-opcode {sub:?}")]
    UnknownOpcode {
        /// The opcode.
        opcode: u8,
        /// The sub-opcode, when the opcode has sub-opcodes.
        sub: Option<u8>,
    },
    /// A c2s message the catalog knows whose layout has a type that is not resolved yet, so no
    /// codec exists. Our gap, not the client's fault: no violation; the frame is dropped and the
    /// connection kept.
    #[error("c2s opcode {opcode:#04x}, sub-opcode {sub:?} has no codec yet")]
    NoCodec {
        /// The opcode.
        opcode: u8,
        /// The sub-opcode, when the opcode has sub-opcodes.
        sub: Option<u8>,
    },
    /// A known message whose bytes do not decode, or an envelope that does not inflate.
    #[error("malformed c2s payload with opcode {opcode:#04x?}: {source}")]
    Malformed {
        /// The opcode (`None` for an empty payload).
        opcode: Option<u8>,
        /// What the decoder reported: field paths and scalar values such as lengths, counts or a
        /// rejected enum or bool value; never payload bytes or text.
        #[source]
        source: DecodeError,
    },
    /// Over the inbound rate: the frame is dropped, the connection kept.
    #[error("inbound rate exceeded, frame dropped")]
    RateLimited,
    /// Over the inbound rate for longer than the grace period: the connection is dropped.
    #[error("inbound rate exceeded for longer than the grace period")]
    Flood,
    /// An outbound message could not be encoded.
    #[error("encode: {0}")]
    Encode(#[from] EncodeError),
    /// An outbound message could not be compressed.
    #[error("compress: {0}")]
    Compress(#[from] CompressError),
    /// The compression task did not finish.
    #[error("compression task failed")]
    CompressTask,
}

impl ConnError {
    /// Whether the connection ends with this error. Only a dropped frame keeps it.
    #[must_use]
    pub const fn is_fatal(&self) -> bool {
        !matches!(
            self,
            Self::UnknownOpcode { .. } | Self::NoCodec { .. } | Self::RateLimited
        )
    }

    /// The violation of the client this error stands for; `None` for I/O and server-side errors.
    #[must_use]
    pub const fn violation(&self) -> Option<PeerViolation> {
        match self {
            Self::Frame(FrameError::Io(_) | FrameError::PayloadTooLarge { .. })
            | Self::Io(_)
            | Self::Encode(_)
            | Self::Compress(_)
            | Self::CompressTask
            | Self::NoCodec { .. } => None,
            Self::Frame(_) | Self::Malformed { .. } => Some(PeerViolation::MalformedPacket),
            Self::HandshakeExpected { .. }
            | Self::UnexpectedCompressed
            | Self::UnexpectedPlain { .. } => Some(PeerViolation::UnexpectedMessage),
            Self::UnknownOpcode { .. } => Some(PeerViolation::UnknownOpcode),
            Self::RateLimited | Self::Flood => Some(PeerViolation::FloodRate),
        }
    }
}

/// Why an outbound item was not queued.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SendError {
    /// The queue was full: the client does not read fast enough. The connection is now closing.
    #[error("outbound queue full, connection closed")]
    SlowConsumer,
    /// The connection is closed.
    #[error("connection closed")]
    Closed,
}

/// The sending side of a connection's outbound queue. Never waits (R-ARCH-1: the tick uses it).
#[derive(Debug, Clone)]
pub struct TcpSender {
    tx: mpsc::Sender<OutboundTcp>,
    closed: CancellationToken,
}

impl TcpSender {
    /// Queues `item`. A full queue closes the connection (spec §10).
    ///
    /// # Errors
    /// [`SendError::SlowConsumer`] when the queue was full, [`SendError::Closed`] once the
    /// connection is closed.
    pub fn try_send(&self, item: OutboundTcp) -> Result<(), SendError> {
        if self.closed.is_cancelled() {
            return Err(SendError::Closed);
        }
        match self.tx.try_send(item) {
            Ok(()) => Ok(()),
            Err(TrySendError::Full(_)) => {
                tracing::debug!("outbound queue full, closing the slow consumer");
                self.closed.cancel();
                Err(SendError::SlowConsumer)
            }
            Err(TrySendError::Closed(_)) => Err(SendError::Closed),
        }
    }

    /// A sender whose queue the caller reads in place of a [`TcpWriter`]: no stream, no handshake and
    /// no cipher. A full queue closes the connection as it does for a client. Measurement and test
    /// support (`tools/ro-bench`); a real connection's sender comes from [`TcpConn::accept`].
    #[doc(hidden)]
    #[must_use]
    pub fn unattached(capacity: NonZeroUsize) -> (Self, mpsc::Receiver<OutboundTcp>) {
        let (tx, rx) = mpsc::channel(capacity.get());
        let closed = CancellationToken::new();
        (Self { tx, closed }, rx)
    }

    /// Items waiting in the outbound queue (for the queue-depth metric, spec §10).
    #[must_use]
    pub fn queued(&self) -> usize {
        self.tx.max_capacity().saturating_sub(self.tx.capacity())
    }

    /// Whether the connection is closed or closing.
    #[must_use]
    pub fn is_closed(&self) -> bool {
        self.closed.is_cancelled() || self.tx.is_closed()
    }

    /// Closes the connection at once, dropping what is still queued.
    pub fn close(&self) {
        self.closed.cancel();
    }
}

/// Per-server connection settings; [`TcpConn::accept`] opens one connection with them.
pub struct TcpConn {
    key: CipherKey,
    limits: TcpLimits,
    clock: Arc<dyn Clock>,
}

impl std::fmt::Debug for TcpConn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TcpConn")
            .field("limits", &self.limits)
            .finish_non_exhaustive()
    }
}

impl TcpConn {
    /// Settings for every connection of a server. `key` is built once per server
    /// ([`CipherKey::from_facts`]), not per connection.
    #[must_use]
    pub fn new(key: CipherKey, limits: TcpLimits, clock: Arc<dyn Clock>) -> Self {
        Self { key, limits, clock }
    }

    /// Runs the handshake on `stream`: waits for c2s 0x79, sends the nonce frame (nonce from the
    /// injected `rng`, R-ARCH-8) and starts the cipher. The nonce is drawn before the returned
    /// future starts, so the future holds neither `self` nor `rng` and can be spawned.
    ///
    /// # Errors
    /// The future fails with [`ConnError`] when the first frame is not 0x79 or the socket fails;
    /// the stream is then closed.
    pub fn accept<S, R>(
        &self,
        stream: S,
        rng: &mut R,
    ) -> impl Future<Output = Result<(TcpReader, TcpWriter), ConnError>> + Send + use<S, R>
    where
        S: AsyncRead + AsyncWrite + Send + 'static,
        R: rand::Rng,
    {
        let nonce = Nonce::generate(rng);
        let key = self.key.clone();
        let limits = self.limits;
        let clock = Arc::clone(&self.clock);
        handshake(stream, nonce, key, limits, clock)
    }
}

async fn handshake<S>(
    stream: S,
    nonce: Nonce,
    key: CipherKey,
    limits: TcpLimits,
    clock: Arc<dyn Clock>,
) -> Result<(TcpReader, TcpWriter), ConnError>
where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    let (read, write) = tokio::io::split(stream);
    let closed = CancellationToken::new();
    let cipher = SessionCipher::new(&key, &nonce);
    let mut reader = TcpReader {
        io: Box::new(read),
        buf: BytesMut::with_capacity(READ_BUF_LEN),
        codec: FrameCodec::new(limits.max_payload_len),
        cipher: cipher.clone(),
        limiter: RateLimiter::new(&limits.inbound, clock),
        plain: Vec::new(),
        refused: false,
        closed: closed.clone(),
        done: false,
    };
    let mut write: BoxWrite = Box::new(write);

    // Before the nonce frame the client has no cipher: its 0x79 is a plain type-0 frame.
    let first = match reader.read_frame().await {
        Some(frame) => frame?,
        None => return Err(ConnError::Io(io::ErrorKind::UnexpectedEof.into())),
    };
    if first.frame_type == FrameType::Plain
        || !matches!(
            decode_tcp(Dir::C2S, &first.payload),
            Ok(TcpMessage::LoginPush(_))
        )
    {
        return Err(ConnError::HandshakeExpected {
            opcode: first.payload.first().copied(),
        });
    }

    let nonce_frame = nonce_frame(&nonce);
    let mut wire = BytesMut::with_capacity(FRAME_OVERHEAD + nonce_frame.payload.len());
    write_frame(nonce_frame.frame_type, &nonce_frame.payload, &mut wire)?;
    write.write_all(&wire).await?;
    write.flush().await?;
    tracing::debug!("handshake done, cipher started");

    let (tx, rx) = mpsc::channel(limits.outbound_queue.get());
    let writer = TcpWriter {
        io: write,
        rx,
        sender: TcpSender {
            tx,
            closed: closed.clone(),
        },
        cipher,
        closed,
    };
    Ok((reader, writer))
}

/// Decodes a plaintext c2s payload that is not an envelope.
fn decode_c2s(payload: &[u8]) -> Result<TcpMessage, ConnError> {
    decode_tcp(Dir::C2S, payload).map_err(|source| match source {
        DecodeError::UnknownLayout { opcode, sub, .. } => ConnError::UnknownOpcode { opcode, sub },
        DecodeError::NoCodec { opcode, sub, .. } => ConnError::NoCodec { opcode, sub },
        source => ConnError::Malformed {
            opcode: payload.first().copied(),
            source,
        },
    })
}

/// The inbound side of a connection, owned by the endpoint's reader task (spec §10: I/O tasks
/// decode, the tick only drains).
pub struct TcpReader {
    io: BoxRead,
    buf: BytesMut,
    codec: FrameCodec,
    cipher: SessionCipher,
    limiter: RateLimiter,
    /// Reused buffer of the decrypted payload, or the inflated payload of an envelope (R-RUST-7).
    plain: Vec<u8>,
    /// The decoder refused `plain` in the last [`TcpReader::next`].
    refused: bool,
    closed: CancellationToken,
    done: bool,
}

impl std::fmt::Debug for TcpReader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TcpReader")
            .field("buffered", &self.buf.len())
            .field("limiter", &self.limiter)
            .field("done", &self.done)
            .finish_non_exhaustive()
    }
}

impl TcpReader {
    /// The next c2s message. `Some(Err(_))` reports a refused frame; after a fatal error
    /// ([`ConnError::is_fatal`]), and once the peer or the writer closed the connection, it returns
    /// `None`. Cancel-safe: no byte is lost when the future is dropped.
    pub async fn next(&mut self) -> Option<Result<TcpMessage, ConnError>> {
        self.refused = false;
        if self.done {
            return None;
        }
        let frame = match self.read_frame().await? {
            Ok(frame) => frame,
            Err(e) => return Some(Err(self.fail(e))),
        };
        let opened = self.open(&frame);
        Some(opened.map_err(|e| self.fail(e)))
    }

    /// The plaintext (opcode first) of the frame the last [`TcpReader::next`] refused because it
    /// did not decode: [`ConnError::UnknownOpcode`], [`ConnError::NoCodec`] or a
    /// [`ConnError::Malformed`] message of a decrypted frame or of an inflated envelope. `None`
    /// after a message, after any other error (a frame refused before the decoder, an envelope
    /// that does not inflate) and before the first frame. For the development wire log (G-Q-63):
    /// the caller copies it only while that log is on, and it may hold a credential (a malformed
    /// login), so it is written only under the catalog's `secret` marks.
    #[must_use]
    pub fn refused_payload(&self) -> Option<&[u8]> {
        self.refused.then_some(self.plain.as_slice())
    }

    /// Ends the reader (and the writer) when `e` is fatal.
    fn fail(&mut self, e: ConnError) -> ConnError {
        if e.is_fatal() {
            tracing::debug!(error = %e, "closing the connection");
            self.finish();
        }
        e
    }

    fn finish(&mut self) {
        self.done = true;
        self.closed.cancel();
    }

    /// Decrypts (type 0) or inflates (type-1 envelope) one frame and decodes its message.
    fn open(&mut self, frame: &Frame) -> Result<TcpMessage, ConnError> {
        match frame.frame_type {
            FrameType::Plain => self.open_envelope(&frame.payload),
            FrameType::Cipher => {
                self.plain.clear();
                self.plain.extend_from_slice(&frame.payload);
                self.cipher.apply(&mut self.plain);
                if self.plain.first() == Some(&ZLIB_OPCODE) {
                    return Err(ConnError::UnexpectedCompressed);
                }
                self.decode_plain()
            }
        }
    }

    /// Decodes `plain`; a refusal keeps it for [`TcpReader::refused_payload`].
    fn decode_plain(&mut self) -> Result<TcpMessage, ConnError> {
        let decoded = decode_c2s(&self.plain);
        self.refused = decoded.is_err();
        decoded
    }

    /// A type-1 frame: only the compression envelope is accepted (K104). Its inner payload is
    /// plaintext and at most as long as an inbound frame may be; it replaces `plain`.
    fn open_envelope(&mut self, payload: &[u8]) -> Result<TcpMessage, ConnError> {
        if payload.first() != Some(&ZLIB_OPCODE) {
            return Err(ConnError::UnexpectedPlain {
                opcode: payload.first().copied(),
            });
        }
        let limit = usize::from(self.codec.max_payload_len());
        let inner = unwrap_compressed(payload, limit).map_err(|source| ConnError::Malformed {
            opcode: Some(ZLIB_OPCODE),
            source,
        })?;
        // A client can send fifty a second.
        tracing::debug!(
            inner_opcode = inner.first().copied(),
            compressed_len = payload.len(),
            uncompressed_len = inner.len(),
            "compressed c2s frame accepted"
        );
        self.plain = inner;
        self.decode_plain()
    }

    /// The next frame within the rate limit; `None` once closed or at the end of the stream
    /// between two frames.
    async fn read_frame(&mut self) -> Option<Result<Frame, ConnError>> {
        loop {
            match self.codec.decode(&mut self.buf) {
                Ok(Some(frame)) => {
                    let wire_len = frame.payload.len().saturating_add(FRAME_OVERHEAD);
                    return Some(match self.limiter.check(wire_len) {
                        RateVerdict::Admit => Ok(frame),
                        RateVerdict::Drop => Err(ConnError::RateLimited),
                        RateVerdict::Close => Err(ConnError::Flood),
                    });
                }
                Ok(None) => {}
                Err(e) => return Some(Err(e.into())),
            }
            let read = tokio::select! {
                biased;
                () = self.closed.cancelled() => None,
                read = self.io.read_buf(&mut self.buf) => Some(read),
            };
            match read {
                None => {
                    self.done = true;
                    return None;
                }
                Some(Ok(0)) => {
                    // The peer closed: the writer stops too.
                    self.finish();
                    if self.buf.is_empty() {
                        return None;
                    }
                    let eof = io::Error::from(io::ErrorKind::UnexpectedEof);
                    return Some(Err(ConnError::Frame(FrameError::Io(eof))));
                }
                Some(Ok(_)) => {}
                Some(Err(e)) => return Some(Err(ConnError::Io(e))),
            }
        }
    }
}

/// The outbound side of a connection. Take its [`TcpSender`] with [`TcpWriter::sender`], then run
/// it in its own task with [`TcpWriter::run`].
pub struct TcpWriter {
    io: BoxWrite,
    rx: mpsc::Receiver<OutboundTcp>,
    sender: TcpSender,
    cipher: SessionCipher,
    closed: CancellationToken,
}

impl std::fmt::Debug for TcpWriter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TcpWriter")
            .field("queued", &self.rx.len())
            .finish_non_exhaustive()
    }
}

impl TcpWriter {
    /// A sender of the outbound queue.
    #[must_use]
    pub fn sender(&self) -> TcpSender {
        self.sender.clone()
    }

    /// Writes queued messages until [`OutboundTcp::Close`], until every sender is dropped, or until
    /// the connection is closed (slow consumer, reader end, [`TcpSender::close`]). Then shuts the
    /// stream down and closes the reader too.
    ///
    /// # Errors
    /// [`ConnError`] when a message cannot be encoded or compressed, or the socket fails.
    pub async fn run(self) -> Result<(), ConnError> {
        let Self {
            mut io,
            mut rx,
            sender,
            cipher,
            closed,
        } = self;
        // Only the senders handed out keep the queue open.
        drop(sender);
        let mut payload = Vec::new();
        let mut wire = BytesMut::new();
        let result = loop {
            let item = tokio::select! {
                biased;
                () = closed.cancelled() => None,
                item = rx.recv() => Some(item),
            };
            let Some(Some(OutboundTcp::Message { msg, framing })) = item else {
                break Ok(());
            };
            let written = tokio::select! {
                biased;
                () = closed.cancelled() => None,
                written = write_message(&mut io, &cipher, &msg, framing, &mut payload, &mut wire) => {
                    Some(written)
                }
            };
            match written {
                None => break Ok(()),
                Some(Ok(())) => {}
                Some(Err(e)) => break Err(e),
            }
        };
        closed.cancel();
        rx.close();
        if let Err(error) = io.shutdown().await {
            tracing::debug!(%error, "shutdown of the write side failed");
        }
        match &result {
            Ok(()) => tracing::debug!("connection closed"),
            Err(error) => tracing::debug!(%error, "connection closed by a write error"),
        }
        result
    }
}

/// Encodes `msg`, frames it per `framing` and writes the frame. `payload` and `wire` are reused
/// buffers (R-RUST-7).
async fn write_message(
    io: &mut BoxWrite,
    cipher: &SessionCipher,
    msg: &TcpMessage,
    framing: Framing,
    payload: &mut Vec<u8>,
    wire: &mut BytesMut,
) -> Result<(), ConnError> {
    payload.clear();
    wire.clear();
    msg.encode(payload)?;
    let opcode = payload.first().copied();
    let len = payload.len();
    match framing {
        Framing::Plain => write_frame(FrameType::Plain, payload, wire)?,
        Framing::Compressed if should_compress(payload.len()) => {
            // Compression is CPU work: off the async worker (R-RUST-6).
            let input = std::mem::take(payload);
            let (input, frame) = tokio::task::spawn_blocking(move || {
                let frame = wrap_compressed(&input);
                (input, frame)
            })
            .await
            .map_err(|_| ConnError::CompressTask)?;
            *payload = input;
            let frame = frame?;
            write_frame(frame.frame_type, &frame.payload, wire)?;
        }
        Framing::Cipher | Framing::Compressed => {
            cipher.apply(payload);
            write_frame(FrameType::Cipher, payload, wire)?;
        }
    }
    io.write_all(wire).await?;
    io.flush().await?;
    tracing::trace!(opcode, len, ?framing, "frame sent");
    Ok(())
}

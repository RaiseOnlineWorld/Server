//! Frame codec of the zone TCP stream (catalog `tcp.frame.*`): STX, len (u16le, counts the
//! payload), payload (opcode + body), type (u8), ETX.
//!
//! Decoding never trusts the peer (R-PROTO-7): bytes before STX, a wrong ETX and an unknown type
//! byte are errors, and a length above the inbound limit is refused before any buffer is reserved
//! for it. The caller closes the connection on every error. Payloads are split off the read buffer
//! without copying (R-RUST-7).

use bytes::{Buf, BufMut, Bytes, BytesMut};
use ro_protocol::facts;
use tokio_util::codec::{Decoder, Encoder};

use crate::{fact_is, fact_u8, fact_u16};

const _: () = assert!(
    fact_is(facts::TCP_FRAME_MARKER_BYTE_ORDER, "be"),
    "the markers are written with to_be_bytes"
);
const _: () = assert!(
    fact_is(facts::TCP_FRAME_LEN, "u16le"),
    "the length field is a u16le"
);
const _: () = assert!(
    fact_is(facts::TCP_FRAME_LEN_SCOPE, "payload"),
    "the length counts opcode and body only"
);

/// Start marker as it appears on the wire.
const STX: [u8; 2] = fact_u16(facts::TCP_FRAME_STX).to_be_bytes();
/// End marker as it appears on the wire.
const ETX: [u8; 2] = fact_u16(facts::TCP_FRAME_ETX).to_be_bytes();
const TYPE_CIPHER: u8 = fact_u8(facts::TCP_FRAME_TYPE_CIPHER);
const TYPE_PLAIN: u8 = fact_u8(facts::TCP_FRAME_TYPE_PLAIN);
const _: () = assert!(TYPE_CIPHER != TYPE_PLAIN, "the two frame types differ");

const LEN_FIELD_LEN: usize = size_of::<u16>();
const HEADER_LEN: usize = STX.len() + LEN_FIELD_LEN;
const TYPE_FIELD_LEN: usize = size_of::<u8>();
const TRAILER_LEN: usize = TYPE_FIELD_LEN + ETX.len();

/// Bytes a frame adds around its payload: STX, len, type and ETX.
pub const FRAME_OVERHEAD: usize = HEADER_LEN + TRAILER_LEN;

/// Type byte of a frame: whether its payload goes through the cipher once the cipher has started.
///
/// The three kinds of K94 P3 map onto two type bytes: cipher frames are [`FrameType::Cipher`];
/// plain uncompressed frames (server broadcasts such as 0x08) and compressed frames (opcode
/// `tcp.zlib.opcode` envelope, Task 18) are both [`FrameType::Plain`]. Which kind an opcode uses is
/// decided above this layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FrameType {
    /// `tcp.frame.type_cipher`: the payload is encrypted after the nonce frame.
    Cipher,
    /// `tcp.frame.type_plain`: never encrypted (compressed frames, server broadcasts).
    Plain,
}

impl FrameType {
    /// The type byte on the wire.
    #[must_use]
    pub const fn to_byte(self) -> u8 {
        match self {
            Self::Cipher => TYPE_CIPHER,
            Self::Plain => TYPE_PLAIN,
        }
    }

    /// The frame type of a wire byte; `None` for a byte the client never sends.
    #[must_use]
    pub const fn from_byte(byte: u8) -> Option<Self> {
        match byte {
            TYPE_CIPHER => Some(Self::Cipher),
            TYPE_PLAIN => Some(Self::Plain),
            _ => None,
        }
    }
}

/// One frame of the zone TCP stream.
///
/// `Debug` prints the type, the payload length and the first payload byte (the opcode; still
/// encrypted in a received cipher frame), never the payload: a decrypted c2s 0x01 holds the
/// SessionKey (R-SEC-1).
#[derive(Clone, PartialEq, Eq)]
pub struct Frame {
    /// The type byte.
    pub frame_type: FrameType,
    /// Opcode and body, as on the wire (still encrypted for a cipher frame).
    pub payload: Bytes,
}

impl std::fmt::Debug for Frame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Frame")
            .field("frame_type", &self.frame_type)
            .field("len", &self.payload.len())
            .field("opcode", &self.payload.first())
            .finish_non_exhaustive()
    }
}

/// Why a frame could not be decoded or encoded. Every decode error ends the connection.
#[derive(Debug, thiserror::Error)]
pub enum FrameError {
    /// The stream does not continue with the start marker: garbage or a lost frame boundary.
    #[error("bad start marker {found:02x?}")]
    BadStx {
        /// The two bytes found where STX belongs.
        found: [u8; 2],
    },
    /// The bytes after payload and type byte are not the end marker.
    #[error("bad end marker {found:02x?}")]
    BadEtx {
        /// The two bytes found where ETX belongs.
        found: [u8; 2],
    },
    /// The type byte is neither cipher nor plain.
    #[error("unknown frame type {0:#04x}")]
    UnknownType(u8),
    /// Decode: the length field is above the inbound limit.
    #[error("payload length {len} above the limit {max}")]
    TooLong {
        /// Claimed payload length.
        len: u16,
        /// The limit that was exceeded.
        max: u16,
    },
    /// Encode: the payload does not fit the u16 length field.
    #[error("payload of {len} bytes does not fit the length field")]
    PayloadTooLarge {
        /// The real payload length.
        len: usize,
    },
    /// The underlying stream failed, or it ended inside a frame.
    #[error("tcp stream: {0}")]
    Io(#[from] std::io::Error),
}

/// tokio-util codec of the frame layer. Encryption and compression are layers above it.
#[derive(Debug, Clone)]
pub struct FrameCodec {
    max_payload_len: u16,
}

impl FrameCodec {
    /// A codec that refuses inbound payloads longer than `max_payload_len` (from config).
    #[must_use]
    pub const fn new(max_payload_len: u16) -> Self {
        Self { max_payload_len }
    }

    /// The inbound payload limit.
    #[must_use]
    pub const fn max_payload_len(&self) -> u16 {
        self.max_payload_len
    }
}

/// `N` bytes of `src` from `at`, or `None` while they have not arrived.
fn bytes_at<const N: usize>(src: &[u8], at: usize) -> Option<[u8; N]> {
    let end = at.checked_add(N)?;
    src.get(at..end)?.try_into().ok()
}

impl Decoder for FrameCodec {
    type Item = Frame;
    type Error = FrameError;

    fn decode(&mut self, src: &mut BytesMut) -> Result<Option<Frame>, FrameError> {
        let Some(stx) = bytes_at::<{ STX.len() }>(src, 0) else {
            return Ok(None);
        };
        if stx != STX {
            return Err(FrameError::BadStx { found: stx });
        }
        let Some(len_bytes) = bytes_at::<LEN_FIELD_LEN>(src, STX.len()) else {
            return Ok(None);
        };
        let len = u16::from_le_bytes(len_bytes);
        if len > self.max_payload_len {
            return Err(FrameError::TooLong {
                len,
                max: self.max_payload_len,
            });
        }
        let payload_len = usize::from(len);
        let trailer_at = HEADER_LEN + payload_len;
        let total = trailer_at + TRAILER_LEN;
        let (Some([type_byte]), Some(etx)) = (
            bytes_at::<TYPE_FIELD_LEN>(src, trailer_at),
            bytes_at::<{ ETX.len() }>(src, trailer_at + TYPE_FIELD_LEN),
        ) else {
            // Bounded by the limit checked above.
            src.reserve(total.saturating_sub(src.len()));
            return Ok(None);
        };
        if etx != ETX {
            return Err(FrameError::BadEtx { found: etx });
        }
        let frame_type =
            FrameType::from_byte(type_byte).ok_or(FrameError::UnknownType(type_byte))?;
        let mut raw = src.split_to(total);
        raw.advance(HEADER_LEN);
        raw.truncate(payload_len);
        Ok(Some(Frame {
            frame_type,
            payload: raw.freeze(),
        }))
    }
}

impl Encoder<Frame> for FrameCodec {
    type Error = FrameError;

    /// Writes one frame. The inbound limit does not apply: the server sends payloads larger than
    /// it accepts (compressed inventory sync); only the u16 length field limits them.
    fn encode(&mut self, frame: Frame, dst: &mut BytesMut) -> Result<(), FrameError> {
        write_frame(frame.frame_type, &frame.payload, dst)
    }
}

/// Appends one frame of `frame_type` around `payload` to `dst`; on error `dst` is left unchanged.
/// The connection writer uses it with a reused payload buffer, so sending allocates no `Frame`.
pub(crate) fn write_frame(
    frame_type: FrameType,
    payload: &[u8],
    dst: &mut BytesMut,
) -> Result<(), FrameError> {
    let len = u16::try_from(payload.len())
        .map_err(|_| FrameError::PayloadTooLarge { len: payload.len() })?;
    dst.reserve(FRAME_OVERHEAD + payload.len());
    dst.put_slice(&STX);
    dst.put_u16_le(len);
    dst.put_slice(payload);
    dst.put_u8(frame_type.to_byte());
    dst.put_slice(&ETX);
    Ok(())
}

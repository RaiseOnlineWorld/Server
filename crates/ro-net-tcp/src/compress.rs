//! Compression envelope of the zone TCP stream (catalog `tcp.zlib.*`): payload opcode
//! `tcp.zlib.opcode`, the uncompressed length (u16le), then one complete zlib stream of the inner
//! payload made by `compress2` at level 6 of stock zlib (`ro_zlib`, spec 6.4). The frame is a plain
//! frame: the client skips the cipher for type 1 (`tcp.frame.type_plain`).
//!
//! The server compresses only the messages whose catalog frame kind is `compressed` (K94 P3: the two
//! opcodes of `tcp.zlib.server_compressed_opcode_*`), and only from the payload length
//! `tcp.zlib.server_send_min_body` up; shorter ones leave as cipher frames, as in the client's own
//! send path (prototype `docs/cipher-SOLVED.md` "Send-path codec branching"; `docs/opcode-examples.md`
//! "0x03 ACTOR_SPAWN_SELF (57B wire, type=0 enc, 50B plain)").
//!
//! The client has the same envelope on its send path (handler 0x1456CA3A0, catalog
//! `zlib_envelope_c2s`): a message of 101 bytes or more whose builder sets the compress flag is
//! compressed from its plaintext and sent as a type-1 frame, so the cipher never runs over it. No
//! capture holds one (`tcp.zlib.client_compresses`, observed), but the server accepts it (K104):
//! [`unwrap_compressed`] inflates it within bounded limits.

use bytes::{BufMut, BytesMut};
use ro_protocol::{DecodeError, facts};
use ro_zlib::ZlibError;

use crate::{Frame, FrameType, fact_is, fact_u8, fact_usize};

// `ro_zlib::compress_level6` is zlib `compress2(level 6)`: deflateInit with window bits 15,
// memLevel 8 and the default strategy, one complete stream per call, no preset dictionary.
const _: () = assert!(
    fact_is(facts::TCP_ZLIB_MODE, "compress2-oneshot"),
    "one compress2 call per message"
);
const _: () = assert!(facts::TCP_ZLIB_LEVEL == 6, "compress_level6");
const _: () = assert!(
    facts::TCP_ZLIB_DEFLATE_WINDOW_BITS == 15,
    "compress2 uses window bits 15"
);
const _: () = assert!(facts::TCP_ZLIB_MEM_LEVEL == 8, "compress2 uses memLevel 8");
const _: () = assert!(
    fact_is(facts::TCP_ZLIB_STRATEGY, "default"),
    "compress2 uses the default strategy"
);
const _: () = assert!(
    !facts::TCP_ZLIB_PRESET_DICTIONARY,
    "compress2 sets no dictionary"
);
const _: () = assert!(
    !facts::TCP_ZLIB_PERSISTENT_STREAM,
    "every frame is a stream of its own"
);
const _: () = assert!(
    facts::TCP_ZLIB_MESSAGES_PER_FRAME == 1,
    "one message per envelope"
);

/// Payload opcode of the envelope (`tcp.zlib.opcode`).
pub const ZLIB_OPCODE: u8 = fact_u8(facts::TCP_ZLIB_OPCODE);
/// Largest inner payload the u16 length field can announce (`tcp.zlib.max_uncompressed_len`).
pub const MAX_UNCOMPRESSED_LEN: usize = fact_usize(facts::TCP_ZLIB_MAX_UNCOMPRESSED_LEN);
const _: () = assert!(
    MAX_UNCOMPRESSED_LEN <= u16::MAX as usize,
    "the length field is a u16"
);
/// Smallest inner payload the server compresses (`tcp.zlib.server_send_min_body`). Observed range
/// 91 to 121; 101 is the client's limit for the same format (guessed, docs/phase-1/guessed-values.md).
const SERVER_SEND_MIN_BODY: usize = fact_usize(facts::TCP_ZLIB_SERVER_SEND_MIN_BODY);
/// Smallest payload the client compresses (`tcp.zlib.client_send_min_body`: the client skips
/// compression for a length <= 0x64, 0x1456CA452). A shorter c2s envelope is not client output.
const CLIENT_SEND_MIN_BODY: usize = fact_usize(facts::TCP_ZLIB_CLIENT_SEND_MIN_BODY);

/// Opcode and u16 length in front of the zlib stream.
const ENVELOPE_HEADER_LEN: usize = size_of::<u8>() + size_of::<u16>();
/// Field paths of the c2s envelope, as the generated codec names them (`ZlibEnvelopeC2s`).
const FIELD_UNCOMPRESSED_LENGTH: &str = "ZlibEnvelopeC2s.uncompressed_length";
const FIELD_COMPRESSED_BLOCK: &str = "ZlibEnvelopeC2s.compressed_block";

/// Why a payload could not be wrapped. Only the server compresses, so these are server-side errors.
#[derive(Debug, thiserror::Error)]
pub enum CompressError {
    /// The inner payload is longer than the u16 length field can announce.
    #[error("payload of {len} bytes is above the envelope limit")]
    TooLong {
        /// Inner payload length.
        len: usize,
    },
    /// The envelope does not fit the u16 length field of the frame.
    #[error("compressed payload of {len} bytes does not fit a frame")]
    FrameTooLong {
        /// Envelope length (opcode, length field and stream).
        len: usize,
    },
    /// zlib failed.
    #[error("zlib: {0}")]
    Zlib(#[from] ZlibError),
}

/// Whether the server compresses a message of a `compressed` frame kind whose payload (opcode
/// included) has `len` bytes.
#[must_use]
pub const fn should_compress(len: usize) -> bool {
    len >= SERVER_SEND_MIN_BODY
}

/// The plain frame that carries `payload` (opcode first) in the compression envelope.
///
/// # Errors
/// [`CompressError`] when the payload or the envelope is too long, or zlib fails.
pub fn wrap_compressed(payload: &[u8]) -> Result<Frame, CompressError> {
    let too_long = || CompressError::TooLong { len: payload.len() };
    if payload.len() > MAX_UNCOMPRESSED_LEN {
        return Err(too_long());
    }
    let uncompressed_len = u16::try_from(payload.len()).map_err(|_| too_long())?;
    let stream = ro_zlib::compress_level6(payload)?;
    let len = ENVELOPE_HEADER_LEN.saturating_add(stream.len());
    if len > usize::from(u16::MAX) {
        return Err(CompressError::FrameTooLong { len });
    }
    let mut out = BytesMut::with_capacity(len);
    out.put_u8(ZLIB_OPCODE);
    out.put_u16_le(uncompressed_len);
    out.put_slice(&stream);
    Ok(Frame {
        frame_type: FrameType::Plain,
        payload: out.freeze(),
    })
}

/// The inner payload (opcode first) of a c2s envelope `payload` (opcode `tcp.zlib.opcode` first).
///
/// The input comes from the client (R-PROTO-7): the announced length is checked against `limit`
/// and against what the stream can possibly produce before anything is allocated, and inflating
/// stops one byte past the announced length (`ro_zlib::decompress_with_limit`), so an envelope
/// cannot cost more than `limit` bytes of output. An announced length below the client's
/// compression threshold (`tcp.zlib.client_send_min_body`) is refused before inflating: the client
/// never compresses such a message, so the unencrypted path stays as narrow as what the client can
/// produce. An envelope inside an envelope is refused (`tcp.zlib.messages_per_frame`,
/// `ro_protocol::wire::MAX_ZLIB_NESTING`).
///
/// # Errors
/// [`DecodeError`] for a short header, a length below the client's threshold, a stream that is
/// corrupt, longer or shorter than announced or above `limit`, and for a nested envelope.
pub fn unwrap_compressed(payload: &[u8], limit: usize) -> Result<Vec<u8>, DecodeError> {
    let (header, stream) =
        payload
            .split_at_checked(ENVELOPE_HEADER_LEN)
            .ok_or(DecodeError::Truncated {
                field: FIELD_UNCOMPRESSED_LENGTH,
                needed: ENVELOPE_HEADER_LEN,
                remaining: payload.len(),
            })?;
    let &[_, len_lo, len_hi] = header else {
        return Err(DecodeError::Truncated {
            field: FIELD_UNCOMPRESSED_LENGTH,
            needed: ENVELOPE_HEADER_LEN,
            remaining: payload.len(),
        });
    };
    let expected = usize::from(u16::from_le_bytes([len_lo, len_hi]));
    if expected < CLIENT_SEND_MIN_BODY {
        return Err(DecodeError::NonCanonical {
            field: FIELD_UNCOMPRESSED_LENGTH,
        });
    }
    let inner = ro_zlib::decompress_with_limit(stream, expected, limit).map_err(|source| {
        DecodeError::Zlib {
            field: FIELD_COMPRESSED_BLOCK,
            source,
        }
    })?;
    if inner.first() == Some(&ZLIB_OPCODE) {
        return Err(DecodeError::NestingTooDeep {
            field: FIELD_COMPRESSED_BLOCK,
        });
    }
    Ok(inner)
}

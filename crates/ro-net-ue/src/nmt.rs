//! Control channel (NMT) codec: thin wrappers over the generated `ro_protocol::nmt` code.
//!
//! One control bunch may carry several messages, so decoding reads exactly one message and leaves
//! the rest of the stream to the caller.

use ro_bitstream::{BitReader, BitWriter};
use ro_protocol::nmt::NmtMessage;
use ro_protocol::{DecodeError, EncodeError};

/// Why a control channel message could not be decoded or encoded.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NmtError {
    /// The bits are not a valid message of the catalog: unknown index, a message without codec,
    /// truncated or malformed parameters.
    #[error("NMT decode: {0}")]
    Decode(#[from] DecodeError),
    /// The message could not be written; nothing was written.
    #[error("NMT encode: {0}")]
    Encode(#[from] EncodeError),
}

/// Appends one message (index byte, then parameters) to `w`. On error nothing is written.
///
/// # Errors
/// [`NmtError::Encode`] when a parameter cannot be expressed on the wire, for example a string
/// too long for its length prefix.
pub fn encode_nmt(msg: &NmtMessage, w: &mut BitWriter) -> Result<(), NmtError> {
    Ok(msg.encode(w)?)
}

/// Reads one message from `r`; the bits after it stay in `r` for the caller.
///
/// # Errors
/// [`NmtError::Decode`] for an unknown index, a message without codec, or truncated or malformed
/// parameters. Never panics on untrusted input (R-PROTO-7).
pub fn decode_nmt(r: &mut BitReader<'_>) -> Result<NmtMessage, NmtError> {
    Ok(NmtMessage::decode(r)?)
}

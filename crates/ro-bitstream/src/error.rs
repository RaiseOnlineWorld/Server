//! Errors of the bit stream reader and writer.

/// Why a bit stream operation failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum BitError {
    /// The operation needed more bits than the stream (or source slice) holds.
    #[error("bit stream overrun: wanted {wanted} bits, {remaining} remaining")]
    Overrun {
        /// Bits the operation needed.
        wanted: usize,
        /// Bits that were available.
        remaining: usize,
    },
    /// An FString was not valid text (lone UTF-16 surrogate).
    #[error("invalid string encoding")]
    InvalidString,
    /// A decoded value exceeds its limit (integer width, string length limit).
    #[error("value exceeds its limit")]
    ValueTooLarge,
    /// A bit-count argument is larger than the 64 bits one call can carry.
    #[error("{requested} bits requested, at most 64 per call")]
    InvalidBitCount {
        /// The rejected bit count.
        requested: u32,
    },
    /// The buffer has no termination bit (empty, or its last byte is zero).
    #[error("termination bit not found")]
    MissingTerminationBit,
}

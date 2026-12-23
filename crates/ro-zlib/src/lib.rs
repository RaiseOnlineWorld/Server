//! Byte-exact stock zlib for TCP opcode 0x04 payloads.
//!
//! The official server compresses with zlib `compress2` at level 6, and the client expects
//! those exact bytes, so only stock zlib (statically linked through `libz-sys`, never
//! zlib-ng/zlib-rs/system zlib; spec 6.4) is acceptable. `decompress` faces untrusted bytes
//! and never panics.
//!
//! [`inflate_raw_with_limit`] reads raw DEFLATE (RFC 1951, no zlib header or checksum) with the
//! same checks: the payload of the ground-height files (`.rozh`, `docs/phase-4/ground-height.md`
//! section 7b).
//!
//! All `unsafe` code is confined to the private `ffi` module (R-RUST-9).

#![deny(unsafe_op_in_unsafe_fn)]

mod ffi;
mod self_check_vector;

use ffi::{Failure, Flush, Inflater, Status, Wrapper};

/// Deflate cannot expand more than about 1032:1: the cheapest back reference is a length 258
/// match (one Huffman code bit) plus a distance (one bit), 2 bits for 258 bytes, i.e. 129 output
/// bytes per input bit and 1032 per input byte. Stored blocks are 1:1 at best. The bound is
/// applied to the whole input (header and checksum bytes included), which only makes it looser,
/// so no valid stream is ever rejected.
const MAX_EXPANSION_RATIO: usize = 1032;

/// The largest output `decompress` accepts: zlib counts output bytes in a 32-bit `uInt`, so one
/// inflate call can never fill more. Callers that know a smaller bound use
/// [`decompress_with_limit`].
pub const MAX_OUTPUT_LEN: usize = u32::MAX as usize;

/// Errors of the zlib wrapper.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ZlibError {
    /// Not a valid, complete zlib stream: bad header, bad block, truncated, bad checksum,
    /// preset dictionary requested, or bytes after the end of the stream.
    #[error("corrupt zlib stream")]
    Corrupt,
    /// The stream decompresses to a different length than `expected`.
    /// If it is shorter, `actual` is its exact length (the stream was read to its end). If it is
    /// longer, decoding stops as soon as one byte beyond `expected` is produced, so `actual` is
    /// `expected + 1` and means "at least this many"; the rest of the stream is not examined.
    #[error("decompressed length {actual} does not match expected {expected}")]
    LengthMismatch {
        /// The length the caller asked for.
        expected: usize,
        /// The length the stream really decompresses to.
        actual: usize,
    },
    /// `expected_len` is larger than any stream of this size can produce (deflate expands at
    /// most about 1032:1); rejected before allocating.
    #[error("expected length {expected} exceeds the {max_possible} bytes this input can produce")]
    ExpectedLengthImpossible {
        /// The length the caller asked for.
        expected: usize,
        /// The most this input could decompress to.
        max_possible: usize,
    },
    /// `expected_len` is larger than the limit the caller allows; rejected before allocating.
    #[error("expected length {expected} exceeds the limit of {limit} bytes")]
    LimitExceeded {
        /// The length the caller asked for.
        expected: usize,
        /// The largest length the caller allows.
        limit: usize,
    },
    /// An input or output length does not fit zlib's 32-bit (or platform `uLong`) counters.
    #[error("length exceeds what zlib can handle")]
    TooLarge,
    /// zlib or the output buffer could not allocate.
    #[error("out of memory")]
    OutOfMemory,
    /// The boot self-check found that this zlib does not reproduce the official bytes.
    #[error("zlib self-check failed: not byte-exact stock zlib level 6")]
    SelfCheckFailed,
    /// zlib reported a status that should be impossible for these calls (a bug).
    #[error("unexpected zlib status {code}")]
    Internal {
        /// The raw zlib status code.
        code: i32,
    },
}

impl From<Failure> for ZlibError {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::TooLarge => ZlibError::TooLarge,
            Failure::OutOfMemory => ZlibError::OutOfMemory,
            Failure::Other(code) => ZlibError::Internal { code },
        }
    }
}

/// Version string of the linked zlib (stock zlib reports e.g. `1.3.1`).
pub fn linked_zlib_version() -> &'static str {
    ffi::version()
}

/// Compresses `input` exactly like zlib `compress2(level 6)`.
///
/// # Errors
/// `TooLarge` if the input does not fit zlib's counters, `OutOfMemory` if allocation fails.
pub fn compress_level6(input: &[u8]) -> Result<Vec<u8>, ZlibError> {
    let capacity = ffi::compress_bound(input.len())?;
    let mut out = zeroed_buffer(capacity)?;
    let written = ffi::compress_level6(input, &mut out)?;
    out.truncate(written);
    Ok(out)
}

/// Decompresses a complete zlib stream that must produce exactly `expected_len` bytes, which may be
/// at most [`MAX_OUTPUT_LEN`]. Same as [`decompress_with_limit`] with that limit.
///
/// # Errors
/// See [`decompress_with_limit`].
pub fn decompress(input: &[u8], expected_len: usize) -> Result<Vec<u8>, ZlibError> {
    decompress_with_limit(input, expected_len, MAX_OUTPUT_LEN)
}

/// Decompresses a complete zlib stream that must produce exactly `expected_len` bytes, and at most
/// `limit` bytes.
///
/// `expected_len` may come from a packet header, so every bound is checked before anything is
/// allocated or inflated: first the most the input could possibly expand to (about 1032:1), then
/// the caller's `limit` (and [`MAX_OUTPUT_LEN`]), then that both lengths fit zlib's counters.
///
/// # Errors
/// - `LimitExceeded`: `expected_len` is above `limit` or above [`MAX_OUTPUT_LEN`] (then `limit` is
///   reported as the smaller of the two).
/// - `Corrupt`: invalid, truncated or checksum-failing stream, a preset dictionary request, or
///   bytes after the end of the stream.
/// - `LengthMismatch`: a different length. Shorter stream: `actual` is the exact length. Longer
///   stream: decoding stops after one byte beyond `expected_len` (so a small packet cannot cost
///   up to 1032 times its size in CPU) and `actual` is `expected_len + 1`, meaning "at least".
///   Corruption or trailing bytes beyond that point are not looked for in this case.
/// - `ExpectedLengthImpossible`, `TooLarge`, `OutOfMemory`: see [`ZlibError`].
pub fn decompress_with_limit(
    input: &[u8],
    expected_len: usize,
    limit: usize,
) -> Result<Vec<u8>, ZlibError> {
    inflate_checked(input, expected_len, limit, Wrapper::Zlib)
}

/// Inflates raw DEFLATE data (RFC 1951: no zlib header, no checksum) that must produce exactly
/// `expected_len` bytes, and at most `limit` bytes, with every check of
/// [`decompress_with_limit`]: the bounds before any allocation, the exact length, and no byte
/// after the end of the data (the final block).
///
/// # Errors
/// As [`decompress_with_limit`]; `Corrupt` also covers a stream without a final block.
pub fn inflate_raw_with_limit(
    input: &[u8],
    expected_len: usize,
    limit: usize,
) -> Result<Vec<u8>, ZlibError> {
    inflate_checked(input, expected_len, limit, Wrapper::Raw)
}

/// [`decompress_with_limit`] for a stream framed as `wrapper` says.
fn inflate_checked(
    input: &[u8],
    expected_len: usize,
    limit: usize,
    wrapper: Wrapper,
) -> Result<Vec<u8>, ZlibError> {
    let max_possible = input.len().saturating_mul(MAX_EXPANSION_RATIO);
    if expected_len > max_possible {
        return Err(ZlibError::ExpectedLengthImpossible {
            expected: expected_len,
            max_possible,
        });
    }
    let limit = limit.min(MAX_OUTPUT_LEN);
    if expected_len > limit {
        return Err(ZlibError::LimitExceeded {
            expected: expected_len,
            limit,
        });
    }
    // The inflater checks both again; checking here keeps the allocation behind every bound.
    if u32::try_from(input.len()).is_err() || u32::try_from(expected_len).is_err() {
        return Err(ZlibError::TooLarge);
    }
    let mut out = zeroed_buffer(expected_len)?;
    let mut inflater = Inflater::new(input, wrapper)?;

    let step = inflater.step(&mut out, Flush::Finish)?;
    match step.status {
        Status::StreamEnd => {
            if step.remaining_input != 0 {
                return Err(ZlibError::Corrupt);
            }
            if step.produced != expected_len {
                return Err(ZlibError::LengthMismatch {
                    expected: expected_len,
                    actual: step.produced,
                });
            }
            Ok(out)
        }
        // Output buffer full but the stream goes on: is it exactly full, or too long?
        Status::BufferError | Status::Progress if step.produced == expected_len => {
            finish_or_overflow(&mut inflater, out, expected_len)
        }
        Status::OutOfMemory => Err(ZlibError::OutOfMemory),
        Status::Other(code) => Err(ZlibError::Internal { code }),
        Status::BufferError | Status::Progress | Status::NeedDictionary | Status::DataError => {
            Err(ZlibError::Corrupt)
        }
    }
}

/// Called when the output buffer is full but the stream did not end. Inflates at most one more
/// byte: if there is one the stream is too long, otherwise the stream must end right here and its
/// checksum and end are verified, in which case the filled buffer is returned.
fn finish_or_overflow(
    inflater: &mut Inflater<'_>,
    out: Vec<u8>,
    expected_len: usize,
) -> Result<Vec<u8>, ZlibError> {
    let mut probe = [0u8; 1];
    let mut last_remaining = usize::MAX;
    loop {
        let step = inflater.step(&mut probe, Flush::None)?;
        match step.status {
            Status::StreamEnd if step.produced == 0 => {
                return if step.remaining_input == 0 {
                    Ok(out)
                } else {
                    Err(ZlibError::Corrupt)
                };
            }
            // One byte too many (also when the stream ends with it).
            Status::StreamEnd | Status::Progress if step.produced > 0 => {
                return Err(ZlibError::LengthMismatch {
                    expected: expected_len,
                    actual: expected_len.saturating_add(1),
                });
            }
            // Bookkeeping only (headers, block ends): continue while input is being consumed.
            Status::Progress if step.remaining_input < last_remaining => {
                last_remaining = step.remaining_input;
            }
            Status::OutOfMemory => return Err(ZlibError::OutOfMemory),
            Status::Other(code) => return Err(ZlibError::Internal { code }),
            // No progress, truncated, bad data or dictionary request.
            _ => return Err(ZlibError::Corrupt),
        }
    }
}

/// A zero-filled buffer of `len` bytes; allocation failure is an error, not an abort.
fn zeroed_buffer(len: usize) -> Result<Vec<u8>, ZlibError> {
    let mut buffer = Vec::new();
    buffer
        .try_reserve_exact(len)
        .map_err(|_| ZlibError::OutOfMemory)?;
    buffer.resize(len, 0);
    Ok(buffer)
}

/// Boot-time proof that the linked zlib is byte-exact stock zlib level 6.
///
/// Compresses an embedded vector, compares it with the official bytes and checks the round
/// trip. The server calls this at startup and refuses to run on failure.
///
/// # Errors
/// `SelfCheckFailed` if the output differs or does not round-trip; other variants if zlib
/// itself fails.
pub fn self_check() -> Result<(), ZlibError> {
    let (input, expected) = (self_check_vector::INPUT, self_check_vector::OUTPUT);
    let packed = compress_level6(input)?;
    if packed != expected {
        return Err(ZlibError::SelfCheckFailed);
    }
    match decompress(&packed, input.len()) {
        Ok(round_trip) if round_trip == input => Ok(()),
        Ok(_) => Err(ZlibError::SelfCheckFailed),
        Err(error) => Err(error),
    }
}

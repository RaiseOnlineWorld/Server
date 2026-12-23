//! Zone TCP transport (spec §7, §10): the STX/len/type/ETX frame codec, the XOR key-table cipher,
//! the nonce frame that starts it, the compression envelope, the inbound rate limit and the
//! connection with its bounded outbound queue.
//!
//! Knows no game types (R-ARCH-5). Every protocol value comes from the generated facts of
//! `catalog/tcp/facts.toml` (R-PROTO-5); the helpers below turn the `i64` and string facts into the
//! types the codec needs and fail the build when a fact leaves the range or form the code implements.

mod cipher;
mod compress;
mod conn;
mod frame;
mod nonce;

pub use cipher::{CipherKey, KEY_LEN, NONCE_LEN, SessionCipher, TABLE_LEN};
pub use compress::{
    CompressError, MAX_UNCOMPRESSED_LEN, ZLIB_OPCODE, should_compress, unwrap_compressed,
    wrap_compressed,
};
pub use conn::{
    ConnError, Framing, LimitsError, OutboundTcp, PeerViolation, SendError, TcpConn, TcpLimits,
    TcpReader, TcpSender, TcpWriter,
};
pub use frame::{FRAME_OVERHEAD, Frame, FrameCodec, FrameError, FrameType};
pub use nonce::{CipherError, NONCE_FRAME_PAYLOAD_LEN, Nonce, nonce_frame, read_nonce_frame};
pub use ro_util::{RateLimit, RateLimiter, RateVerdict};

/// A non-negative integer fact as `u8`; out of range fails the build for `const` items.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "range checked by the assert above the cast"
)]
pub(crate) const fn fact_u8(value: i64) -> u8 {
    assert!(
        value >= 0 && value <= u8::MAX as i64,
        "fact out of u8 range"
    );
    value as u8
}

/// A non-negative integer fact as `u16`; out of range fails the build for `const` items.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "range checked by the assert above the cast"
)]
pub(crate) const fn fact_u16(value: i64) -> u16 {
    assert!(
        value >= 0 && value <= u16::MAX as i64,
        "fact out of u16 range"
    );
    value as u16
}

/// A non-negative integer fact as `u32`; out of range fails the build for `const` items.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "range checked by the assert above the cast"
)]
pub(crate) const fn fact_u32(value: i64) -> u32 {
    assert!(
        value >= 0 && value <= u32::MAX as i64,
        "fact out of u32 range"
    );
    value as u32
}

/// A non-negative length or count fact as `usize` (at most `u16::MAX`, so it fits every target).
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "range checked by the assert above the cast"
)]
pub(crate) const fn fact_usize(value: i64) -> usize {
    assert!(
        value >= 0 && value <= u16::MAX as i64,
        "length fact out of range"
    );
    value as usize
}

/// String facts name the form the code implements (for example `tcp.frame.len = "u16le"`); the code
/// asserts the name at compile time, so a catalog change cannot silently mismatch the code.
pub(crate) const fn fact_is(value: &str, implemented: &str) -> bool {
    let (a, b) = (value.as_bytes(), implemented.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

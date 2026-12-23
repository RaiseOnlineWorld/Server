//! Unreal-style bit stream: `FBitWriter` / `FBitReader` semantics for all UDP replication code.
//!
//! Bits are LSB first inside each byte: bit `i` of the stream is `(bytes[i >> 3] >> (i & 7)) & 1`.
//! The writer appends; the reader faces untrusted bytes and answers every failure with a
//! [`BitError`] instead of panicking (R-PROTO-7). The byte-exact oracle is the Node prototype
//! (`tests/golden/2026-12-04/vectors/bitstream.json`).
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

mod error;
mod fstring;
mod reader;
mod writer;

pub use error::BitError;
pub use fstring::DEFAULT_FSTRING_MAX_CHARS;
pub use reader::BitReader;
pub use writer::BitWriter;

/// An Unreal `FName` as serialized by `StaticSerializeName`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FName {
    /// Index into the engine's hardcoded name table (`bHardcoded` bit set, then a packed int).
    Hardcoded(u32),
    /// A spelled-out name (`bHardcoded` bit clear, then an FString and a 32-bit number).
    Text {
        /// The name text.
        name: String,
        /// The instance number appended to the name.
        number: u32,
    },
}

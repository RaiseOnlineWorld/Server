//! Errors of the RAM table extraction. Everything read from a dump is untrusted, so most variants carry
//! the virtual address that was being read when the data turned out to be invalid.

use std::path::PathBuf;

/// An error while reading a dump, a build file or the schema, or while decoding table memory.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// An I/O error on a named file.
    #[error("{path}: {source}")]
    Io {
        /// The file.
        path: PathBuf,
        /// The underlying error.
        source: std::io::Error,
    },
    /// The minidump file itself is malformed.
    #[error("minidump: {0}")]
    Minidump(String),
    /// A read touched memory that the dump did not capture (or a pointer left the captured memory).
    #[error("address {addr:#x} (+{len} bytes) is not in the captured memory")]
    NotCaptured {
        /// First address of the read.
        addr: u64,
        /// Length of the read.
        len: u64,
    },
    /// A read was larger than the cap for a single read.
    #[error("read of {len} bytes at {addr:#x} exceeds the cap of {cap} bytes")]
    ReadTooLarge {
        /// First address of the read.
        addr: u64,
        /// Requested length.
        len: u64,
        /// The cap.
        cap: u64,
    },
    /// A structure in dump memory is not what it should be.
    #[error("invalid data at {addr:#x}: {what}")]
    InvalidData {
        /// Address of the structure.
        addr: u64,
        /// What is wrong.
        what: String,
    },
    /// The build file is malformed or inconsistent.
    #[error("build file: {0}")]
    Build(String),
    /// The SQLite schema text could not be parsed.
    #[error("schema: {0}")]
    Schema(String),
    /// A named UE object or struct was not found in the dump.
    #[error("not found: {0}")]
    NotFound(String),
}

/// Shorthand for results of this crate.
pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    /// An [`Error::InvalidData`] at `addr`.
    pub fn invalid(addr: u64, what: impl Into<String>) -> Self {
        Self::InvalidData {
            addr,
            what: what.into(),
        }
    }
}

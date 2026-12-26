//! `ro-gamedb`: reads the client's game database (`Content/Database/pakchunk0-game.pak`, an SQLite file whose
//! pages are enciphered) and writes every table as JSONL with an `inventory.json`, the third origin of the
//! build snapshot (`gamedb`, K265; docs/tools/ro-gamedb.md).
//!
//! The master key comes only from `RO_GAMEDB_KEY` (environment or `.env`, R-SEC-1). It is never written,
//! printed or logged; the deciphered database is kept in memory only.

pub mod cipher;
pub mod client;
pub mod export;
pub mod sqlite;

use std::path::PathBuf;

/// What can go wrong. No message ever holds the key or a part of it.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the key is not 32 hexadecimal digits (its text is not shown)")]
    KeyFormat,
    #[error("the key does not open the database: page 1 does not check")]
    WrongKey,
    #[error("the file has {0} bytes, which is not a whole number of 1024-byte pages")]
    FileSize(usize),
    #[error("the database is malformed: {0}")]
    Malformed(String),
    #[error("the database holds something this reader does not support: {0}")]
    Unsupported(String),
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{0} is not empty; the export writes into a new or empty directory only")]
    NotEmpty(PathBuf),
    #[error("{table}: {what}")]
    Value { table: String, what: String },
}

impl Error {
    pub(crate) fn io(path: impl Into<PathBuf>) -> impl FnOnce(std::io::Error) -> Self {
        let path = path.into();
        move |source| Self::Io { path, source }
    }
}

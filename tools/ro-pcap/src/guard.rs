//! Input path guards (R-SEC-1): session key files are never read. The prototype's corpora
//! (`check_input_path`) must not come from a `captures` directory at all; packet captures
//! (`check_capture`) may, but only as `.pcap`/`.pcapng` files without embedded decryption
//! secrets.

use crate::ConvertError;
use std::path::{Path, PathBuf};

/// Rejects `path` if, case-insensitively, any component is a `captures` directory or contains
/// `session-keys`. The lexical form is checked first (so `a/../captures/x` and a path that does
/// not exist are caught), then the canonical form (so symlinks and relative tricks are caught).
/// Returns the canonical path.
///
/// # Errors
/// `ForbiddenInput` for a forbidden path, `Io` if the path cannot be canonicalized.
pub fn check_input_path(path: &Path) -> Result<PathBuf, ConvertError> {
    refuse_if_forbidden(path)?;
    let canonical = path.canonicalize().map_err(|source| ConvertError::Io {
        what: "input path",
        source,
    })?;
    refuse_if_forbidden(&canonical)?;
    Ok(canonical)
}

fn refuse_if_forbidden(path: &Path) -> Result<(), ConvertError> {
    // Both separators are split on every platform, so `a\captures\b` is caught on Linux too.
    let text = path.to_string_lossy().to_lowercase();
    let parts: Vec<&str> = text.split(['/', '\\']).collect();
    for (i, part) in parts.iter().enumerate() {
        // A directory named captures* (captures-old, CapturesBackup) is refused too; the last
        // component may be a file called captures*.jsonl.
        if *part == "captures" || (i + 1 < parts.len() && part.starts_with("captures")) {
            return Err(ConvertError::ForbiddenInput {
                reason: "path has a `captures` directory",
            });
        }
        if part.contains("session-keys") {
            return Err(ConvertError::ForbiddenInput {
                reason: "path names a `session-keys` file",
            });
        }
    }
    Ok(())
}

/// File name extensions of packet captures (`.pcap` files of the prototype are pcapng inside).
const CAPTURE_EXTENSIONS: [&str; 2] = ["pcap", "pcapng"];

/// pcapng block type of a Section Header Block.
pub(crate) const PCAPNG_SECTION_HEADER: u32 = 0x0a0d_0d0a;
/// pcapng block type of a Decryption Secrets Block (TLS key log and similar session keys).
pub(crate) const PCAPNG_DECRYPTION_SECRETS: u32 = 0x0000_000a;

/// Checks a packet capture and returns its canonical path and its bytes.
///
/// Refused: a path any component of which contains `session-keys` (case-insensitively, as
/// written and canonical), a file whose extension is not `.pcap` or `.pcapng`, a file that does
/// not start with a pcapng Section Header Block (checked on the first bytes, before the file is
/// read whole), a malformed block structure, and a pcapng file that holds a Decryption Secrets
/// Block (embedded session keys are never read, let alone copied). Unlike
/// [`check_input_path`], a `captures` directory is allowed here: the 2026-12-06 zone captures
/// live there next to the session key notes, which stay refused.
///
/// # Errors
/// `ForbiddenInput` for a refused path or content, `Io` if the file cannot be read.
pub fn check_capture(path: &Path) -> Result<(PathBuf, Vec<u8>), ConvertError> {
    use std::io::Read;
    let canonical = capture_path(path)?;
    let io = |source| ConvertError::Io {
        what: "capture",
        source,
    };
    let mut file = std::fs::File::open(&canonical).map_err(io)?;
    let mut head = [0u8; 4];
    if file.read_exact(&mut head).is_err() || u32::from_le_bytes(head) != PCAPNG_SECTION_HEADER {
        return Err(ConvertError::ForbiddenInput {
            reason: "not a pcapng capture",
        });
    }
    let mut bytes = head.to_vec();
    file.read_to_end(&mut bytes).map_err(io)?;
    refuse_secrets(&bytes)?;
    Ok((canonical, bytes))
}

/// The path part of [`check_capture`].
fn capture_path(path: &Path) -> Result<PathBuf, ConvertError> {
    refuse_session_keys(path)?;
    let canonical = path.canonicalize().map_err(|source| ConvertError::Io {
        what: "capture path",
        source,
    })?;
    refuse_session_keys(&canonical)?;
    let extension = canonical
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if !CAPTURE_EXTENSIONS.contains(&extension.as_str()) {
        return Err(ConvertError::ForbiddenInput {
            reason: "not a .pcap or .pcapng capture file",
        });
    }
    Ok(canonical)
}

fn refuse_session_keys(path: &Path) -> Result<(), ConvertError> {
    let text = path.to_string_lossy().to_lowercase();
    if text
        .split(['/', '\\'])
        .any(|part| part.contains("session-keys"))
    {
        return Err(ConvertError::ForbiddenInput {
            reason: "path names a `session-keys` file",
        });
    }
    Ok(())
}

/// Walks the pcapng blocks and refuses a file that is not pcapng or holds decryption secrets.
pub(crate) fn refuse_secrets(bytes: &[u8]) -> Result<(), ConvertError> {
    let not_pcapng = ConvertError::ForbiddenInput {
        reason: "not a pcapng capture",
    };
    let word = |at: usize| -> Option<u32> {
        let b = bytes.get(at..at.checked_add(4)?)?;
        Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    if word(0) != Some(PCAPNG_SECTION_HEADER) {
        return Err(not_pcapng);
    }
    let mut at = 0usize;
    while at < bytes.len() {
        let (Some(kind), Some(len)) = (word(at), word(at.saturating_add(4))) else {
            return Err(not_pcapng);
        };
        if kind == PCAPNG_DECRYPTION_SECRETS {
            return Err(ConvertError::ForbiddenInput {
                reason: "capture embeds decryption secrets (session keys)",
            });
        }
        let len = usize::try_from(len).map_err(|_| ConvertError::ForbiddenInput {
            reason: "not a pcapng capture",
        })?;
        if len < 12 || !len.is_multiple_of(4) || at.saturating_add(len) > bytes.len() {
            return Err(ConvertError::ForbiddenInput {
                reason: "not a pcapng capture",
            });
        }
        at += len;
    }
    Ok(())
}

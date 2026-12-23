//! FString wire layout shared by the reader and the writer.
//!
//! `save_num: i32` (32 bits LE). `0` is the empty string. `> 0` is ANSI, `save_num` bytes decoded
//! as latin1. `< 0` is UTF-16LE, `-save_num` code units. Both include one trailing NUL.

use crate::BitError;

/// The character-count limit the Node reader applies to FStrings that do not name a limit.
pub const DEFAULT_FSTRING_MAX_CHARS: usize = 2048;

/// How a string is laid out on the wire.
pub(crate) struct FStringLayout {
    /// The signed length prefix.
    pub(crate) save_num: i32,
    /// UTF-16 (negative prefix) rather than ANSI.
    pub(crate) utf16: bool,
}

/// Chooses ANSI for pure ASCII, UTF-16 otherwise; fails when the length prefix does not fit i32.
pub(crate) fn layout_of(text: &str) -> Result<FStringLayout, BitError> {
    if text.is_empty() {
        return Ok(FStringLayout {
            save_num: 0,
            utf16: false,
        });
    }
    let utf16 = !text.is_ascii();
    let units = if utf16 {
        text.encode_utf16().count()
    } else {
        text.len()
    };
    let with_nul = units.checked_add(1).ok_or(BitError::ValueTooLarge)?;
    let magnitude = i32::try_from(with_nul).map_err(|_| BitError::ValueTooLarge)?;
    Ok(FStringLayout {
        save_num: if utf16 { -magnitude } else { magnitude },
        utf16,
    })
}

//! Console output setup (K95, R-LOG-1, R-LOG-9).
//!
//! UTF-8: Rust's standard library writes to a Windows console with `WriteConsoleW` (it converts
//! UTF-8 to UTF-16 itself) and reads it with `ReadConsoleW`, so non-ASCII text shows correctly
//! whatever the console code page is. Redirected output (pipe, file, service) gets the UTF-8 bytes
//! unchanged. The server therefore does not call `SetConsoleOutputCP`/`SetConsoleCP`, which would
//! need `unsafe` outside the crates R-RUST-9 allows.
//!
//! Colour: ANSI escapes only when stdout is a terminal; on Windows the console's virtual-terminal
//! mode is switched on first, and colour stays off when that fails (old console host).

use std::io::IsTerminal as _;

/// Whether the console layer may colour its output.
pub(crate) fn console_colour() -> bool {
    std::io::stdout().is_terminal() && enable_escape_sequences()
}

#[cfg(windows)]
fn enable_escape_sequences() -> bool {
    nu_ansi_term::enable_ansi_support().is_ok()
}

#[cfg(not(windows))]
fn enable_escape_sequences() -> bool {
    true
}

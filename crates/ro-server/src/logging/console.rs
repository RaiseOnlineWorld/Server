//! Console output setup (K95, R-LOG-1, R-LOG-9).
//!
//! UTF-8: Rust's standard library writes to a Windows console with `WriteConsoleW` (it converts
//! UTF-8 to UTF-16 itself) and reads it with `ReadConsoleW`, so non-ASCII text shows correctly
//! whatever the console code page is. Redirected output (pipe, file, service) gets the UTF-8 bytes
//! unchanged. The server therefore does not call `SetConsoleOutputCP`/`SetConsoleCP`, which would
//! need `unsafe` outside the crates R-RUST-9 allows.
//!
//! Colour: ANSI escapes only when stdout is a terminal and `NO_COLOR` is not set to a value
//! (<https://no-color.org>, G-Q-29); on Windows the console's virtual-terminal mode is switched on
//! first, and colour stays off when that fails (old console host).

use std::io::IsTerminal as _;

/// Whether the console layer may colour its output.
pub(crate) fn console_colour() -> bool {
    colour_allowed(
        std::env::var_os("NO_COLOR").as_deref(),
        std::io::stdout().is_terminal(),
    ) && enable_escape_sequences()
}

/// The rule without the console: a terminal, and no `NO_COLOR` with a value (an empty one does not
/// count, as no-color.org says).
fn colour_allowed(no_color: Option<&std::ffi::OsStr>, terminal: bool) -> bool {
    terminal && no_color.is_none_or(std::ffi::OsStr::is_empty)
}

#[cfg(windows)]
fn enable_escape_sequences() -> bool {
    nu_ansi_term::enable_ansi_support().is_ok()
}

#[cfg(not(windows))]
fn enable_escape_sequences() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::colour_allowed;
    use std::ffi::OsStr;

    #[test]
    fn no_color_with_a_value_turns_the_colour_off() {
        assert!(
            colour_allowed(None, true),
            "vacuum guard: a terminal is coloured"
        );
        assert!(
            colour_allowed(Some(OsStr::new("")), true),
            "an empty NO_COLOR does not count"
        );
        assert!(!colour_allowed(Some(OsStr::new("1")), true));
        assert!(!colour_allowed(None, false), "no terminal, no colour");
    }
}

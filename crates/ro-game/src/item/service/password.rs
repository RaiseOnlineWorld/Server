//! The readable protection password on its way to the hash check (K193 (2), K194; R-SEC-1).
//!
//! It lives in memory only, from the decoded request to the check off the tick. [`SealPassword`] prints
//! nothing of it and wipes its bytes when it is dropped; a request that is refused for its bytes is wiped
//! too. What holds the bytes before this type (the datagram, its reassembled bunch, the string of a
//! parameter that ends too early) is the network layer's, as for the login's session key.

use std::fmt;

use ro_protocol::FString;
use zeroize::Zeroizing;

/// The digits a protection password has (K194).
pub const PASSWORD_DIGITS: std::ops::RangeInclusive<usize> = 4..=9;
/// The most digits a request carries: the longest password and the one digit more the client's window
/// needs to send the same password again (K194); also what its field holds (Q-UP-9).
const TYPED_DIGITS_MAX: usize = *PASSWORD_DIGITS.end() + 1;

/// A protection password as typed: 4 to 10 decimal digits.
#[derive(Clone, PartialEq, Eq)]
pub struct SealPassword(Zeroizing<Vec<u8>>);

impl SealPassword {
    /// The password of a request; `None` unless it is 4 to 10 decimal digits. The parameter's own bytes
    /// are wiped in every case.
    pub fn from_wire(typed: Option<FString>) -> Option<Self> {
        let mut digits = match typed?.into_units() {
            Ok(ansi) => Zeroizing::new(ansi),
            Err(utf16) => {
                // The client sends digits as ANSI units.
                drop(Zeroizing::new(utf16));
                return None;
            }
        };
        // The units end with the string's terminator.
        if digits.pop() != Some(0) {
            return None;
        }
        Self::of_digits(digits)
    }

    /// The password as typed into the account web panel (Phase 8 Task 12); `None` unless it is 4 to 10
    /// decimal digits. The caller wipes its own copy.
    pub fn from_text(typed: &str) -> Option<Self> {
        Self::of_digits(Zeroizing::new(typed.as_bytes().to_vec()))
    }

    fn of_digits(digits: Zeroizing<Vec<u8>>) -> Option<Self> {
        let fits = (*PASSWORD_DIGITS.start()..=TYPED_DIGITS_MAX).contains(&digits.len());
        (fits && digits.iter().all(u8::is_ascii_digit)).then_some(Self(digits))
    }

    fn text(&self, digits: usize) -> Option<&str> {
        std::str::from_utf8(self.0.get(..digits)?).ok()
    }

    /// The password as a new one: what was typed, when it has 4 to 9 digits.
    pub fn as_new(&self) -> Option<&str> {
        let digits = self.0.len();
        PASSWORD_DIGITS
            .contains(&digits)
            .then(|| self.text(digits))?
    }

    /// The digits exactly as typed: the 2FA code of an account that has it on (K412 (2)), which takes no
    /// extra digit.
    pub fn typed(&self) -> Option<&str> {
        self.text(self.0.len())
    }

    /// What the typed digits may mean, in the order they are checked: the password itself, or the
    /// password and one more digit at its end (K194).
    pub fn candidates(&self) -> impl Iterator<Item = &str> {
        let typed = self.0.len();
        [typed, typed.saturating_sub(1)]
            .into_iter()
            .filter(|digits| PASSWORD_DIGITS.contains(digits))
            .filter_map(|digits| self.text(digits))
    }
}

impl fmt::Debug for SealPassword {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SealPassword(<redacted>)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(text: &str) -> Option<SealPassword> {
        SealPassword::from_wire(Some(FString::new(text)))
    }

    #[test]
    fn four_to_ten_digits_are_a_password_and_nothing_else_is() {
        for good in ["1234", "123456789", "1234567890"] {
            assert!(typed(good).is_some(), "{good}");
        }
        for bad in ["", "123", "12345678901", "12a4", "12 34", "-1234", "١٢٣٤"] {
            assert_eq!(typed(bad), None, "{bad}");
        }
        assert_eq!(SealPassword::from_text("1234"), typed("1234"));
        assert_eq!(SealPassword::from_text("12a4"), None);
        assert_eq!(SealPassword::from_wire(None), None);
        // A string without its terminator, and one with a terminator inside.
        for units in [&b"1234"[..], b"12\x0034\0"] {
            let raw = FString::from_ansi_units(units.to_vec());
            assert_eq!(SealPassword::from_wire(Some(raw)), None);
        }
    }

    /// K194: the password, or the password with exactly one more digit.
    #[test]
    fn a_typed_password_may_carry_one_more_digit() {
        let cases: [(&str, &[&str]); 4] = [
            ("1234", &["1234"]),
            ("12345", &["12345", "1234"]),
            ("123456789", &["123456789", "12345678"]),
            ("1234567890", &["123456789"]),
        ];
        for (text, meant) in cases {
            let password = typed(text).unwrap();
            assert_eq!(password.candidates().collect::<Vec<_>>(), meant, "{text}");
        }
        assert_eq!(typed("1234").unwrap().as_new(), Some("1234"));
        assert_eq!(typed("123456789").unwrap().as_new(), Some("123456789"));
        assert_eq!(typed("1234567890").unwrap().as_new(), None);
    }

    /// K412 (2): a 2FA code is checked exactly as typed, without the extra digit of K194.
    #[test]
    fn the_digits_as_typed_are_kept_for_a_2fa_code() {
        assert_eq!(typed("050471").unwrap().typed(), Some("050471"));
        assert_eq!(typed("1234567890").unwrap().typed(), Some("1234567890"));
    }

    #[test]
    fn debug_output_never_shows_a_digit() {
        let shown = format!("{:?}", typed("4711").unwrap());
        assert_eq!(shown, "SealPassword(<redacted>)");
    }
}

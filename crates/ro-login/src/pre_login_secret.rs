//! The `secret` of `/pre-login` (Phase 8 Task 20, G-P8-08): the MD5 of the typed name and a text that is built
//! into every client (RE8-4). A right one proves only that the sender knows what every client contains, so a
//! wrong one is counted and refuses nobody.
//!
//! The text is a setting of the operator, `RO_PRELOGIN_SALT`; it stands in no code, document or log
//! (R-SEC-1). Without it nothing is checked.

use md5::{Digest, Md5};
use subtle::ConstantTimeEq;

/// `/pre-login` requests whose secret was checked, by the result.
const PRE_LOGIN_SECRETS_TOTAL: &str = "ro_login_prelogin_secrets_total";

/// The text the client appends to the name.
#[derive(Clone, PartialEq, Eq)]
pub struct PreLoginSalt(String);

impl PreLoginSalt {
    /// The operator's setting; an empty one is none.
    pub fn new(text: &str) -> Option<Self> {
        (!text.is_empty()).then(|| Self(text.to_owned()))
    }

    /// Whether `secret` is what a client sends for `user_name`, compared in constant time (P9-609).
    fn fits(&self, user_name: &str, secret: &str) -> bool {
        let mut hash = Md5::new();
        hash.update(user_name.as_bytes());
        hash.update(self.0.as_bytes());
        let expected: String = hash
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        expected.as_bytes().ct_eq(secret.as_bytes()).into()
    }
}

impl std::fmt::Debug for PreLoginSalt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PreLoginSalt(<redacted>)")
    }
}

/// Lets the counters exist from the start.
pub(crate) fn register() {
    for result in ["right", "wrong"] {
        metrics::counter!(PRE_LOGIN_SECRETS_TOTAL, "result" => result).increment(0);
    }
}

/// Counts whether the secret fits; without a salt nothing. Returns what it counted.
pub(crate) fn check(
    salt: Option<&PreLoginSalt>,
    user_name: &str,
    secret: &str,
) -> Option<&'static str> {
    let result = if salt?.fits(user_name, secret) {
        "right"
    } else {
        "wrong"
    };
    metrics::counter!(PRE_LOGIN_SECRETS_TOTAL, "result" => result).increment(1);
    Some(result)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use super::*;

    /// MD5("abc") with a made-up salt; the real one stands nowhere.
    #[test]
    fn the_secret_is_the_md5_of_the_name_and_the_salt() {
        let salt = PreLoginSalt::new("c").unwrap();
        assert!(salt.fits("ab", "900150983cd24fb0d6963f7d28e17f72"));
        assert!(!salt.fits("ab", "900150983CD24FB0D6963F7D28E17F72"));
        assert!(!salt.fits("aB", "900150983cd24fb0d6963f7d28e17f72"));
        assert!(!salt.fits("ab", ""));
        assert_eq!(PreLoginSalt::new(""), None);
        let right = "900150983cd24fb0d6963f7d28e17f72";
        assert_eq!(check(Some(&salt), "ab", right), Some("right"));
        assert_eq!(check(Some(&salt), "ab", "0"), Some("wrong"));
        assert_eq!(format!("{salt:?}"), "PreLoginSalt(<redacted>)");
    }

    #[test]
    fn without_the_setting_the_check_is_off() {
        assert_eq!(check(None, "ab", "anything"), None);
    }
}

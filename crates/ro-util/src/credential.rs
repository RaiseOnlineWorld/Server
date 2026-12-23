//! Credentials the login API and the zone servers hand to the client: the session key of a login,
//! the GuidHash of a zone ticket and the TeleportHash of a zone transfer. They live in this bottom crate because `ro-login` and `ro-game` both
//! use them and must not depend on each other (R-ARCH-5).
//!
//! A credential is a secret (R-SEC-1): `Debug` and `Display` print only its kind and a fingerprint,
//! the first 4 hex digits of the SHA-256 of the value (`SessionKey(sha256:3fa1)`), never a character of
//! the value itself. The fingerprint lets two log lines be matched without revealing the credential. Use
//! [`SessionKey::as_str`] / [`GuidHash::as_str`] where the value itself is needed (sending, comparing).

use std::fmt;

use sha2::{Digest, Sha256};

/// Writes `Kind(sha256:abcd)`: the first two bytes of the SHA-256 of `value` as 4 hex digits.
fn write_redacted(f: &mut fmt::Formatter<'_>, kind: &str, value: &str) -> fmt::Result {
    let digest = Sha256::digest(value.as_bytes());
    write!(f, "{kind}(sha256:")?;
    for byte in digest.iter().take(2) {
        write!(f, "{byte:02x}")?;
    }
    write!(f, ")")
}

/// Session key of a login (`/login` → `/characters`, `/select-character`, zone TCP login).
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct SessionKey(String);

impl SessionKey {
    /// Wraps a session key the World generated or the client presented.
    pub fn new(value: String) -> Self {
        Self(value)
    }

    /// The full value. Never log it (R-SEC-1).
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SessionKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_redacted(f, "SessionKey", &self.0)
    }
}

impl fmt::Display for SessionKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_redacted(f, "SessionKey", &self.0)
    }
}

/// GuidHash of a zone ticket: the token the client presents at the zone UDP login.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct GuidHash(String);

impl GuidHash {
    /// Wraps a GuidHash the World generated or the client presented.
    pub fn new(value: String) -> Self {
        Self(value)
    }

    /// The full value. Never log it (R-SEC-1).
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for GuidHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_redacted(f, "GuidHash", &self.0)
    }
}

impl fmt::Display for GuidHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_redacted(f, "GuidHash", &self.0)
    }
}

/// TeleportHash of a zone transfer (Phase 2 Task 27): the token the old zone sends in
/// `BeaconTeleportUser.TeleportGuid` and the client presents as the `TeleportHash` option of the
/// c2s 0x01 with `LoginType=2` at the new zone (catalog `tcp.teleport_token.*`).
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct TeleportHash(String);

impl TeleportHash {
    /// Wraps a TeleportHash the World generated or the client presented.
    pub fn new(value: String) -> Self {
        Self(value)
    }

    /// The full value. Never log it (R-SEC-1).
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for TeleportHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_redacted(f, "TeleportHash", &self.0)
    }
}

impl fmt::Display for TeleportHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_redacted(f, "TeleportHash", &self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "3f9a1c77e0b24d6e8a5b0c1d2e3f4a5b";

    /// First 4 hex digits of the SHA-256 of `value`, computed independently of `write_redacted`.
    fn fingerprint(value: &str) -> String {
        let hex: String = Sha256::digest(value.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        hex.chars().take(4).collect()
    }

    #[test]
    fn debug_and_display_show_the_kind_and_a_sha256_fingerprint_only() {
        let key = SessionKey::new(KEY.to_owned());
        let hash = GuidHash::new(KEY.to_owned());
        let print = fingerprint(KEY);
        assert_eq!(print.len(), 4);
        assert_eq!(format!("{key}"), format!("SessionKey(sha256:{print})"));
        assert_eq!(format!("{key:?}"), format!("SessionKey(sha256:{print})"));
        assert_eq!(format!("{key:#?}"), format!("SessionKey(sha256:{print})"));
        assert_eq!(format!("{hash}"), format!("GuidHash(sha256:{print})"));
        assert_eq!(format!("{hash:?}"), format!("GuidHash(sha256:{print})"));
        let teleport = TeleportHash::new(KEY.to_owned());
        assert_eq!(
            format!("{teleport}"),
            format!("TeleportHash(sha256:{print})")
        );
        assert_eq!(
            format!("{teleport:?}"),
            format!("TeleportHash(sha256:{print})")
        );
        assert_eq!(teleport.as_str(), KEY);
    }

    #[test]
    fn no_character_of_the_value_is_printed() {
        // The value's own prefix never appears; only the hash's.
        for value in [KEY, "abcd", "", "çğışöü-rest"] {
            let text = format!("{}", SessionKey::new(value.to_owned()));
            let inner = text
                .strip_prefix("SessionKey(sha256:")
                .and_then(|t| t.strip_suffix(')'))
                .unwrap();
            assert_eq!(inner, fingerprint(value), "{value:?}");
            assert!(inner.chars().all(|c| c.is_ascii_hexdigit()));
        }
        assert_ne!(fingerprint(KEY), KEY.chars().take(4).collect::<String>());
    }

    #[test]
    fn equal_values_have_equal_fingerprints_and_different_values_usually_not() {
        let a = format!("{}", SessionKey::new(KEY.to_owned()));
        assert_eq!(a, format!("{}", SessionKey::new(KEY.to_owned())));
        assert_ne!(a, format!("{}", SessionKey::new("other".to_owned())));
    }

    #[test]
    fn as_str_returns_the_whole_value_and_equality_is_by_value() {
        let key = SessionKey::new(KEY.to_owned());
        assert_eq!(key.as_str(), KEY);
        assert_eq!(key, SessionKey::new(KEY.to_owned()));
        assert_ne!(key, SessionKey::new("other".to_owned()));
        assert_eq!(GuidHash::new(KEY.to_owned()).as_str(), KEY);
    }
}

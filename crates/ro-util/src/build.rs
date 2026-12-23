//! The client build identifier (for example `2026-12-04`), validated at the boundary.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Longest accepted build identifier, in bytes.
const MAX_LEN: usize = 64;

/// Why a string is not a valid [`ClientBuild`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BuildIdError {
    /// The identifier is empty.
    #[error("client build id is empty")]
    Empty,
    /// The identifier is longer than 64 bytes.
    #[error("client build id is {0} bytes long, the limit is 64")]
    TooLong(usize),
    /// The identifier contains a character outside `[A-Za-z0-9._-]`.
    #[error("client build id contains the disallowed character {0:?}")]
    BadChar(char),
}

/// A client build identifier. Allowed characters are `[A-Za-z0-9._-]`, length 1 to 64.
///
/// Serializes as a plain string and is validated again on deserialization.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ClientBuild(String);

impl ClientBuild {
    /// Validates `s` and wraps it.
    pub fn new(s: &str) -> Result<Self, BuildIdError> {
        if s.is_empty() {
            return Err(BuildIdError::Empty);
        }
        if s.len() > MAX_LEN {
            return Err(BuildIdError::TooLong(s.len()));
        }
        if let Some(c) = s
            .chars()
            .find(|c| !(c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')))
        {
            return Err(BuildIdError::BadChar(c));
        }
        Ok(Self(s.to_owned()))
    }

    /// The identifier as a string slice.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ClientBuild {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl TryFrom<String> for ClientBuild {
    type Error = BuildIdError;

    fn try_from(s: String) -> Result<Self, Self::Error> {
        Self::new(&s)
    }
}

impl From<ClientBuild> for String {
    fn from(b: ClientBuild) -> Self {
        b.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_build_accepts_date_id() {
        assert_eq!(
            ClientBuild::new("2026-12-04").unwrap().as_str(),
            "2026-12-04"
        );
    }

    #[test]
    fn client_build_rejects_bad_chars() {
        assert!(ClientBuild::new("2026/12/04").is_err());
        assert!(ClientBuild::new("").is_err());
    }

    #[test]
    fn client_build_error_kinds() {
        assert_eq!(ClientBuild::new(""), Err(BuildIdError::Empty));
        assert_eq!(ClientBuild::new("a b"), Err(BuildIdError::BadChar(' ')));
        assert_eq!(ClientBuild::new("é"), Err(BuildIdError::BadChar('é')));
    }

    #[test]
    fn client_build_length_boundary() {
        assert!(ClientBuild::new(&"a".repeat(64)).is_ok());
        assert_eq!(
            ClientBuild::new(&"a".repeat(65)),
            Err(BuildIdError::TooLong(65))
        );
    }

    #[test]
    fn client_build_displays_inner_value() {
        assert_eq!(ClientBuild::new("v1.2_x").unwrap().to_string(), "v1.2_x");
    }

    #[test]
    fn client_build_serde_is_plain_string_and_validates() {
        let b = ClientBuild::new("2026-12-04").unwrap();
        assert_eq!(serde_json::to_string(&b).unwrap(), "\"2026-12-04\"");
        assert_eq!(
            serde_json::from_str::<ClientBuild>("\"2026-12-04\"").unwrap(),
            b
        );
        assert!(serde_json::from_str::<ClientBuild>("\"bad/id\"").is_err());
    }
}

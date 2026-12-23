//! The raw text of TCP `string` fields. Decoding keeps the bytes as they came; turning them into
//! text is a separate step that can fail, so a message always re-encodes to the same bytes. The
//! type of a field follows its `encoding` in the catalog.

use std::str::Utf8Error;

/// A `string` the client reads as UTF-8.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Utf8String(Vec<u8>);

impl Utf8String {
    /// The bytes as they are on the wire.
    pub fn from_bytes(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    /// The bytes as they are on the wire.
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    /// The text, if the bytes are UTF-8.
    pub fn to_str(&self) -> Result<&str, Utf8Error> {
        std::str::from_utf8(&self.0)
    }
}

impl From<&str> for Utf8String {
    fn from(text: &str) -> Self {
        Self(text.as_bytes().to_vec())
    }
}

/// A `string` the client converts to `ANSICHAR`. Only ASCII is certain: what the client makes of
/// other bytes is not established, so only ASCII is converted.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct AnsiString(Vec<u8>);

impl AnsiString {
    /// The bytes as they are on the wire.
    pub fn from_bytes(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    /// The bytes as they are on the wire.
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    /// The text, if every byte is ASCII.
    pub fn to_ascii(&self) -> Option<&str> {
        if self.0.is_ascii() {
            std::str::from_utf8(&self.0).ok()
        } else {
            None
        }
    }

    /// The bytes of an ASCII text; `None` for any other text.
    pub fn from_ascii(text: &str) -> Option<Self> {
        text.is_ascii().then(|| Self(text.as_bytes().to_vec()))
    }
}

/// A `string` whose encoding is not resolved in the catalog: only its bytes are available.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct RawString(Vec<u8>);

impl RawString {
    /// The bytes as they are on the wire.
    pub fn from_bytes(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    /// The bytes as they are on the wire.
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

/// Access to the bytes of the three string types, for the generated codecs.
pub trait WireText: Sized {
    /// The bytes as they are on the wire.
    fn wire_bytes(&self) -> &[u8];
    /// The value of bytes from the wire.
    fn from_wire(bytes: Vec<u8>) -> Self;
}

macro_rules! wire_text {
    ($($ty:ty),*) => {$(
        impl WireText for $ty {
            fn wire_bytes(&self) -> &[u8] {
                &self.0
            }
            fn from_wire(bytes: Vec<u8>) -> Self {
                Self(bytes)
            }
        }
    )*};
}
wire_text!(Utf8String, AnsiString, RawString);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_stay_as_they_came_and_conversion_is_separate() {
        let s = Utf8String::from_bytes(vec![0xff, b'a']);
        assert!(s.to_str().is_err());
        assert_eq!(s.as_bytes(), [0xff, b'a']);
        assert_eq!(Utf8String::from("ğ").to_str(), Ok("ğ"));
        assert_eq!(AnsiString::from_bytes(vec![0xe9]).to_ascii(), None);
        assert_eq!(
            AnsiString::from_ascii("ok").and_then(|s| s.to_ascii().map(str::to_owned)),
            Some("ok".into())
        );
        assert_eq!(AnsiString::from_ascii("ğ"), None);
    }
}

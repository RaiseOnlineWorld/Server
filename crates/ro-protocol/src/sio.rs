//! Hand-written types the generated Socket.IO payloads are built on.

use std::fmt;

use serde::de::{self, Deserializer, Visitor};
use serde::{Deserialize, Serialize, Serializer};

/// An id that the client sends as a JSON string or as a JSON number (R-PROTO-7: the client is not
/// trusted to use one of them). Serialized back as it came.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum StringOrNumber {
    /// A string, for example `"42"`.
    String(String),
    /// A whole number, for example `42`.
    Number(i64),
}

impl StringOrNumber {
    /// The value as text, whichever form it came in.
    pub fn to_text(&self) -> String {
        match self {
            Self::String(s) => s.clone(),
            Self::Number(n) => n.to_string(),
        }
    }

    /// The value as a number, if it is one or a string of digits.
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Self::String(s) => s.trim().parse().ok(),
            Self::Number(n) => Some(*n),
        }
    }
}

impl Serialize for StringOrNumber {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::String(v) => s.serialize_str(v),
            Self::Number(n) => s.serialize_i64(*n),
        }
    }
}

impl<'de> Deserialize<'de> for StringOrNumber {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl Visitor<'_> for V {
            type Value = StringOrNumber;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a string or a whole number")
            }

            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(StringOrNumber::String(v.to_owned()))
            }

            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> {
                Ok(StringOrNumber::Number(v))
            }

            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
                i64::try_from(v)
                    .map(StringOrNumber::Number)
                    .map_err(|_| E::custom("number out of range"))
            }
        }
        d.deserialize_any(V)
    }
}

/// A JSON number with an integral value in the `i32` range: the client sends some numbers as
/// floats (`chatMessage.MessageType` arrives as `1.0`, Phase 2 Task 15, G-P2-13), others as
/// integers. A fractional, non-finite or out-of-range value and a string are refused (R-PROTO-7).
/// Serialized as an integer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct IntegralNumber(pub i32);

impl IntegralNumber {
    /// The value.
    pub const fn get(self) -> i32 {
        self.0
    }
}

impl From<i32> for IntegralNumber {
    fn from(value: i32) -> Self {
        Self(value)
    }
}

impl Serialize for IntegralNumber {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_i32(self.0)
    }
}

impl<'de> Deserialize<'de> for IntegralNumber {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl Visitor<'_> for V {
            type Value = IntegralNumber;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a number with an integral value in the i32 range")
            }

            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> {
                i32::try_from(v)
                    .map(IntegralNumber)
                    .map_err(|_| E::custom("number out of range"))
            }

            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
                i32::try_from(v)
                    .map(IntegralNumber)
                    .map_err(|_| E::custom("number out of range"))
            }

            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
                if !v.is_finite() || v.fract() != 0.0 {
                    return Err(E::custom("number is not integral"));
                }
                if v < f64::from(i32::MIN) || v > f64::from(i32::MAX) {
                    return Err(E::custom("number out of range"));
                }
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "integral and inside the i32 range, checked above"
                )]
                let value = v as i32;
                Ok(IntegralNumber(value))
            }
        }
        d.deserialize_any(V)
    }
}

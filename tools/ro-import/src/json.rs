//! Exact reading of JSON: numbers keep their text, a repeated key or a broken string is an error.

use std::collections::HashSet;
use std::fmt;

use serde::Deserialize;
use serde::de::{Deserializer, MapAccess, Visitor};
use serde_json::value::RawValue;

use crate::value::Scalar;

/// A value of an object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Field {
    Scalar(Scalar),
    /// A list or object, as its JSON text.
    Nested(String),
}

/// Why a JSON text was rejected.
#[derive(Debug)]
pub(crate) struct JsonError {
    /// The key, or `.` if the text as a whole is broken.
    pub path: String,
    pub msg: String,
}

/// An object as its keys and the JSON text of their values, in file order.
struct RawObject<'a>(Vec<(String, &'a RawValue)>);

impl<'de: 'a, 'a> Deserialize<'de> for RawObject<'a> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ObjectVisitor;
        impl<'de> Visitor<'de> for ObjectVisitor {
            type Value = Vec<(String, &'de RawValue)>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a JSON object")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut entries = Vec::new();
                while let Some(entry) = map.next_entry()? {
                    entries.push(entry);
                }
                Ok(entries)
            }
        }
        deserializer.deserialize_map(ObjectVisitor).map(RawObject)
    }
}

/// Parses one object, for example a JSONL line.
pub(crate) fn parse_object(text: &[u8]) -> Result<Vec<(String, Field)>, JsonError> {
    raw_object(text)?
        .into_iter()
        .map(|(key, raw)| match field(raw) {
            Ok(value) => Ok((key, value)),
            Err(msg) => Err(JsonError { path: key, msg }),
        })
        .collect()
}

/// Parses one object without looking into its values.
pub(crate) fn raw_object(text: &[u8]) -> Result<Vec<(String, &RawValue)>, JsonError> {
    let mut deserializer = serde_json::Deserializer::from_slice(text);
    let RawObject(entries) =
        serde_path_to_error::deserialize(&mut deserializer).map_err(|e| JsonError {
            path: e.path().to_string(),
            msg: invalid_utf8(text).unwrap_or_else(|| e.inner().to_string()),
        })?;
    deserializer.end().map_err(|e| JsonError {
        path: ".".to_owned(),
        msg: e.to_string(),
    })?;
    let mut seen = HashSet::with_capacity(entries.len());
    if let Some((key, _)) = entries.iter().find(|(key, _)| !seen.insert(key.as_str())) {
        return Err(JsonError {
            path: key.clone(),
            msg: "the key occurs twice in the same object".to_owned(),
        });
    }
    Ok(entries)
}

/// Reads a value. The error is the message of a row error.
pub(crate) fn field(raw: &RawValue) -> Result<Field, String> {
    let text = raw.get();
    Ok(match text.as_bytes().first() {
        Some(b'{' | b'[') => Field::Nested(text.to_owned()),
        Some(b'"') => Field::Scalar(Scalar::Text(
            // Rejects lone surrogates, which have no UTF-8 form.
            serde_json::from_str(text).map_err(|e| format!("broken string: {e}"))?,
        )),
        Some(b't') => Field::Scalar(Scalar::Bool(true)),
        Some(b'f') => Field::Scalar(Scalar::Bool(false)),
        Some(b'n') => Field::Scalar(Scalar::Null),
        _ => Field::Scalar(Scalar::Number(text.into())),
    })
}

/// Describes the first invalid UTF-8 with the bytes of the string around it, so nothing is lost in a
/// replacement character.
fn invalid_utf8(text: &[u8]) -> Option<String> {
    let at = std::str::from_utf8(text).err()?.valid_up_to();
    let is_quote = |b: &u8| *b == b'"';
    let start = text
        .get(..at)?
        .iter()
        .rposition(is_quote)
        .map_or(0, |i| i + 1);
    let end = text
        .get(at..)?
        .iter()
        .position(is_quote)
        .map_or(text.len(), |i| at + i);
    Some(format!(
        "invalid UTF-8 at byte {at} of the text, in \"{}\"",
        text.get(start..end)?.escape_ascii()
    ))
}

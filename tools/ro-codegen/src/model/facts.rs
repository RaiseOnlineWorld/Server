//! Constants and facts: single values with provenance.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{ConstModule, IntTy, Meta};

/// An unavoidable protocol constant (R-PROTO-9). Key: `name`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Constant {
    /// Name of the constant.
    pub name: String,
    /// The value, see [`ConstValue`]. Absent only in the base record of a `per_build` constant,
    /// whose value the build layer supplies; validation reports a constant without value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<ConstValue>,
    /// Rust integer type of the generated constant. Absent: `i64` for `int`, `u64` for `hex`.
    /// Not allowed with `str`.
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub ty: Option<IntTy>,
    /// The generated module of the constant. Absent: `constants`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub module: Option<ConstModule>,
    /// The value varies by client build (R-PROTO-11): it belongs into the build layer, a value in
    /// the base record is a `BuildValueInBase` error.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub per_build: bool,
    /// What the constant means.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub meaning: String,
    /// Provenance.
    #[serde(flatten)]
    pub meta: Meta,
}

/// Value of a constant. TOML: a table with one key that names the form, for example
/// `value = { hex = "0xfedcba9876543210" }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ConstValue {
    /// `{ int = -5 }`: a TOML integer, exact over the whole `i64` range.
    Int(i64),
    /// `{ hex = "0x1f" }`: an unsigned number, exact over the whole `u64` range. It is a string
    /// because TOML integers end at `i64::MAX`. Written in lower-case hex without padding.
    Hex(
        #[serde(with = "hex_u64")]
        #[schemars(with = "String")]
        u64,
    ),
    /// `{ str = "text" }`: a string.
    Str(String),
}

/// A protocol fact that was looked up and checked. Key: `key`, for example `tcp.zlib.level`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Fact {
    /// Dotted key.
    pub key: String,
    /// Any TOML value. Integers are exact over the `i64` range (also in the `0x…` notation); a
    /// larger one is a load error, never rounded, and belongs into a constant with `hex`.
    #[schemars(with = "serde_json::Value")]
    pub value: toml::Value,
    /// Provenance.
    #[serde(flatten)]
    pub meta: Meta,
}

/// Serde representation of [`ConstValue::Hex`].
mod hex_u64 {
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(v: &u64, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(&format_args!("{v:#x}"))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
        let text = String::deserialize(d)?;
        text.strip_prefix("0x")
            .filter(|digits| digits.bytes().all(|b| b.is_ascii_hexdigit()))
            .and_then(|digits| u64::from_str_radix(digits, 16).ok())
            .ok_or_else(|| {
                D::Error::custom(format!("`{text}` is not `0x` with 1 to 16 hex digits"))
            })
    }
}

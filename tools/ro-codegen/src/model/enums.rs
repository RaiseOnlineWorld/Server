//! Enums of the client.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{IntTy, Meta};

/// An enum. Key: `name`.
///
/// The generated enum is a value enum: decoding a value that is not one of its values fails. An
/// enum whose values are bit flags can be in the catalog, but a field that carries combinations of
/// them must not name it (see the codec rules in the `tcp` module).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EnumDef {
    /// Name of the enum, normally the client's, without package.
    pub name: String,
    /// The client's name, when `name` differs from it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_name: Option<String>,
    /// Integer type the client stores the enum in, where a source gives it. It never defines a wire
    /// layout: a TCP field has its own `type`, a replicated one its own `bits`. Absent, the generated
    /// enum uses the smallest type that holds all values.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub underlying: Option<IntTy>,
    /// Provenance.
    #[serde(flatten)]
    pub meta: Meta,
    /// The values in source order. Two names may share a value, as in C++: the generated Rust enum
    /// has a variant for the first name of every value, and each later name with the same value
    /// becomes an associated constant equal to that variant. To make another name the variant, put
    /// it first. The `_MAX` entry ([`max_sentinel`](Self::max_sentinel)) is not generated.
    #[serde(default)]
    pub values: Vec<EnumValue>,
}

impl EnumDef {
    /// The `_MAX` entry that the engine appends to an enum: the last entry, if its name without scope
    /// is `MAX` or ends in `_MAX` and its value is larger than all others. It is a bound and never
    /// sent, and it often does not fit into the type of the enum (`AUTHORITY_MAX = 256`). It stays in
    /// the catalog but is left out of range checks.
    pub fn max_sentinel(&self) -> Option<&EnumValue> {
        let (last, others) = self.values.split_last()?;
        let name = last.name.rsplit("::").next()?;
        let is_max = name == "MAX" || name.ends_with("_MAX");
        (is_max && others.iter().all(|v| v.value < last.value)).then_some(last)
    }

    /// The values that can be sent: all except [`max_sentinel`](Self::max_sentinel).
    pub fn wire_values(&self) -> &[EnumValue] {
        match (self.max_sentinel(), self.values.split_last()) {
            (Some(_), Some((_, others))) => others,
            _ => &self.values,
        }
    }
}

/// One value of an enum. Key within the enum: `name`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EnumValue {
    /// Name of the value.
    pub name: String,
    /// The client's name, when `name` differs from it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_name: Option<String>,
    /// Number of the value.
    pub value: i64,
}

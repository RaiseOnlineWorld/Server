//! The TOML shape of a mapping file. Unknown keys anywhere are errors.

use serde::Deserialize;

use super::model::{Duplicates, Kind, Status, Unit};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RawMapping {
    pub target: String,
    pub kind: Kind,
    pub status: Status,
    pub basis: String,
    pub origin: Option<String>,
    pub key: Option<Vec<String>>,
    pub duplicates: Option<Duplicates>,
    pub first_build: Option<String>,
    pub source: Option<Vec<RawSource>>,
    pub column: Option<Vec<RawColumn>>,
    #[serde(default)]
    pub reference: Vec<RawReference>,
    #[serde(default)]
    pub range: Vec<RawRange>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged, expecting = "expected a string or an array of strings")]
pub(super) enum OneOrMany {
    One(String),
    Many(Vec<String>),
}

impl OneOrMany {
    pub fn into_vec(self) -> Vec<String> {
        match self {
            Self::One(one) => vec![one],
            Self::Many(many) => many,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RawSource {
    pub file: OneOrMany,
    pub table: Option<String>,
    pub no_table_reason: Option<String>,
    pub extractor: Option<String>,
    pub params: Option<toml::Table>,
    pub status: Option<Status>,
    pub basis: Option<String>,
    #[serde(default)]
    pub absent: Vec<String>,
    #[serde(default)]
    pub ignored: Vec<RawIgnored>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RawIgnored {
    pub source: String,
    pub reason: String,
    #[serde(default)]
    pub may_differ: bool,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum RawConvert {
    None,
    StrToInt,
    IntToBool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RawColumn {
    pub target: String,
    pub ty: String,
    pub source: Option<String>,
    #[serde(rename = "const")]
    pub constant: Option<toml::Value>,
    pub null_reason: Option<String>,
    pub original: Option<String>,
    #[serde(default)]
    pub nullable: bool,
    pub convert: Option<RawConvert>,
    #[serde(rename = "enum")]
    pub enum_name: Option<String>,
    pub unit: Option<Unit>,
    pub id_map: Option<String>,
    pub status: Option<Status>,
    pub basis: Option<String>,
    #[serde(default)]
    pub note: String,
}

/// The only kind of `[[reference]]` so far.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum RawReferenceKind {
    /// Counted by the report, no foreign key.
    Checked,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RawReference {
    pub from: OneOrMany,
    pub to: OneOrMany,
    #[expect(
        dead_code,
        reason = "deserialized to reject other kinds; there is only one"
    )]
    pub kind: RawReferenceKind,
    pub none_value: Option<toml::Value>,
    pub when: Option<RawCondition>,
    pub expected_violations: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RawCondition {
    pub column: String,
    pub equals: toml::Value,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RawRange {
    pub column: String,
    pub min: toml::Value,
    pub max: toml::Value,
    pub when: Option<RawCondition>,
    pub expected_outliers: Option<i64>,
}

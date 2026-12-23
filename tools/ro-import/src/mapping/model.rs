//! The validated form of a mapping file.

use std::collections::BTreeMap;
use std::fmt;

use ro_util::ClientBuild;
use serde::Deserialize;

use crate::ident::TableName;
use crate::value::{Cell, ColumnType, Convert};

/// Who writes the rows of a table (`_format.md` section 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Synchronized from the build snapshot by this tool.
    Imported,
    /// Edited by admin or seed; never touched by the import.
    ServerOwned,
    /// Only the structure exists, no rows yet.
    SchemaOnly,
    /// Player data written by the running server.
    Dynamic,
    /// Maintained by a step of this tool (`crate::registry`) before the tables that look ids up in it;
    /// never synchronized, never deleted from.
    Registry,
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Imported => "imported",
            Self::ServerOwned => "server_owned",
            Self::SchemaOnly => "schema_only",
            Self::Dynamic => "dynamic",
            Self::Registry => "registry",
        })
    }
}

/// How sure we are of a value (`_format.md` section 7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// Inferred, derived or from HDKO.
    Guessed,
    /// Seen in pcaps or official-server sessions only.
    Observed,
    /// Read from a defining Rise source.
    Verified,
}

impl Status {
    /// The text stored by a `$status` column.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Guessed => "guessed",
            Self::Observed => "observed",
            Self::Verified => "verified",
        }
    }
}

/// What happens when a key occurs twice within one source block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Duplicates {
    /// The import stops.
    #[default]
    Error,
    /// The repeated row is dropped if it is identical, else the import stops.
    CollapseIdentical,
}

/// Machine-readable unit of a column (naming standard N-13 to N-15).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    PercentX1,
    BasisPoints,
    Sec,
    Ms,
    /// Durations in minutes (K60).
    Minutes,
    Hours,
    Unresolved,
}

impl Unit {
    /// The value of the mapping key `unit` (`_format.md` section 5).
    pub fn mapping_key(self) -> &'static str {
        match self {
            Self::PercentX1 => "percent_x1",
            Self::BasisPoints => "basis_points",
            Self::Sec => "sec",
            Self::Ms => "ms",
            Self::Minutes => "minutes",
            Self::Hours => "hours",
            Self::Unresolved => "unresolved",
        }
    }

    /// The word of the column comment `unit: <word>` (naming standard N-24).
    pub fn comment_word(self) -> &'static str {
        match self {
            Self::PercentX1 => "percent x 1",
            Self::BasisPoints => "basis points",
            Self::Sec => "seconds",
            Self::Ms => "milliseconds",
            Self::Minutes => "minutes",
            Self::Hours => "hours",
            Self::Unresolved => "unresolved",
        }
    }
}

/// A validated mapping.
#[derive(Debug, Clone, PartialEq)]
pub struct Mapping {
    pub target: TableName,
    pub kind: Kind,
    /// Default status of the columns and source blocks.
    pub status: Status,
    pub basis: String,
    /// The Rise artefact a non-imported table mirrors.
    pub origin: Option<String>,
    /// Natural key in primary key order; empty for non-imported kinds.
    pub key: Vec<String>,
    pub duplicates: Duplicates,
    /// The first client build whose snapshot holds the sources (`first_build`, `_format.md` section 2): an
    /// import of an earlier build leaves the table as it is, and `check-mappings` of an earlier manifest does
    /// not look for its files. `None`: every build.
    pub first_build: Option<ClientBuild>,
    /// Empty for non-imported kinds.
    pub sources: Vec<SourceBlock>,
    /// In migration order.
    pub columns: Vec<Column>,
    /// Checked references from columns of this table (`[[reference]]`), in file order.
    pub references: Vec<Reference>,
    /// Declared value ranges of columns of this table (`[[range]]`), in file order.
    pub ranges: Vec<Range>,
}

/// The client table a source block belongs to, or why there is none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceTable {
    Client(String),
    None { reason: String },
}

/// A scalar parameter of an extractor.
#[derive(Debug, Clone, PartialEq)]
pub enum Param {
    Text(String),
    Integer(i64),
    Float(f64),
    Boolean(bool),
}

/// One `[[source]]` block: rows of one provenance.
#[derive(Debug, Clone, PartialEq)]
pub struct SourceBlock {
    /// File patterns relative to the snapshot directory.
    pub files: Vec<String>,
    pub table: SourceTable,
    pub extractor: Option<String>,
    pub params: BTreeMap<String, Param>,
    /// Effective status of the rows of this block.
    pub status: Status,
    /// Effective basis of that status.
    pub basis: String,
    /// Mapped source keys this block does not have.
    pub absent: Vec<String>,
    pub ignored: Vec<Ignored>,
}

/// A source key that is deliberately not imported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ignored {
    pub source: String,
    pub reason: String,
    /// The key does not count when two rows with the same key are compared.
    pub may_differ: bool,
}

/// Where the value of a column comes from.
#[derive(Debug, Clone, PartialEq)]
pub enum ValueSource {
    /// A key of the source row.
    Key { name: String, convert: Convert },
    /// `$line`: the 1-based row number within the block.
    Line,
    /// `$status`: the status of the source block.
    Status,
    /// The same value in every row.
    Const(Cell),
    /// No source yet, always NULL.
    AlwaysNull { reason: String },
    /// Non-imported kinds: the import does not write the column.
    NotImported { original: Option<String> },
}

/// One column of the target table.
#[derive(Debug, Clone, PartialEq)]
pub struct Column {
    pub target: String,
    pub ty: ColumnType,
    pub value: ValueSource,
    pub nullable: bool,
    /// Name of the catalog enum.
    pub enum_name: Option<String>,
    pub unit: Option<Unit>,
    /// The registry whose id is stored for the source string (`id_map`); imported columns only.
    pub id_map: Option<TableName>,
    /// Effective status.
    pub status: Status,
    /// Effective basis.
    pub basis: String,
    pub note: String,
}

impl Mapping {
    /// Whether the snapshot of `build` holds the sources: builds are compared as text, which is their order
    /// for the date names (`YYYY-MM-DD`).
    pub fn in_build(&self, build: &ClientBuild) -> bool {
        self.first_build.as_ref().is_none_or(|first| first <= build)
    }

    /// The columns of the key, in key order.
    pub fn key_columns(&self) -> impl Iterator<Item = &Column> {
        self.key
            .iter()
            .filter_map(|k| self.columns.iter().find(|c| c.target == *k))
    }

    /// The weakest status of the columns and source blocks: the status of the table in its document.
    pub fn weakest_status(&self) -> Status {
        self.columns
            .iter()
            .map(|c| c.status)
            .chain(self.sources.iter().map(|s| s.status))
            .min()
            .unwrap_or(self.status)
    }
}

/// A checked reference (`[[reference]]`, `_format.md` section 5a): values of `from` that should exist
/// in a target table, where a foreign key is deliberately left out. The report counts the rows that
/// break it; nothing is blocked or deleted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    /// Columns of this table, in the order of the target columns.
    pub from: Vec<String>,
    /// The value is good if one of them has it.
    pub to: Vec<ReferenceTarget>,
    /// Values of the single `from` column that mean "no reference".
    pub none_values: Vec<ReferenceValue>,
    /// Only rows with this column value refer (a polymorphic reference).
    pub when: Option<ReferenceCondition>,
    /// The number of breaking rows the table document states.
    pub expected_violations: Option<i64>,
}

/// A table and columns a reference points to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceTarget {
    pub table: TableName,
    pub columns: Vec<String>,
}

/// `when = { column, equals }`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceCondition {
    pub column: String,
    pub equals: ReferenceValue,
}

/// A value of a reference block, of the type of its column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReferenceValue {
    Integer(i64),
    Text(String),
    Boolean(bool),
}

impl fmt::Display for ReferenceValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Integer(v) => v.fmt(f),
            Self::Text(v) => write!(f, "{v:?}"),
            Self::Boolean(v) => v.fmt(f),
        }
    }
}

impl fmt::Display for ReferenceTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}({})", self.table, self.columns.join(", "))
    }
}

/// `from -> target | target when column = value, none = a, b`; `from` in parentheses if composite.
impl fmt::Display for Reference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.from.as_slice() {
            [one] => f.write_str(one)?,
            many => write!(f, "({})", many.join(", "))?,
        }
        f.write_str(" -> ")?;
        for (i, target) in self.to.iter().enumerate() {
            if i > 0 {
                f.write_str(" | ")?;
            }
            target.fmt(f)?;
        }
        if let Some(when) = &self.when {
            write!(f, " when {} = {}", when.column, when.equals)?;
        }
        if !self.none_values.is_empty() {
            let values: Vec<String> = self.none_values.iter().map(ToString::to_string).collect();
            write!(f, ", none = {}", values.join(", "))?;
        }
        Ok(())
    }
}

/// A declared value range (`[[range]]`, `_format.md` section 5b): the report lists the rows whose
/// value lies outside `min..=max`, and nothing is changed or blocked.
#[derive(Debug, Clone, PartialEq)]
pub struct Range {
    /// A numeric column of this table.
    pub column: String,
    /// Inclusive lower bound.
    pub min: f64,
    /// Inclusive upper bound.
    pub max: f64,
    /// Only rows with this column value are checked.
    pub when: Option<ReferenceCondition>,
    /// The number of outliers the table document states.
    pub expected_outliers: Option<i64>,
}

/// `column in [min, max] when column = value`
impl fmt::Display for Range {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} in [{}, {}]", self.column, self.min, self.max)?;
        if let Some(when) = &self.when {
            write!(f, " when {} = {}", when.column, when.equals)?;
        }
        Ok(())
    }
}

//! What can be wrong in a mapping file (`_format.md` section 8). `block` numbers are 1-based.

use std::fmt;

use super::model::Kind;

/// A problem of one mapping file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MappingProblem {
    /// File name within the mapping directory.
    pub file: String,
    pub error: MappingError,
}

impl fmt::Display for MappingProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.file, self.error)
    }
}

/// One broken rule of the mapping format.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MappingError {
    // 1
    #[error("invalid TOML, unknown key or wrong type: {0}")]
    Toml(String),

    // 2
    #[error("target `{target}` is not `content.<table>` or `game.<table>` with a valid table name")]
    TargetInvalid { target: String },
    #[error("target `{target}` does not match the file name `{stem}.toml`")]
    TargetNotFileName { target: String, stem: String },
    #[error("kind `{kind}` is not allowed for target `{target}`")]
    KindNotInSchema { kind: Kind, target: String },
    #[error("target `{target}` is a bookkeeping table of the import itself")]
    TargetReserved { target: String },

    // 3
    #[error("`{element}` is not allowed for kind `{kind}`")]
    NotAllowedForKind { element: String, kind: Kind },
    #[error("`{element}` is required for kind `{kind}`")]
    RequiredForKind { element: String, kind: Kind },
    #[error("first_build `{value}` is not a client build name")]
    FirstBuild { value: String },
    #[error("source block {block}: exactly one of `table` and `no_table_reason` is required")]
    TableOrReason { block: usize },
    #[error("source block {block}: `params` without `extractor`")]
    ParamsWithoutExtractor { block: usize },
    #[error("source block {block}: unknown extractor `{name}`")]
    UnknownExtractor { block: usize, name: String },
    #[error("source block {block}: extractor `{extractor}` has no parameter `{param}`")]
    UnknownParam {
        block: usize,
        extractor: String,
        param: String,
    },
    #[error("source block {block}: extractor `{extractor}` needs the parameter `{param}`")]
    MissingParam {
        block: usize,
        extractor: String,
        param: String,
    },
    #[error("source block {block}: parameter `{param}` is not a string, number or boolean")]
    ParamNotScalar { block: usize, param: String },
    #[error("source block {block}: file pattern `{pattern}`: {reason}")]
    FilePattern {
        block: usize,
        pattern: String,
        reason: &'static str,
    },

    // 4
    #[error("column name `{target}` does not match ^[a-z][a-z0-9_]*$ (at most 63 bytes)")]
    ColumnName { target: String },
    #[error("column `{target}` is defined twice")]
    DuplicateColumn { target: String },
    #[error("key entry `{entry}` is not a column")]
    KeyUnknown { entry: String },
    #[error("key entry `{entry}` is listed twice")]
    KeyRepeated { entry: String },
    #[error("key column `{entry}` is nullable")]
    KeyNullable { entry: String },
    #[error("key column `{entry}` is a constant")]
    KeyConst { entry: String },
    #[error(
        "key column `{entry}` is `$line`, but there are several source blocks: their numbers collide"
    )]
    LineKeyInSeveralBlocks { entry: String },

    // 5
    #[error("column `{column}`: type `{ty}` is unknown or not allowed for kind `{kind}`")]
    TypeNotAllowed {
        column: String,
        ty: String,
        kind: Kind,
    },
    #[error("column `{column}`: `convert` does not fit: {reason}")]
    ConvertMismatch {
        column: String,
        reason: &'static str,
    },
    #[error("column `{column}`: `enum` needs an integer type and a name")]
    EnumMismatch { column: String },
    #[error("column `{column}`: the name requires `unit` = {expected}")]
    UnitRequired {
        column: String,
        expected: &'static str,
    },
    #[error("column `{column}`: `unit` does not fit: {reason}")]
    UnitMismatch { column: String, reason: String },
    #[error(
        "column `{column}`: the unit abbreviation `{abbreviation}` is not allowed, write `{word}` (column names are fully written English words, K53)"
    )]
    UnitAbbreviated {
        column: String,
        abbreviation: &'static str,
        word: &'static str,
    },
    #[error("column `{column}`: `id_map` does not fit: {reason}")]
    IdMapMismatch {
        column: String,
        reason: &'static str,
    },
    #[error(
        "column `{column}`: `id_map` names `{registry}`, which is no mapping of kind `registry`"
    )]
    IdMapNotRegistry { column: String, registry: String },
    #[error("column `{column}`: `const` does not fit the type: {reason}")]
    ConstMismatch { column: String, reason: String },
    #[error("column `{column}`: `null_reason` needs `nullable = true`")]
    NullReasonNotNullable { column: String },

    // 6
    #[error(
        "column `{column}`: exactly one of `source`, `const` and `null_reason` is required, found {found}"
    )]
    ValueSourceCount { column: String, found: usize },
    #[error("column `{column}`: unknown pseudo-source `{source_name}` (known: `$line`, `$status`)")]
    UnknownPseudoSource { column: String, source_name: String },
    #[error("column `{column}`: `{source_name}` needs the type {needed}")]
    PseudoSourceType {
        column: String,
        source_name: &'static str,
        needed: &'static str,
    },

    // 7
    #[error("source block {block}: key `{key}` is both mapped and ignored")]
    MappedAndIgnored { block: usize, key: String },
    #[error("source block {block}: key `{key}` is listed twice")]
    KeyListedTwice { block: usize, key: String },
    #[error("source block {block}: key `{key}` starts with `$`, which is reserved")]
    ReservedSourceKey { block: usize, key: String },
    #[error("source block {block}: `absent` key `{key}` is not the source of any column")]
    AbsentNotMapped { block: usize, key: String },
    #[error(
        "source block {block}: `absent` key `{key}` feeds column `{column}`, which is not nullable"
    )]
    AbsentNotNullable {
        block: usize,
        key: String,
        column: String,
    },
    #[error(
        "source block {block}: its status differs from the table status, so a `$status` column is required"
    )]
    StatusColumnMissing { block: usize },

    // 10 (references, `_format.md` section 5a)
    #[error("reference {reference}: column `{column}` is not a column of this table")]
    ReferenceColumnUnknown { reference: usize, column: String },
    #[error(
        "reference {reference}: `to` = `{to}` is not `content.<table>(<column>, ...)` or `game.<table>(<column>, ...)`"
    )]
    ReferenceTarget { reference: usize, to: String },
    #[error("reference {reference}: {reason}")]
    ReferenceMismatch { reference: usize, reason: String },
    #[error("reference {reference} repeats reference {first} (same `from`, `to` and `when`)")]
    ReferenceRepeated { reference: usize, first: usize },

    // 12 (ranges, `_format.md` section 5b)
    #[error("range {range}: column `{column}` is not a column of this table")]
    RangeColumnUnknown { range: usize, column: String },
    #[error("range {range}: {reason}")]
    RangeMismatch { range: usize, reason: String },
    #[error("range {range} repeats range {first} (same `column` and `when`)")]
    RangeRepeated { range: usize, first: usize },

    // 11 (across the directory, `check-mappings` only)
    #[error("reference {reference}: `{target}` is no mapping of the directory")]
    ReferenceTargetUnknown { reference: usize, target: String },
    #[error("reference {reference}: `{target}`: {reason}")]
    ReferenceTargetColumn {
        reference: usize,
        target: String,
        reason: String,
    },

    // 8
    #[error("{what} is empty")]
    Empty { what: String },
    #[error("{what}: the status differs from the table status, so its own `basis` is required")]
    BasisMissing { what: String },
}

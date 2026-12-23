//! The machine-readable inventory written next to the extracted tables (`inventory.json`).

use serde::{Deserialize, Serialize};

/// Inventory of one extraction run.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Inventory {
    /// Client build of the build file.
    pub build: String,
    /// File name of the dump (no directory).
    pub dump: String,
    /// One entry per configured table, then one per schema table that is not configured.
    pub tables: Vec<Entry>,
    /// Statement about NULL handling, repeated here so the file stands alone.
    pub null_note: String,
}

/// Status of one table.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// Rows written; all checks passed.
    Extracted,
    /// The container exists and is empty.
    Empty,
    /// Rows written but a check failed (see `checks`).
    CheckFailed,
    /// The table could not be read (see `error`).
    Error,
    /// A schema table that the client never loads (see `note`).
    NotLoaded,
}

/// One container of a table.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ContainerEntry {
    /// Address of the container header or object path.
    pub at: String,
    /// Elements the container declares.
    pub declared: u64,
    /// Elements read.
    pub read: u64,
    /// The loader's row counter (sharded maps only).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loader_counter: Option<i64>,
}

/// One output column.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ColumnEntry {
    /// Output name (schema spelling for game-DB tables).
    pub name: String,
    /// Reflected member it comes from.
    pub member: String,
    /// Stored type in client memory (`int32`, `uint8`, `float32`, `string`, ...).
    pub stored: String,
    /// Declared SQLite type, for game-DB tables.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decl_type: Option<String>,
    /// Smallest numeric value (JSON number) or shortest string length.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<serde_json::Value>,
    /// Largest numeric value or longest string length.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<serde_json::Value>,
    /// Number of distinct values.
    pub distinct: u64,
}

/// Results of the completeness checks.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Checks {
    /// Rows read equal the containers' own counts.
    pub count_matches: bool,
    /// Elements whose TMap key disagrees with the configured key meaning.
    pub map_key_mismatches: u64,
    /// Rows dropped because an identical row is held by another container of the table (the client
    /// stores some rows twice, e.g. QUEST_MANAGER maps and arrays).
    pub rows_merged_across_containers: u64,
    /// Exact repeats inside one container; they are kept in the output (the importer decides).
    pub repeats_within_container: u64,
    /// Sharded containers whose loader counter differs from the rows read by other than the declared
    /// `loader_counter_excess`.
    pub loader_counter_mismatches: u64,
    /// The table is empty without `expect_empty`, or has rows although `expect_empty` is set.
    pub empty_mismatch: bool,
    /// Rows sharing a key with a different row.
    pub duplicate_keys: u64,
    /// Struct members without a schema column that are non-zero in some row.
    pub nonzero_members_without_column: u64,
    /// Loader reference check, if an anchor is configured.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anchor: Option<String>,
}

/// One table.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Entry {
    /// Table name (output file stem).
    pub name: String,
    /// True for tables of the client SQLite schema.
    pub sqlite: bool,
    /// Status.
    pub status: Status,
    /// Rows written.
    pub rows: u64,
    /// Container kind.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub container: Option<String>,
    /// The containers.
    pub containers: Vec<ContainerEntry>,
    /// Element struct, size, alignment, element stride and value offset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element: Option<ElementEntry>,
    /// Key columns.
    pub key: Vec<String>,
    /// The loader's query as far as known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    /// Output columns.
    pub columns: Vec<ColumnEntry>,
    /// Schema columns that the client does not keep (no struct member).
    pub columns_not_loaded: Vec<String>,
    /// Struct members without a schema column (dropped from the output).
    pub members_without_column: Vec<String>,
    /// Checks.
    pub checks: Checks,
    /// Error text when `status` is `error`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Note from the build file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Layout of the container element.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ElementEntry {
    /// Reflected struct name.
    pub r#struct: String,
    /// Struct size.
    pub size: u64,
    /// Struct alignment.
    pub align: u64,
    /// Element stride in the container.
    pub stride: u64,
    /// Offset of the struct in the element.
    pub value_offset: u64,
}

/// The NULL statement of every inventory.
pub const NULL_NOTE: &str = "Client containers hold plain struct members: a SQL NULL arrives as 0, 0.0, false or an empty string, so NULL cannot be told apart from those values in RAM extractions.";

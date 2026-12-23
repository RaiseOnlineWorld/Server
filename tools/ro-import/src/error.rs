//! The errors of the tool.

use std::path::{Path, PathBuf};

use crate::mapping::MappingProblem;

/// How many keys or problems a message lists before it only counts the rest.
const SHOWN: usize = 20;

/// Why an import or a report failed. A failed import leaves the tables of the current group unchanged.
#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    /// A source row cannot be read or converted.
    #[error("{file}, line {line}{}: {path}: {msg}", in_document(.location))]
    Row {
        /// Path within the snapshot.
        file: String,
        /// 1-based line of the row, or of the JSON document the row was extracted from.
        line: usize,
        /// Place within that document, for rows that come from an extractor.
        location: Option<String>,
        /// The source key.
        path: String,
        msg: String,
    },
    /// Rows left the source but other tables still refer to them.
    #[error(
        "{table}: rows that are no longer in the source are still referenced by {}: {}",
        .referenced_by.join(", "),
        shorten(.keys)
    )]
    BlockedDelete {
        table: String,
        /// The keys of the referenced rows; a composite key is written `(a, b)`.
        keys: Vec<String>,
        /// `schema.table (constraint)` of every foreign key that holds such a row.
        referenced_by: Vec<String>,
    },
    /// The snapshot and its manifest do not agree, or the manifest is not the requested one.
    #[error("snapshot manifest: {0}")]
    Manifest(String),
    #[error("database error: {0}")]
    Db(#[from] sqlx::Error),
    /// Mapping files break rules of the format.
    #[error("{} problem(s) in the mapping files:\n{}", .0.len(), lines(.0))]
    Mapping(Vec<MappingProblem>),
    /// There is nothing to import, which must not look like success.
    #[error("no mapping of kind `imported` in {}: nothing was imported or compared", .0.display())]
    NoImportedMappings(PathBuf),
    /// `--only` names a table without a mapping of kind `imported`.
    #[error("`{0}` has no mapping of kind `imported`")]
    UnknownTable(String),
    /// `--only` names a table whose sources the snapshot's build does not have yet (`first_build`).
    #[error("`{table}` is imported from build {first_build} on; the snapshot is of build {build}")]
    NotInBuild {
        table: String,
        first_build: String,
        build: String,
    },
    /// The source keys of a block are not exactly the mapped and ignored ones.
    #[error("{table}, source block {block}: {} coverage problem(s):\n{}", .problems.len(), lines(.problems))]
    Coverage {
        table: String,
        /// 1-based.
        block: usize,
        problems: Vec<CoverageProblem>,
    },
    /// A key occurs twice and the second row may not be dropped.
    #[error("{table}: key {key} occurs twice, at {first} and {second}: {reason}")]
    DuplicateKey {
        table: String,
        key: String,
        first: String,
        second: String,
        reason: &'static str,
    },
    /// The table in the database is not the one the mapping describes.
    #[error("{table} in the database does not match its mapping:\n{}", lines(.problems))]
    Schema {
        table: String,
        problems: Vec<SchemaProblem>,
    },
    /// The database changed during the import in a way that needs a new run.
    #[error("{0}")]
    CatalogChanged(String),
    /// The foreign keys between imported tables form a cycle.
    #[error("the foreign keys of these imported tables form a cycle: {}", .0.join(", "))]
    DependencyCycle(Vec<String>),
    /// A source row refers to a row that does not exist.
    #[error("{table}: a source row refers to a missing row ({constraint}): {detail}")]
    MissingReference {
        table: String,
        constraint: String,
        detail: String,
    },
    /// The new build changes a value of a content row that a game row still uses through a foreign key
    /// on the key and further columns (`game.character` -> `content.class_start`, `class_start.md`
    /// decision 6). Reported for `ON UPDATE NO ACTION` (SQLSTATE 23503) and `RESTRICT` (23001).
    #[error(
        "{table}: the new build changes a key combination that {referencing} still uses ({constraint}): {detail}"
    )]
    ReferencedValueChanged {
        table: String,
        referencing: String,
        constraint: String,
        detail: String,
    },
    /// The table does not hold the source rows after the sync (a trigger or rule changed them).
    #[error("{table}: {db_rows} rows after the sync, the source has {source_rows}")]
    NoParity {
        table: String,
        source_rows: i64,
        db_rows: i64,
    },
    /// An extractor broke its contract or rejected its input.
    #[error("extractor `{extractor}`: {problem}")]
    Extractor { extractor: String, problem: String },
    /// The input of an extractor has values that it neither imports nor lists as dropped.
    #[error("extractor `{extractor}`: {file} has input paths that are neither imported nor dropped: {}", shorten(.paths))]
    UnknownInputPath {
        extractor: String,
        file: String,
        paths: Vec<String>,
    },
    /// A registry table, its step or its lookup cannot be used (`crate::registry`).
    #[error("registry {table}: {problem}")]
    Registry { table: String, problem: String },
    /// A quest path is gone from the build, but tables the import does not write still refer to its id
    /// (`quest_map.md` section 4, rule 5). The operator declares a move or a removal.
    #[error(
        "registry content.quest_map: `{path}` is not in this build, but {rows} row(s) refer to its quest_id ({}); \
         move candidates: {}; declare a [[move]] or [[remove]] in data/quest-map/<build>.toml",
        .tables.join(", "),
        if .candidates.is_empty() { "none".to_owned() } else { .candidates.join(", ") }
    )]
    QuestMapBlocked {
        path: String,
        /// `schema.table: <rows>` of every referring table that has such rows.
        tables: Vec<String>,
        rows: i64,
        /// Paths of this build with the same name, hash and nation.
        candidates: Vec<String>,
    },
    /// The QuestHash of a quest changed while progress rows carry the old one (`quest_map.md` section
    /// 4, rule 9); such a build is not imported until the admin command `quest-refresh-hash` exists.
    #[error(
        "registry content.quest_map: quest_id {quest_id} changes its QuestHash from {old} to {new}, but \
         game.quest_progress rows carry the old hash"
    )]
    QuestHashChanged { quest_id: i32, old: i32, new: i32 },
    /// A worker task ended without a result.
    #[error("internal error: {0}")]
    Internal(String),
    #[error("{}: {error}", .path.display())]
    Io {
        path: PathBuf,
        error: std::io::Error,
    },
}

/// A difference between the source keys of a block and its mapping (`_format.md` section 3).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CoverageProblem {
    #[error("UnmappedSourceColumn: key `{key}` ({file}) is neither mapped nor ignored")]
    UnmappedSourceColumn { file: String, key: String },
    #[error("MissingSourceColumn: mapped key `{key}` is in no row and not in `absent`")]
    MissingSourceColumn { key: String },
    #[error("AbsentKeyPresent: key `{key}` ({file}) is listed in `absent` but exists")]
    AbsentKeyPresent { file: String, key: String },
    #[error("ReservedSourceKey: key `{key}` ({file}) starts with `$`")]
    ReservedSourceKey { file: String, key: String },
    #[error("EmptySource: the block has no rows")]
    EmptySource,
}

/// A difference between a mapping and the real table.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SchemaProblem {
    #[error("the table does not exist")]
    MissingTable,
    #[error("column `{0}` does not exist")]
    MissingColumn(String),
    #[error("column `{0}` is NOT NULL without a default and is not in the mapping")]
    UnmappedRequiredColumn(String),
    #[error("column `{column}` has type {database}, the mapping says {mapping}")]
    TypeDiffers {
        column: String,
        database: String,
        mapping: &'static str,
    },
    #[error("column `{column}`: nullable = {mapping} in the mapping, {database} in the database")]
    NullableDiffers {
        column: String,
        database: bool,
        mapping: bool,
    },
    #[error("column `{0}` is generated by the database and cannot be imported")]
    GeneratedColumn(String),
    #[error("the primary key is ({}), the mapping says ({})", .database.join(", "), .mapping.join(", "))]
    PrimaryKeyDiffers {
        database: Vec<String>,
        mapping: Vec<String>,
    },
    #[error(
        "foreign key {0} does not name every primary key column, or names further columns with an ON UPDATE action that changes rows"
    )]
    ForeignKeyNotOnKey(String),
    #[error("foreign key {0} refers to a `$line` column, whose numbers are not stable")]
    LineColumnReferenced(String),
    /// A key column of a companion table (K52) whose type is not the one of its parent.
    #[error(
        "key column `{column}` has type {database}, the key column of the parent has type {parent}"
    )]
    KeyTypeDiffers {
        column: String,
        database: String,
        parent: String,
    },
    /// A column of a checked reference whose type cannot be compared with its target column.
    #[error("column `{column}` has type {database}, it refers to {target} of type {target_type}")]
    ReferenceTypeDiffers {
        column: String,
        database: String,
        /// `schema.table.column`
        target: String,
        target_type: String,
    },
}

/// Wraps an I/O error with its path.
pub(crate) fn io_error(path: &Path, error: std::io::Error) -> ImportError {
    ImportError::Io {
        path: path.to_owned(),
        error,
    }
}

fn in_document(location: &Option<String>) -> String {
    location
        .as_ref()
        .map(|l| format!(" ({l})"))
        .unwrap_or_default()
}

fn lines<T: std::fmt::Display>(items: &[T]) -> String {
    items
        .iter()
        .map(|i| format!("  {i}"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn shorten(keys: &[String]) -> String {
    shorten_with(keys, ", ")
}

/// The first items joined with `separator`, then "and N more" for the rest.
pub(crate) fn shorten_with(items: &[String], separator: &str) -> String {
    let mut text = items
        .iter()
        .take(SHOWN)
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(separator);
    if items.len() > SHOWN {
        text.push_str(&format!(" and {} more", items.len() - SHOWN));
    }
    text
}

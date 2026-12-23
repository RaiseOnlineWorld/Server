//! Comparing the imported tables with the snapshot: counts and content. Never writes.

use std::collections::BTreeMap;
use std::fmt;

use ro_db::PgPool;
use ro_util::ClientBuild;
use sqlx::{Connection, PgConnection};

use crate::db::sync::{TableSql, compare, count_rows, table_rows};
use crate::db::{check, companion, meta, range, reference, registry, stage};
use crate::error::{ImportError, shorten_with};
use crate::extract::DroppedPath;
use crate::mapping::{Kind, Mapping, ValueSource};
use crate::prepare::{ImportOptions, Prepared, SourceTableData, prepare};

/// The source of a table next to the table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableParity {
    /// With its schema.
    pub table: String,
    /// Rows of the source after dropping identical repetitions.
    pub source_rows: i64,
    /// Identical repetitions that were dropped.
    pub collapsed_rows: i64,
    pub db_rows: i64,
    /// `source_rows - db_rows`
    pub diff: i64,
    /// Source rows that are not in the table.
    pub missing: i64,
    /// Rows of the table that are not in the source.
    pub extra: i64,
    /// Rows with the same key and other values.
    pub changed: i64,
    /// The build the table was last imported from.
    pub imported_build: Option<String>,
}

/// A column that is always NULL because it has no source yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NullColumn {
    pub table: String,
    pub column: String,
    pub reason: String,
}

/// Rows of a companion server-setting table (K52) whose row in the imported parent is gone. They are
/// operator data: reported, never deleted, and no difference of the content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrphanSettings {
    /// The companion table, with its schema.
    pub table: String,
    /// Its imported parent, with its schema.
    pub parent: String,
    /// The key of each such row in key order, its columns as text joined with ", ".
    pub keys: Vec<String>,
}

/// A checked reference (`[[reference]]`, `_format.md` section 5a) and the rows that break it. They
/// are reported, never deleted, and no difference of the content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceViolations {
    /// The table that holds the reference, with its schema.
    pub table: String,
    /// The reference as `from -> target ...` (`Reference` display).
    pub reference: String,
    /// Rows whose value is in no target.
    pub violations: i64,
    /// The count the table document states (`expected_violations`).
    pub expected: Option<i64>,
    /// The distinct values of those rows in value order; a composite value joined with ", ".
    pub values: Vec<String>,
}

impl ReferenceViolations {
    /// `true` unless the mapping states another count.
    pub fn matches_expectation(&self) -> bool {
        self.expected.is_none_or(|e| e == self.violations)
    }
}

/// A checked reference that cannot be counted yet because a table does not exist (its group is not
/// merged).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingReference {
    pub table: String,
    pub reference: String,
    /// The tables that do not exist, with schema.
    pub missing: Vec<String>,
}

/// A declared value range (`[[range]]`, `_format.md` section 5b) and the rows outside it. They are
/// reported, never changed, and no difference of the content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RangeOutliers {
    /// The table that holds the range, with its schema.
    pub table: String,
    /// The range as `column in [min, max]` (`Range` display).
    pub range: String,
    /// Rows outside the range.
    pub outliers: i64,
    /// The count the table document states (`expected_outliers`).
    pub expected: Option<i64>,
    /// Each outlier row as `key = value` in key order (the value alone for a table without a key).
    pub entries: Vec<String>,
}

impl RangeOutliers {
    /// `true` unless the mapping states another count.
    pub fn matches_expectation(&self) -> bool {
        self.expected.is_none_or(|e| e == self.outliers)
    }
}

/// The state of the content compared with a snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParityReport {
    pub build: ClientBuild,
    pub tables: Vec<TableParity>,
    /// Tables that have only a structure (K27).
    pub schema_only: Vec<String>,
    pub null_columns: Vec<NullColumn>,
    /// Table and what its extractors do not import.
    pub dropped: Vec<(String, DroppedPath)>,
    /// Setting rows of companion tables whose parent row is gone, for the compared parents only.
    pub orphan_settings: Vec<OrphanSettings>,
    /// Every checked reference that was counted: of the compared tables, and in a complete report of
    /// the mappings of the other kinds too. In mapping order.
    pub references: Vec<ReferenceViolations>,
    /// Checked references whose source or target table does not exist yet.
    pub pending_references: Vec<PendingReference>,
    /// Every declared range that was checked, for the same mappings as `references`. In mapping order.
    pub outliers: Vec<RangeOutliers>,
    /// Ranges whose table does not exist yet.
    pub pending_outliers: Vec<PendingReference>,
    /// Tables that were imported once and have no mapping any more. Empty for a single table.
    pub without_mapping: Vec<String>,
    /// The imported tables whose sources come with a later build (`first_build`): the build has no rows for
    /// them. Empty for a single table.
    pub later_builds: Vec<LaterTable>,
    /// `content.build_info`
    pub recorded_build: Option<String>,
    /// `false` if only one table was compared.
    pub complete: bool,
}

impl ParityReport {
    /// `true` if every table holds exactly the rows of the snapshot and was imported from this build,
    /// and, for a complete report, if the recorded build of the content is this one too.
    pub fn is_parity(&self) -> bool {
        self.tables.iter().all(|t| self.table_is_equal(t))
            && self.without_mapping.is_empty()
            && self
                .later_builds
                .iter()
                .all(|t| t.db_rows == 0 && t.imported_build.as_deref() == Some(self.build.as_str()))
            && (!self.complete || self.recorded_build.as_deref() == Some(self.build.as_str()))
    }

    fn table_is_equal(&self, t: &TableParity) -> bool {
        t.diff == 0
            && (t.missing, t.extra, t.changed) == (0, 0, 0)
            && t.imported_build.as_deref() == Some(self.build.as_str())
    }
}

/// An imported table whose sources come with a later build than the compared one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaterTable {
    /// With its schema.
    pub table: String,
    pub first_build: String,
    pub db_rows: i64,
    /// From `content.import_meta`.
    pub imported_build: Option<String>,
}

/// Compares the tables of all `imported` mappings (or only one) with the snapshot of a build.
///
/// Waits while an import runs.
pub async fn run_report(
    pool: &PgPool,
    options: &ImportOptions,
) -> Result<ParityReport, ImportError> {
    let prepared = prepare(options).await?;
    let mut conn = pool.acquire().await?.detach();
    let result = compare_all(&mut conn, &prepared, options).await;
    let closed = conn.close().await;
    let report = result?;
    closed?;
    Ok(report)
}

async fn compare_all(
    conn: &mut PgConnection,
    prepared: &Prepared,
    options: &ImportOptions,
) -> Result<ParityReport, ImportError> {
    meta::lock_for_report(conn).await?;
    let mut recorded: BTreeMap<String, String> =
        meta::recorded_tables(conn).await?.into_iter().collect();
    let mut tables = Vec::with_capacity(prepared.tables.len());
    let mut dropped = Vec::new();
    for table in &prepared.tables {
        let name = table.mapping.target.to_string();
        let (parity, paths) = compare_table(conn, table, prepared, recorded.remove(&name)).await?;
        tables.push(parity);
        dropped.extend(paths.into_iter().map(|d| (name.clone(), d)));
    }
    let mut later_builds = Vec::with_capacity(prepared.later.len());
    for mapping in &prepared.later {
        let name = mapping.target.to_string();
        later_builds.push(LaterTable {
            db_rows: table_rows(conn, &mapping.target).await?,
            imported_build: recorded.remove(&name),
            first_build: mapping
                .first_build
                .as_ref()
                .map(ToString::to_string)
                .unwrap_or_default(),
            table: name,
        });
    }
    let orphan_settings = orphan_settings(conn, prepared).await?;
    let complete = options.only.is_none();
    let (references, pending_references) = references(conn, prepared, complete).await?;
    let (outliers, pending_outliers) = outliers(conn, prepared, complete).await?;
    Ok(ParityReport {
        build: options.build.clone(),
        tables,
        schema_only: prepared
            .others
            .iter()
            .filter(|m| m.kind == Kind::SchemaOnly)
            .map(|m| m.target.to_string())
            .collect(),
        null_columns: null_columns(prepared),
        dropped,
        orphan_settings,
        references,
        pending_references,
        outliers,
        pending_outliers,
        later_builds,
        without_mapping: if complete {
            recorded.into_keys().collect()
        } else {
            Vec::new()
        },
        recorded_build: meta::recorded_build(conn).await?,
        complete,
    })
}

/// Loads the source into a temporary table, compares, and rolls back.
async fn compare_table(
    conn: &mut PgConnection,
    table: &SourceTableData,
    prepared: &Prepared,
    imported_build: Option<String>,
) -> Result<(TableParity, Vec<DroppedPath>), ImportError> {
    check::check_table(conn, &table.mapping, &[]).await?;
    let mut tx = conn.begin().await?;
    let sql = TableSql::new(&table.mapping, 0, &[]);
    let id_maps = registry::load_id_maps(&mut tx, &prepared.steps_for([&*table.mapping])).await?;
    let facts = stage::load(
        &mut tx,
        &sql,
        &table.mapping,
        &prepared.snapshot,
        &prepared.registry,
        &prepared.shared,
        &id_maps,
    )
    .await?;
    let db_rows = count_rows(&mut tx, &sql).await?;
    let differences = compare(&mut tx, &sql).await?;
    tx.rollback().await?;
    let parity = TableParity {
        table: table.mapping.target.to_string(),
        source_rows: facts.rows,
        collapsed_rows: facts.collapsed,
        db_rows,
        diff: facts.rows - db_rows,
        missing: differences.missing,
        extra: differences.extra,
        changed: differences.changed,
        imported_build,
    };
    Ok((parity, facts.dropped))
}

/// The orphans of every companion table whose parent was compared; companions without one are left out.
async fn orphan_settings(
    conn: &mut PgConnection,
    prepared: &Prepared,
) -> Result<Vec<OrphanSettings>, ImportError> {
    let compared: Vec<&Mapping> = prepared.tables.iter().map(|t| &*t.mapping).collect();
    let mut found = Vec::new();
    for setting in &prepared.others {
        let Some(parent) = companion::parent_of(setting, &compared) else {
            continue;
        };
        let keys = companion::orphan_keys(conn, setting, parent).await?;
        if !keys.is_empty() {
            found.push(OrphanSettings {
                table: setting.target.to_string(),
                parent: parent.target.to_string(),
                keys,
            });
        }
    }
    Ok(found)
}

/// Counts the checked references of the compared tables and, for a complete report, of the mappings
/// of the other kinds.
async fn references(
    conn: &mut PgConnection,
    prepared: &Prepared,
    complete: bool,
) -> Result<(Vec<ReferenceViolations>, Vec<PendingReference>), ImportError> {
    let mut sources: Vec<&Mapping> = prepared.tables.iter().map(|t| &*t.mapping).collect();
    if complete {
        sources.extend(prepared.others.iter());
    }
    sources.sort_by(|a, b| a.target.cmp(&b.target));
    let mut counted = Vec::new();
    let mut pending = Vec::new();
    for source in sources {
        for checked in &source.references {
            let table = source.target.to_string();
            let text = checked.to_string();
            match reference::check(conn, source, checked).await? {
                reference::Outcome::Checked { violations, values } => {
                    counted.push(ReferenceViolations {
                        table,
                        reference: text,
                        violations,
                        expected: checked.expected_violations,
                        values,
                    });
                }
                reference::Outcome::Pending { missing } => pending.push(PendingReference {
                    table,
                    reference: text,
                    missing,
                }),
            }
        }
    }
    Ok((counted, pending))
}

/// The outliers of the declared ranges of the same mappings as [`references`].
async fn outliers(
    conn: &mut PgConnection,
    prepared: &Prepared,
    complete: bool,
) -> Result<(Vec<RangeOutliers>, Vec<PendingReference>), ImportError> {
    let mut sources: Vec<&Mapping> = prepared.tables.iter().map(|t| &*t.mapping).collect();
    if complete {
        sources.extend(prepared.others.iter());
    }
    sources.sort_by(|a, b| a.target.cmp(&b.target));
    let mut found = Vec::new();
    let mut pending = Vec::new();
    for source in sources {
        for declared in &source.ranges {
            let table = source.target.to_string();
            let text = declared.to_string();
            match range::check(conn, source, declared).await? {
                range::Outcome::Checked { entries } => {
                    let outliers = i64::try_from(entries.len()).map_err(|_| {
                        ImportError::Internal(format!("{table}: too many outliers"))
                    })?;
                    found.push(RangeOutliers {
                        table,
                        range: text,
                        outliers,
                        expected: declared.expected_outliers,
                        entries,
                    });
                }
                range::Outcome::Pending { missing } => pending.push(PendingReference {
                    table,
                    reference: text,
                    missing,
                }),
            }
        }
    }
    Ok((found, pending))
}

fn null_columns(prepared: &Prepared) -> Vec<NullColumn> {
    let mut found = Vec::new();
    for table in &prepared.tables {
        for column in &table.mapping.columns {
            if let ValueSource::AlwaysNull { reason } = &column.value {
                found.push(NullColumn {
                    table: table.mapping.target.to_string(),
                    column: column.target.clone(),
                    reason: reason.clone(),
                });
            }
        }
    }
    found
}

impl fmt::Display for ParityReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "{:<40} {:>11} {:>9} {:>9} {:>7} {:>7} {:>7} {:>7}  imported build",
            "table", "source_rows", "collapsed", "db_rows", "diff", "missing", "extra", "changed"
        )?;
        for t in &self.tables {
            let mark = if self.table_is_equal(t) {
                ""
            } else {
                "  DIFFERENT"
            };
            writeln!(
                f,
                "{:<40} {:>11} {:>9} {:>9} {:>7} {:>7} {:>7} {:>7}  {}{mark}",
                t.table,
                t.source_rows,
                t.collapsed_rows,
                t.db_rows,
                t.diff,
                t.missing,
                t.extra,
                t.changed,
                t.imported_build.as_deref().unwrap_or("never"),
            )?;
        }
        let build = self.recorded_build.as_deref().unwrap_or("none");
        writeln!(f, "build of the whole content: {build}")?;
        section(
            f,
            "imported once, no mapping any more",
            &self.without_mapping,
        )?;
        section(f, "schema only, no rows expected", &self.schema_only)?;
        let later: Vec<String> = self
            .later_builds
            .iter()
            .map(|t| {
                format!(
                    "{} (from build {}): {} rows, imported from {}",
                    t.table,
                    t.first_build,
                    t.db_rows,
                    t.imported_build.as_deref().unwrap_or("never")
                )
            })
            .collect();
        section(f, "sources from a later build, no rows expected", &later)?;
        let columns: Vec<String> = self
            .null_columns
            .iter()
            .map(|c| format!("{}.{}: {}", c.table, c.column, c.reason))
            .collect();
        section(f, "columns without a source, always NULL", &columns)?;
        let dropped: Vec<String> = self
            .dropped
            .iter()
            .map(|(table, d)| {
                format!(
                    "{table}, {}: {} x {}: {}",
                    d.extractor, d.path, d.count, d.reason
                )
            })
            .collect();
        section(f, "input that extractors do not import", &dropped)?;
        let orphans: Vec<String> = self
            .orphan_settings
            .iter()
            .map(|o| {
                format!(
                    "{} (row of {} gone): {}",
                    o.table,
                    o.parent,
                    shorten_with(&o.keys, "; ")
                )
            })
            .collect();
        section(f, "server settings kept for rows that are gone", &orphans)?;
        let violated: Vec<String> = self
            .references
            .iter()
            .filter(|r| r.violations > 0 || !r.matches_expectation())
            .map(|r| {
                let mut line = format!("{}: {}: {} row(s)", r.table, r.reference, r.violations);
                if let Some(expected) = r.expected {
                    line.push_str(&format!(", expected {expected}"));
                }
                if !r.matches_expectation() {
                    line.push_str("  MISMATCH");
                }
                if !r.values.is_empty() {
                    line.push_str(&format!(": {}", shorten_with(&r.values, ", ")));
                }
                line
            })
            .collect();
        section(f, "checked references violated", &violated)?;
        let pending: Vec<String> = self
            .pending_references
            .iter()
            .map(|p| {
                format!(
                    "{}: {}: {} missing",
                    p.table,
                    p.reference,
                    p.missing.join(", ")
                )
            })
            .collect();
        section(
            f,
            "checked references pending (a table does not exist yet)",
            &pending,
        )?;
        let listed: Vec<String> = self
            .outliers
            .iter()
            .filter(|o| o.outliers > 0 || !o.matches_expectation())
            .map(|o| {
                let mut line = format!("{}: {}: {} row(s)", o.table, o.range, o.outliers);
                if let Some(expected) = o.expected {
                    line.push_str(&format!(", expected {expected}"));
                }
                if !o.matches_expectation() {
                    line.push_str("  MISMATCH");
                }
                if !o.entries.is_empty() {
                    line.push_str(&format!(": {}", shorten_with(&o.entries, "; ")));
                }
                line
            })
            .collect();
        section(f, "outliers (values outside a declared range)", &listed)?;
        let pending: Vec<String> = self
            .pending_outliers
            .iter()
            .map(|p| {
                format!(
                    "{}: {}: {} missing",
                    p.table,
                    p.reference,
                    p.missing.join(", ")
                )
            })
            .collect();
        section(
            f,
            "outlier ranges pending (a table does not exist yet)",
            &pending,
        )
    }
}

fn section(f: &mut fmt::Formatter<'_>, title: &str, lines: &[String]) -> fmt::Result {
    if lines.is_empty() {
        return Ok(());
    }
    writeln!(f, "{title}:")?;
    for line in lines {
        writeln!(f, "  {line}")?;
    }
    Ok(())
}

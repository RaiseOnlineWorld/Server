//! A whole import run.
//!
//! Everything that can be checked without writing is checked first, for all tables: mapping files,
//! manifest, hashes of the files that are read, and the real tables. Then the tables are synchronized,
//! one transaction per table; tables that are linked by foreign keys share one, because neither of them
//! can lose and gain rows without the other. After a failure the transactions that were committed
//! before stay, each with its row in `content.import_meta`; `content.build_info` keeps the last build
//! that was imported completely. Running the import again finishes the work.

use std::sync::Arc;

use ro_db::PgPool;
use ro_util::ClientBuild;
use sqlx::{Connection, PgConnection};

use crate::db::catalog::{ForeignKey, foreign_keys_to_content};
use crate::db::sync::{
    TableSql, count_rows, empty_table, lock_tables, missing_reference, sync_group,
};
use crate::db::{check, meta, order, registry, stage};
use crate::error::ImportError;
use crate::ident::TableName;
use crate::prepare::{ImportOptions, Prepared, SourceTableData, combined_sha256, prepare};

/// Starts a transaction in which every statement sees what others have committed. The check for
/// references to removed rows depends on that.
const BEGIN: &str = "BEGIN ISOLATION LEVEL READ COMMITTED";

/// What an import did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportReport {
    /// In import order.
    pub tables: Vec<TableImport>,
    /// `content.build_info` names the build now. Never after a run with `only`.
    pub build_info_updated: bool,
    /// What the registry steps did, in the order they ran.
    pub registries: Vec<RegistryReport>,
}

/// What a registry step did (for `content.quest_map`: `quest_map.md` section 4, rule 10).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryReport {
    /// With its schema.
    pub table: String,
    pub lines: Vec<String>,
}

/// What an import did to one table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableImport {
    /// With its schema.
    pub table: String,
    /// Rows of the source after dropping identical repetitions.
    pub source_rows: i64,
    /// Identical repetitions that were dropped.
    pub collapsed_rows: i64,
    pub db_rows: i64,
    /// `source_rows - db_rows`; always 0 after a successful import.
    pub diff: i64,
    pub inserted: u64,
    pub updated: u64,
    pub deleted: u64,
}

/// Synchronizes the tables of all `imported` mappings (or only one) with the snapshot of a build.
///
/// Waits while another import or a report runs on the same database.
pub async fn run_import(
    pool: &PgPool,
    options: &ImportOptions,
) -> Result<ImportReport, ImportError> {
    let prepared = prepare(options).await?;
    // Closed at the end, so the lock never stays with a pooled connection.
    let mut conn = pool.acquire().await?.detach();
    let result = import_all(&mut conn, &prepared, options).await;
    let closed = conn.close().await;
    let report = result?;
    closed?;
    Ok(report)
}

async fn import_all(
    conn: &mut PgConnection,
    prepared: &Prepared,
    options: &ImportOptions,
) -> Result<ImportReport, ImportError> {
    meta::lock_for_import(conn).await?;
    // A first look, so a wrong table is found before any group is written. Each group looks again
    // under its locks, because a migration may commit in between.
    let foreign_keys = foreign_keys_to_content(conn).await?;
    for table in &prepared.tables {
        check::check_table(conn, &table.mapping, &foreign_keys).await?;
    }
    for mapping in &prepared.later {
        check::check_table(conn, mapping, &foreign_keys).await?;
    }
    // Registries first: the tables look their ids up in them.
    let mut registries = Vec::with_capacity(prepared.registries.len());
    for step in &prepared.registries {
        let lines = registry::run_step(conn, step, prepared, &options.build).await?;
        registries.push(RegistryReport {
            table: step.step.table.to_owned(),
            lines,
        });
    }
    let names: Vec<_> = prepared.tables.iter().map(|t| &t.mapping.target).collect();
    let mut tables = Vec::new();
    for group in order::groups(&names, &foreign_keys)? {
        tables.extend(import_group(conn, &group, prepared, &options.build).await?);
    }
    let complete = options.only.is_none();
    if complete {
        for mapping in &prepared.later {
            tables.push(empty_later_table(conn, &mapping.target, &options.build).await?);
        }
        meta::record_build(conn, &options.build).await?;
    }
    Ok(ImportReport {
        tables,
        build_info_updated: complete,
        registries,
    })
}

/// Synchronizes linked tables in one transaction. An error rolls it back. `positions` are the tables of
/// the group in `prepared.tables`, parents first.
async fn import_group(
    conn: &mut PgConnection,
    positions: &[usize],
    prepared: &Prepared,
    build: &ClientBuild,
) -> Result<Vec<TableImport>, ImportError> {
    let group: Vec<&SourceTableData> = positions
        .iter()
        .filter_map(|&i| prepared.tables.get(i))
        .collect();
    // runtime: transaction control (K81)
    let mut tx = conn.begin_with(BEGIN).await?;
    let names: Vec<_> = group.iter().map(|t| &t.mapping.target).collect();
    lock_tables(&mut tx, &names).await?;
    // From here on neither the tables nor the foreign keys that refer to them can change.
    let foreign_keys = current_foreign_keys(&mut tx, positions, prepared).await?;
    for table in &group {
        check::check_table(&mut tx, &table.mapping, &foreign_keys).await?;
    }
    let id_maps = registry::load_id_maps(
        &mut tx,
        &prepared.steps_for(group.iter().map(|t| &*t.mapping)),
    )
    .await?;
    let mut sql = Vec::with_capacity(group.len());
    let mut facts = Vec::with_capacity(group.len());
    for (number, table) in group.iter().enumerate() {
        let table_sql = TableSql::new(&table.mapping, number, &foreign_keys);
        facts.push(
            stage::load(
                &mut tx,
                &table_sql,
                &table.mapping,
                &prepared.snapshot,
                &prepared.registry,
                &prepared.shared,
                &id_maps,
            )
            .await?,
        );
        sql.push(table_sql);
    }
    let changes = sync_group(&mut tx, &sql).await?;

    let mut imported = Vec::with_capacity(group.len());
    for (((table, sql), facts), changes) in group.iter().zip(&sql).zip(&facts).zip(&changes) {
        let name = &table.mapping.target;
        let db_rows = count_rows(&mut tx, sql).await?;
        // The sync makes the table equal to the staged rows, so this differs only if a trigger or a
        // rule on the table changed rows behind it. Cheap to check, and the report would show it.
        if db_rows != facts.rows {
            return Err(ImportError::NoParity {
                table: name.to_string(),
                source_rows: facts.rows,
                db_rows,
            });
        }
        meta::record_table(&mut tx, name, build, db_rows, &prepared.source_stamp).await?;
        imported.push(TableImport {
            table: name.to_string(),
            source_rows: facts.rows,
            collapsed_rows: facts.collapsed,
            db_rows,
            diff: facts.rows - db_rows,
            inserted: changes.inserted,
            updated: changes.updated,
            deleted: changes.deleted,
        });
    }
    // A deferred foreign key is checked here.
    tx.commit().await.map_err(missing_reference)?;
    Ok(imported)
}

/// A table whose sources come with a later build (`first_build`): the snapshot of `build` has no rows for it,
/// so it is emptied and recorded with 0 rows of no source file.
async fn empty_later_table(
    conn: &mut PgConnection,
    name: &TableName,
    build: &ClientBuild,
) -> Result<TableImport, ImportError> {
    // runtime: transaction control (K81)
    let mut tx = conn.begin_with(BEGIN).await?;
    lock_tables(&mut tx, &[name]).await?;
    let deleted = empty_table(&mut tx, name)
        .await
        .map_err(missing_reference)?;
    meta::record_table(
        &mut tx,
        name,
        build,
        0,
        &combined_sha256(std::iter::empty()),
    )
    .await?;
    tx.commit().await.map_err(missing_reference)?;
    Ok(TableImport {
        table: name.to_string(),
        source_rows: 0,
        collapsed_rows: 0,
        db_rows: 0,
        diff: 0,
        inserted: 0,
        updated: 0,
        deleted,
    })
}

/// Reads the foreign keys again and fails if the group of linked tables is no longer the same, which
/// would change the order the tables must be written in.
async fn current_foreign_keys(
    conn: &mut PgConnection,
    positions: &[usize],
    prepared: &Prepared,
) -> Result<Vec<ForeignKey>, ImportError> {
    let foreign_keys = foreign_keys_to_content(conn).await?;
    let names: Vec<_> = prepared.tables.iter().map(|t| &t.mapping.target).collect();
    let still_the_same = order::groups(&names, &foreign_keys)?
        .iter()
        .any(|group| group == positions);
    if !still_the_same {
        return Err(ImportError::CatalogChanged(
            "the foreign keys between imported tables changed during the import; run it again"
                .to_owned(),
        ));
    }
    Ok(foreign_keys)
}

// The run must be usable from a spawned task.
const _: () = {
    const fn is_send<T: Send>() {}
    is_send::<Arc<Prepared>>();
};

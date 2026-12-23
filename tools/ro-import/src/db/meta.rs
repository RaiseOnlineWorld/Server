//! Bookkeeping of the import: `content.import_meta`, `content.build_info` and the import lock.

use ro_util::ClientBuild;
use sqlx::PgConnection;

use crate::ident::TableName;

/// Session-level advisory lock: exclusive for an import, shared for a report. Distinct from the
/// migration lock of `ro-db`.
pub const IMPORT_LOCK_KEY: i64 = 0x524F_5F49_4D50_4F52; // "RO_IMPOR"

/// Waits until no other import or report runs.
///
/// A SESSION lock: it outlives every transaction and stays with the connection until it is
/// released. The caller must close or drop the connection afterwards (a detached connection, never
/// one that goes back to a pool).
pub(crate) async fn lock_for_import(conn: &mut PgConnection) -> Result<(), sqlx::Error> {
    // runtime: a lock statement (K81)
    sqlx::query("SELECT pg_advisory_lock($1)")
        .bind(IMPORT_LOCK_KEY)
        .execute(conn)
        .await?;
    Ok(())
}

/// Waits until no import runs.
///
/// A SESSION lock: it outlives every transaction and stays with the connection until it is
/// released. The caller must close or drop the connection afterwards (a detached connection, never
/// one that goes back to a pool): a pooled connection that kept the shared lock would make every
/// later import wait forever.
pub(crate) async fn lock_for_report(conn: &mut PgConnection) -> Result<(), sqlx::Error> {
    // runtime: a lock statement (K81)
    sqlx::query("SELECT pg_advisory_lock_shared($1)")
        .bind(IMPORT_LOCK_KEY)
        .execute(conn)
        .await?;
    Ok(())
}

/// Records what a table was imported from. Runs in the transaction of the table.
pub(crate) async fn record_table(
    conn: &mut PgConnection,
    table: &TableName,
    build: &ClientBuild,
    row_count: i64,
    source_sha256: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO content.import_meta (table_name, client_build, row_count, source_sha256, imported_at) \
         VALUES ($1, $2, $3, $4, now()) \
         ON CONFLICT (table_name) DO UPDATE SET client_build = EXCLUDED.client_build, \
             row_count = EXCLUDED.row_count, source_sha256 = EXCLUDED.source_sha256, \
             imported_at = EXCLUDED.imported_at",
        table.to_string(),
        build.as_str(),
        row_count,
        source_sha256
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Records the build of the whole content, after every table was imported.
pub(crate) async fn record_build(
    conn: &mut PgConnection,
    build: &ClientBuild,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO content.build_info (id, client_build) VALUES (1, $1) \
         ON CONFLICT (id) DO UPDATE SET client_build = EXCLUDED.client_build",
        build.as_str()
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// The build of the whole content, if an import was completed.
pub(crate) async fn recorded_build(conn: &mut PgConnection) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar!("SELECT client_build FROM content.build_info WHERE id = 1")
        .fetch_optional(conn)
        .await
}

/// Table name and build of every imported table.
pub(crate) async fn recorded_tables(
    conn: &mut PgConnection,
) -> Result<Vec<(String, String)>, sqlx::Error> {
    let rows = sqlx::query!(
        "SELECT table_name, client_build FROM content.import_meta ORDER BY table_name"
    )
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| (r.table_name, r.client_build))
        .collect())
}

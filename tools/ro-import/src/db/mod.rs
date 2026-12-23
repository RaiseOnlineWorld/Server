//! Everything that talks to the database.
//!
//! SQL text is built only from names that were checked or come from the catalog, always quoted
//! ([`crate::ident`]). Values are always bind parameters.

pub(crate) mod catalog;
pub(crate) mod check;
pub(crate) mod companion;
pub(crate) mod meta;
pub(crate) mod order;
pub(crate) mod range;
pub(crate) mod reference;
pub(crate) mod registry;
pub(crate) mod stage;
pub(crate) mod sync;

use sqlx::AssertSqlSafe;
use sqlx::PgConnection;

/// Runs a statement built by this module. Returns the number of affected rows.
async fn execute(conn: &mut PgConnection, sql: String) -> Result<u64, sqlx::Error> {
    // runtime: built from checked table and column names of the mappings (K81)
    let result = sqlx::query(AssertSqlSafe(sql)).execute(conn).await?;
    Ok(result.rows_affected())
}

/// Runs a `SELECT count(*)` built by this module.
async fn count(conn: &mut PgConnection, sql: String) -> Result<i64, sqlx::Error> {
    // runtime: built from checked table and column names of the mappings (K81)
    sqlx::query_scalar(AssertSqlSafe(sql)).fetch_one(conn).await
}

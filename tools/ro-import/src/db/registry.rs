//! Registry tables in the database: running their steps and reading their lookups.

use std::collections::HashMap;

use sqlx::{AssertSqlSafe, Connection, PgConnection};

use super::catalog;
use super::execute;
use crate::error::ImportError;
use crate::ident::{TableName, quote};
use crate::prepare::{Prepared, PreparedStep};
use crate::registry::{RegistryStep, StepContext};
use crate::source::IdMaps;
use ro_util::ClientBuild;

/// Column types an id may have.
const ID_TYPES: [&str; 3] = ["smallint", "integer", "bigint"];

fn problem(step: &RegistryStep, problem: String) -> ImportError {
    ImportError::Registry {
        table: step.table.to_owned(),
        problem,
    }
}

/// The table of a step; its name was checked against a mapping when the import was prepared.
fn table_name(step: &RegistryStep) -> Result<TableName, ImportError> {
    TableName::parse(step.table)
        .ok_or_else(|| problem(step, "the step names no valid table".to_owned()))
}

/// Fails unless the table exists with an integer id column and a text lookup column.
async fn check(conn: &mut PgConnection, step: &RegistryStep) -> Result<TableName, ImportError> {
    let name = table_name(step)?;
    let Some(real) = catalog::table(conn, &name).await? else {
        return Err(problem(step, "the table does not exist".to_owned()));
    };
    let ty = |column: &str| {
        real.columns
            .iter()
            .find(|c| c.name == column)
            .map(|c| c.ty.as_str())
    };
    match ty(step.id_column) {
        Some(t) if ID_TYPES.contains(&t) => {}
        found => {
            return Err(problem(
                step,
                format!(
                    "id column `{}` must be smallint, integer or bigint, found {}",
                    step.id_column,
                    found.unwrap_or("no such column")
                ),
            ));
        }
    }
    match ty(step.lookup_column) {
        Some("text") => Ok(name),
        found => Err(problem(
            step,
            format!(
                "lookup column `{}` must be text, found {}",
                step.lookup_column,
                found.unwrap_or("no such column")
            ),
        )),
    }
}

/// Runs a step in its own transaction and commits it. Returns the lines the step reports.
pub(crate) async fn run_step(
    conn: &mut PgConnection,
    prepared_step: &PreparedStep,
    prepared: &Prepared,
    build: &ClientBuild,
) -> Result<Vec<String>, ImportError> {
    let step = &prepared_step.step;
    let mut tx = conn.begin().await?;
    check(&mut tx, step).await?;
    let mut report = Vec::new();
    (step.run)(StepContext {
        conn: &mut tx,
        snapshot: &prepared.snapshot,
        files: &prepared_step.files,
        extractors: &prepared.registry,
        build,
        repository_root: &prepared.repository_root,
        synced_tables: &prepared.synced_tables,
        report: &mut report,
    })
    .await?;
    tx.commit().await?;
    Ok(report)
}

/// Reads the lookups of `steps` within the current transaction. Each registry is locked against writes
/// until the transaction ends, so the ids cannot change while they are stored.
pub(crate) async fn load_id_maps(
    conn: &mut PgConnection,
    steps: &[&RegistryStep],
) -> Result<IdMaps, ImportError> {
    let mut id_maps = IdMaps::default();
    for step in steps {
        let name = check(conn, step).await?;
        execute(conn, format!("LOCK TABLE {} IN SHARE MODE", name.quoted())).await?;
        // Again under the lock: a migration may have committed in between.
        check(conn, step).await?;
        let sql = format!(
            "SELECT {lookup}::text, {id}::bigint FROM {table} WHERE {lookup} IS NOT NULL",
            lookup = quote(step.lookup_column),
            id = quote(step.id_column),
            table = name.quoted(),
        );
        // runtime: built from the registry table and columns of the step (K81)
        let rows: Vec<(String, i64)> = sqlx::query_as(AssertSqlSafe(sql))
            .fetch_all(&mut *conn)
            .await?;
        let mut ids = HashMap::with_capacity(rows.len());
        for (value, id) in rows {
            if ids.insert(value.clone(), id).is_some() {
                return Err(problem(
                    step,
                    format!("lookup value {value:?} occurs twice, so it names no single id"),
                ));
            }
        }
        id_maps = id_maps.with(&name, ids);
    }
    Ok(id_maps)
}

//! Declared value ranges (`[[range]]`, `_format.md` section 5b): rows whose value lies outside the
//! range. Read-only; the caller decides what to do with the count.

use sqlx::{AssertSqlSafe, PgConnection};

use super::catalog;
use crate::error::{ImportError, SchemaProblem};
use crate::ident::quote;
use crate::mapping::{Mapping, Range, ReferenceValue};

/// What checking one range found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// The rows outside the range, each as `key = value` in key order (only the value for a table
    /// without a key).
    Checked { entries: Vec<String> },
    /// The table does not exist yet; nothing was counted.
    Pending { missing: Vec<String> },
}

/// Lists the rows of `source` outside `range`. A missing table is pending; a missing column or a column
/// whose type differs from its mapping is a schema error.
pub(crate) async fn check(
    conn: &mut PgConnection,
    source: &Mapping,
    range: &Range,
) -> Result<Outcome, ImportError> {
    let Some(real) = catalog::table(conn, &source.target).await? else {
        return Ok(Outcome::Pending {
            missing: vec![source.target.to_string()],
        });
    };
    let names = std::iter::once(&range.column).chain(range.when.as_ref().map(|w| &w.column));
    let mut problems = Vec::new();
    let mut column_type = String::new();
    for name in names {
        let Some(column) = source.columns.iter().find(|c| c.target == *name) else {
            // the parser guarantees it
            return Err(ImportError::Internal(format!(
                "{}: range column `{name}` is not in the mapping",
                source.target
            )));
        };
        match real.columns.iter().find(|c| c.name == *name) {
            None => problems.push(SchemaProblem::MissingColumn(name.clone())),
            Some(c) if c.ty != column.ty.sql_name() => problems.push(SchemaProblem::TypeDiffers {
                column: name.clone(),
                database: c.ty.clone(),
                mapping: column.ty.sql_name(),
            }),
            Some(c) => {
                if *name == range.column {
                    column_type.clone_from(&c.ty);
                }
            }
        }
    }
    if !problems.is_empty() {
        return Err(ImportError::Schema {
            table: source.target.to_string(),
            problems,
        });
    }

    let entries = query(source, range, &column_type)
        .fetch_all(&mut *conn)
        .await?;
    Ok(Outcome::Checked { entries })
}

type EntriesQuery =
    sqlx::query::QueryScalar<'static, sqlx::Postgres, String, sqlx::postgres::PgArguments>;

/// Names are checked identifiers, quoted; the bounds and the `when` value are bind parameters. The
/// bounds are compared in the type of the column.
fn query(source: &Mapping, range: &Range, column_type: &str) -> EntriesQuery {
    let column = format!("s.{}", quote(&range.column));
    let keys: Vec<String> = source
        .key
        .iter()
        .map(|k| format!("s.{}::text", quote(k)))
        .collect();
    let entry = if keys.is_empty() {
        format!("{column}::text")
    } else {
        format!(
            "concat_ws(', ', {}) || ' = ' || {column}::text",
            keys.join(", ")
        )
    };
    let order = if source.key.is_empty() {
        column.clone()
    } else {
        source
            .key
            .iter()
            .map(|k| format!("s.{}", quote(k)))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut conditions = vec![
        format!("{column} IS NOT NULL"),
        format!("({column} < $1::{column_type} OR {column} > $2::{column_type})"),
    ];
    let when = range.when.as_ref().map(|when| {
        let cast = match &when.equals {
            ReferenceValue::Integer(_) => "bigint",
            ReferenceValue::Text(_) => "text",
            ReferenceValue::Boolean(_) => "boolean",
        };
        conditions.push(format!("s.{} = $3::{cast}", quote(&when.column)));
        &when.equals
    });
    let sql = format!(
        "SELECT {entry} FROM {} s WHERE {} ORDER BY {order}",
        source.target.quoted(),
        conditions.join(" AND "),
    );
    // runtime: built from the table, key and range column of the mapping (K81)
    let query = sqlx::query_scalar(AssertSqlSafe(sql))
        .bind(range.min)
        .bind(range.max);
    match when {
        None => query,
        Some(ReferenceValue::Integer(v)) => query.bind(*v),
        Some(ReferenceValue::Text(v)) => query.bind(v.clone()),
        Some(ReferenceValue::Boolean(v)) => query.bind(*v),
    }
}

//! Checked references (`[[reference]]`, `_format.md` section 5a): rows whose values have no row in any
//! target table. Read-only; the caller decides what to do with the count.

use sqlx::{AssertSqlSafe, PgConnection};

use super::catalog::{self, RealTable};
use crate::error::{ImportError, SchemaProblem};
use crate::ident::{TableName, quote};
use crate::mapping::{Mapping, Reference, ReferenceValue};

/// What checking one reference found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// Rows that break the reference, and their distinct values in value order; a composite value is
    /// its columns as text joined with ", ".
    Checked {
        violations: i64,
        values: Vec<String>,
    },
    /// The source table or a target table does not exist yet (its group is not merged); nothing was
    /// counted. With schema.
    Pending { missing: Vec<String> },
}

/// Counts the rows of `source` that break `reference`. A missing table is pending; a missing column,
/// a column whose type differs from its mapping, or a pair of columns whose types cannot be compared
/// is a schema error.
pub(crate) async fn check(
    conn: &mut PgConnection,
    source: &Mapping,
    reference: &Reference,
) -> Result<Outcome, ImportError> {
    let mut missing = Vec::new();
    let real_source = catalog::table(conn, &source.target).await?;
    if real_source.is_none() {
        missing.push(source.target.to_string());
    }
    let mut real_targets = Vec::new();
    for target in &reference.to {
        match catalog::table(conn, &target.table).await? {
            Some(real) => real_targets.push(real),
            None => missing.push(target.table.to_string()),
        }
    }
    let Some(real_source) = real_source.filter(|_| missing.is_empty()) else {
        return Ok(Outcome::Pending { missing });
    };

    let source_types = source_types(source, reference, &real_source)?;
    for (target, real) in reference.to.iter().zip(&real_targets) {
        let mut problems = Vec::new();
        for ((from, from_type), to) in reference
            .from
            .iter()
            .zip(&source_types)
            .zip(&target.columns)
        {
            match real.columns.iter().find(|c| c.name == *to) {
                None => {
                    return Err(schema(
                        &target.table,
                        vec![SchemaProblem::MissingColumn(to.clone())],
                    ));
                }
                Some(c) if !comparable(from_type, &c.ty) => {
                    problems.push(SchemaProblem::ReferenceTypeDiffers {
                        column: from.clone(),
                        database: from_type.clone(),
                        target: format!("{}.{to}", target.table),
                        target_type: c.ty.clone(),
                    });
                }
                Some(_) => {}
            }
        }
        if !problems.is_empty() {
            return Err(schema(&source.target, problems));
        }
    }

    let rows: Vec<(String, i64)> = query(source, reference).fetch_all(&mut *conn).await?;
    let violations = rows.iter().map(|(_, n)| n).sum();
    Ok(Outcome::Checked {
        violations,
        values: rows.into_iter().map(|(v, _)| v).collect(),
    })
}

fn schema(table: &TableName, problems: Vec<SchemaProblem>) -> ImportError {
    ImportError::Schema {
        table: table.to_string(),
        problems,
    }
}

/// The real types of the `from` columns, after checking that they and the `when` column exist with
/// the type of their mapping.
fn source_types(
    source: &Mapping,
    reference: &Reference,
    real: &RealTable,
) -> Result<Vec<String>, ImportError> {
    let mut problems = Vec::new();
    let mut types = Vec::new();
    let names = reference
        .from
        .iter()
        .chain(reference.when.as_ref().map(|w| &w.column));
    for name in names {
        let Some(column) = source.columns.iter().find(|c| c.target == *name) else {
            // the parser guarantees it; a reference is never checked against another mapping
            return Err(ImportError::Internal(format!(
                "{}: reference column `{name}` is not in the mapping",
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
            Some(c) => types.push(c.ty.clone()),
        }
    }
    if problems.is_empty() {
        types.truncate(reference.from.len());
        Ok(types)
    } else {
        Err(schema(&source.target, problems))
    }
}

/// Two types as `format_type()` prints them that `=` compares without a cast of the data.
fn comparable(a: &str, b: &str) -> bool {
    const INTEGER_TYPES: [&str; 3] = ["smallint", "integer", "bigint"];
    a == b || (INTEGER_TYPES.contains(&a) && INTEGER_TYPES.contains(&b))
}

/// A bind parameter of the query.
enum Bind {
    Integer(i64),
    Text(String),
    Boolean(bool),
    Integers(Vec<i64>),
    Texts(Vec<String>),
}

type RowsQuery =
    sqlx::query::QueryAs<'static, sqlx::Postgres, (String, i64), sqlx::postgres::PgArguments>;

/// `SELECT <value>, count(*)` over the breaking rows, grouped by value. Names are checked identifiers,
/// quoted; values are bind parameters.
fn query(source: &Mapping, reference: &Reference) -> RowsQuery {
    let from: Vec<String> = reference
        .from
        .iter()
        .map(|c| format!("s.{}", quote(c)))
        .collect();
    let mut conditions: Vec<String> = from.iter().map(|c| format!("{c} IS NOT NULL")).collect();
    let mut binds = Vec::new();
    if let Some(when) = &reference.when {
        let (cast, bind) = match &when.equals {
            ReferenceValue::Integer(v) => ("bigint", Bind::Integer(*v)),
            ReferenceValue::Text(v) => ("text", Bind::Text(v.clone())),
            ReferenceValue::Boolean(v) => ("boolean", Bind::Boolean(*v)),
        };
        binds.push(bind);
        conditions.push(format!(
            "s.{} = ${}::{cast}",
            quote(&when.column),
            binds.len()
        ));
    }
    if let [column] = from.as_slice()
        && !reference.none_values.is_empty()
    {
        let integers: Vec<i64> = reference
            .none_values
            .iter()
            .filter_map(|v| match v {
                ReferenceValue::Integer(i) => Some(*i),
                _ => None,
            })
            .collect();
        let (cast, bind) = if integers.is_empty() {
            let texts = reference
                .none_values
                .iter()
                .map(|v| match v {
                    ReferenceValue::Text(t) => t.clone(),
                    other => other.to_string(),
                })
                .collect();
            ("text[]", Bind::Texts(texts))
        } else {
            ("bigint[]", Bind::Integers(integers))
        };
        binds.push(bind);
        conditions.push(format!("{column} <> ALL(${}::{cast})", binds.len()));
    }
    for (i, target) in reference.to.iter().enumerate() {
        let same = reference
            .from
            .iter()
            .zip(&target.columns)
            .map(|(f, t)| format!("t{i}.{} = s.{}", quote(t), quote(f)))
            .collect::<Vec<_>>()
            .join(" AND ");
        conditions.push(format!(
            "NOT EXISTS (SELECT FROM {} t{i} WHERE {same})",
            target.table.quoted()
        ));
    }
    let text = from
        .iter()
        .map(|c| format!("{c}::text"))
        .collect::<Vec<_>>()
        .join(", ");
    let group = from.join(", ");
    let sql = format!(
        "SELECT concat_ws(', ', {text}), count(*) FROM {} s WHERE {} GROUP BY {group} ORDER BY {group}",
        source.target.quoted(),
        conditions.join(" AND "),
    );
    // runtime: built from the tables and columns of the mapping's reference (K81)
    let mut query = sqlx::query_as(AssertSqlSafe(sql));
    for bind in binds {
        query = match bind {
            Bind::Integer(v) => query.bind(v),
            Bind::Text(v) => query.bind(v),
            Bind::Boolean(v) => query.bind(v),
            Bind::Integers(v) => query.bind(v),
            Bind::Texts(v) => query.bind(v),
        };
    }
    query
}

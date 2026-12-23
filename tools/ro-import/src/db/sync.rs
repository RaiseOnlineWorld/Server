//! Bringing a group of linked tables to the state of their sources, within one transaction.
//!
//! The source rows are in temporary tables. Rows are deleted only when no foreign key holds them, so no
//! `ON DELETE` action ever fires, whatever it would do.

use sqlx::{AssertSqlSafe, PgConnection};

use super::catalog::ForeignKey;
use super::{count, execute};
use crate::error::ImportError;
use crate::ident::{TableName, quote};
use crate::mapping::Mapping;

/// The SQL of one table. `t` is the table, `s` the temporary table with its source rows.
#[derive(Debug)]
pub(crate) struct TableSql {
    name: TableName,
    table: String,
    stage: String,
    /// Column and type name, in mapping order.
    columns: Vec<(String, &'static str)>,
    key: Vec<String>,
    foreign_keys: Vec<ForeignKey>,
}

/// What happened to the rows of a table.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Changes {
    pub inserted: u64,
    pub updated: u64,
    pub deleted: u64,
}

/// How a table differs from its source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Differences {
    /// Source rows that are not in the table.
    pub missing: i64,
    /// Rows of the table that are not in the source.
    pub extra: i64,
    /// Rows with other values than the source.
    pub changed: i64,
}

impl TableSql {
    /// `number` makes the name of the temporary table unique within the transaction.
    pub fn new(mapping: &Mapping, number: usize, foreign_keys: &[ForeignKey]) -> Self {
        Self {
            name: mapping.target.clone(),
            table: mapping.target.quoted(),
            stage: format!("pg_temp.{}", quote(&format!("ro_import_stage_{number}"))),
            columns: mapping
                .columns
                .iter()
                .map(|c| (quote(&c.target), c.ty.sql_name()))
                .collect(),
            key: mapping.key.iter().map(|k| quote(k)).collect(),
            foreign_keys: foreign_keys
                .iter()
                .filter(|fk| fk.refers_to(&mapping.target))
                .cloned()
                .collect(),
        }
    }

    /// Creates the temporary table.
    pub fn create_stage(&self) -> String {
        let columns = join(&self.columns, ", ", |(name, ty)| format!("{name} {ty}"));
        let stage = &self.stage;
        format!("CREATE TEMPORARY TABLE {stage} ({columns}) ON COMMIT DROP")
    }

    /// Inserts one batch; one array parameter per column.
    pub fn fill_stage(&self) -> String {
        let arrays: Vec<String> = self
            .columns
            .iter()
            .enumerate()
            .map(|(i, (_, ty))| format!("${}::{ty}[]", i + 1))
            .collect();
        format!(
            "INSERT INTO {} ({}) SELECT * FROM UNNEST({})",
            self.stage,
            self.column_list(""),
            arrays.join(", ")
        )
    }

    /// The key index; a last guard against repeated keys.
    pub fn index_stage(&self) -> String {
        let key = self.key.join(", ");
        format!("ALTER TABLE {} ADD PRIMARY KEY ({key})", self.stage)
    }

    /// Statistics, which nothing else collects for a temporary table.
    pub fn analyze_stage(&self) -> String {
        format!("ANALYZE {}", self.stage)
    }

    /// Number of source rows.
    pub fn count_stage(&self) -> String {
        format!("SELECT count(*) FROM {}", self.stage)
    }

    fn column_list(&self, prefix: &str) -> String {
        join(&self.columns, ", ", |(name, _)| format!("{prefix}{name}"))
    }

    fn same_key(&self, a: &str, b: &str) -> String {
        join(&self.key, " AND ", |k| format!("{a}.{k} = {b}.{k}"))
    }

    /// Condition on `t`: the row is not in the source.
    fn left_source(&self) -> String {
        format!(
            "NOT EXISTS (SELECT FROM {} s WHERE {})",
            self.stage,
            self.same_key("s", "t")
        )
    }

    /// The columns outside the key; empty if the table is only a key.
    fn value_columns(&self) -> Vec<&String> {
        self.columns
            .iter()
            .map(|(name, _)| name)
            .filter(|name| !self.key.contains(name))
            .collect()
    }

    /// Condition on `t` and `s`: the values differ. `None` if there are no values.
    fn differs(&self) -> Option<String> {
        let columns = self.value_columns();
        let row = |prefix: &str| join(&columns, ", ", |c| format!("{prefix}.{c}"));
        (!columns.is_empty())
            .then(|| format!("ROW({}) IS DISTINCT FROM ROW({})", row("t"), row("s")))
    }

    /// Condition on `t`: a row `c` refers to it through `fk`. A row of the same table that leaves as
    /// well does not count if `survivors_only`.
    fn referenced_by(&self, fk: &ForeignKey, survivors_only: bool) -> String {
        let pairs: Vec<String> = fk
            .child_columns
            .iter()
            .zip(&fk.parent_columns)
            .map(|(child, parent)| format!("c.{} = t.{}", quote(child), quote(parent)))
            .collect();
        let survives = if survivors_only && fk.belongs_to(&self.name) {
            format!(
                " AND EXISTS (SELECT FROM {} k WHERE {})",
                self.stage,
                self.same_key("k", "c")
            )
        } else {
            String::new()
        };
        format!(
            "EXISTS (SELECT FROM {} c WHERE {}{survives})",
            fk.child(),
            pairs.join(" AND ")
        )
    }

    /// Condition on `t`: any foreign key holds the row.
    fn referenced(&self, survivors_only: bool) -> String {
        if self.foreign_keys.is_empty() {
            return "false".to_owned();
        }
        let any = join(&self.foreign_keys, " OR ", |fk| {
            self.referenced_by(fk, survivors_only)
        });
        format!("({any})")
    }
}

/// Locks tables for the rest of the transaction: no other writer, and no change of their structure or of
/// a foreign key that refers to them (`ADD FOREIGN KEY` needs the same lock on the referenced table).
/// Readers and foreign key checks go on.
pub(crate) async fn lock_tables(
    conn: &mut PgConnection,
    tables: &[&TableName],
) -> Result<(), sqlx::Error> {
    for table in tables {
        let lock = format!("LOCK TABLE {} IN SHARE ROW EXCLUSIVE MODE", table.quoted());
        execute(conn, lock).await?;
    }
    Ok(())
}

/// Deletes every row of a locked table (a table of a later build, `first_build`). Returns the deleted rows.
pub(crate) async fn empty_table(
    conn: &mut PgConnection,
    table: &TableName,
) -> Result<u64, sqlx::Error> {
    execute(conn, format!("DELETE FROM {}", table.quoted())).await
}

/// Synchronizes the tables of one group, parents first. The tables are locked with [`lock_tables`] and
/// the temporary tables are loaded.
pub(crate) async fn sync_group(
    conn: &mut PgConnection,
    tables: &[TableSql],
) -> Result<Vec<Changes>, ImportError> {
    let mut changes = vec![Changes::default(); tables.len()];
    for t in tables {
        // A foreign key check needs a share lock on the row it refers to. With these locks a new
        // reference is either committed, and then seen by the checks below, or it waits and fails.
        let lock = format!(
            "SELECT FROM {} t WHERE {} FOR UPDATE OF t",
            t.table,
            t.left_source()
        );
        execute(conn, lock).await?;
    }
    // First what nothing refers to, so a new row can take over a unique value.
    for (t, c) in tables.iter().zip(&mut changes).rev() {
        let delete = format!(
            "DELETE FROM {} t WHERE {} AND NOT {}",
            t.table,
            t.left_source(),
            t.referenced(false)
        );
        c.deleted += execute(conn, delete).await?;
    }
    for (t, c) in tables.iter().zip(&mut changes) {
        // Inserts come first: a changed row may refer to a new row of the same table.
        c.inserted = insert_new(conn, t).await.map_err(missing_reference)?;
        c.updated = update_changed(conn, t)
            .await
            .map_err(|e| changed_reference(t, e))?;
    }
    // Now no row of the group refers to a removed row, unless the sources contradict each other.
    for (t, c) in tables.iter().zip(&mut changes).rev() {
        refuse_referenced(conn, t).await?;
        let delete = format!("DELETE FROM {} t WHERE {}", t.table, t.left_source());
        c.deleted += execute(conn, delete).await?;
    }
    Ok(changes)
}

async fn insert_new(conn: &mut PgConnection, t: &TableSql) -> Result<u64, sqlx::Error> {
    let insert = format!(
        "INSERT INTO {table} ({columns}) SELECT {values} FROM {stage} s \
         WHERE NOT EXISTS (SELECT FROM {table} t WHERE {same_key})",
        table = t.table,
        columns = t.column_list(""),
        values = t.column_list("s."),
        stage = t.stage,
        same_key = t.same_key("t", "s"),
    );
    execute(conn, insert).await
}

async fn update_changed(conn: &mut PgConnection, t: &TableSql) -> Result<u64, sqlx::Error> {
    let Some(differs) = t.differs() else {
        return Ok(0);
    };
    let update = format!(
        "UPDATE {} t SET {} FROM {} s WHERE {} AND {differs}",
        t.table,
        join(&t.value_columns(), ", ", |c| format!("{c} = s.{c}")),
        t.stage,
        t.same_key("t", "s"),
    );
    execute(conn, update).await
}

/// Fails if a row that left the source is still referenced, with the keys of all such rows.
async fn refuse_referenced(conn: &mut PgConnection, t: &TableSql) -> Result<(), ImportError> {
    let blocked = format!("{} AND {}", t.left_source(), t.referenced(true));
    let select = format!(
        "SELECT ARRAY[{}] FROM {} t WHERE {blocked} ORDER BY {}",
        join(&t.key, ", ", |k| format!("t.{k}::text")),
        t.table,
        join(&t.key, ", ", |k| format!("t.{k}")),
    );
    // runtime: built from the table and key columns of the mapping (K81)
    let keys: Vec<Vec<String>> = sqlx::query_scalar(AssertSqlSafe(select))
        .fetch_all(&mut *conn)
        .await?;
    if keys.is_empty() {
        return Ok(());
    }
    let mut referenced_by = Vec::new();
    for fk in &t.foreign_keys {
        let rows = format!(
            "SELECT count(*) FROM {} t WHERE {} AND {}",
            t.table,
            t.left_source(),
            t.referenced_by(fk, true)
        );
        if count(conn, rows).await? > 0 {
            referenced_by.push(fk.describe());
        }
    }
    Err(ImportError::BlockedDelete {
        table: t.name.to_string(),
        keys: keys
            .into_iter()
            .map(|key| match key.as_slice() {
                [single] => single.clone(),
                _ => format!("({})", key.join(", ")),
            })
            .collect(),
        referenced_by,
    })
}

/// Number of rows of the table.
pub(crate) async fn count_rows(conn: &mut PgConnection, t: &TableSql) -> Result<i64, sqlx::Error> {
    count(conn, format!("SELECT count(*) FROM {}", t.table)).await
}

/// The rows of a table that no source is loaded for (a table of a later build, `first_build`).
pub(crate) async fn table_rows(
    conn: &mut PgConnection,
    table: &TableName,
) -> Result<i64, sqlx::Error> {
    count(conn, format!("SELECT count(*) FROM {}", table.quoted())).await
}

/// Compares the table with the loaded source rows.
pub(crate) async fn compare(
    conn: &mut PgConnection,
    t: &TableSql,
) -> Result<Differences, sqlx::Error> {
    let missing = format!(
        "SELECT count(*) FROM {} s WHERE NOT EXISTS (SELECT FROM {} t WHERE {})",
        t.stage,
        t.table,
        t.same_key("t", "s")
    );
    let extra = format!(
        "SELECT count(*) FROM {} t WHERE {}",
        t.table,
        t.left_source()
    );
    let changed = match t.differs() {
        None => 0,
        Some(differs) => {
            let changed = format!(
                "SELECT count(*) FROM {} t JOIN {} s ON {} WHERE {differs}",
                t.table,
                t.stage,
                t.same_key("t", "s")
            );
            count(conn, changed).await?
        }
    };
    Ok(Differences {
        missing: count(conn, missing).await?,
        extra: count(conn, extra).await?,
        changed,
    })
}

/// Turns a foreign key violation into an error that names the row.
pub(crate) fn missing_reference(error: sqlx::Error) -> ImportError {
    let found = error
        .as_database_error()
        .filter(|e| e.is_foreign_key_violation())
        .and_then(|e| e.try_downcast_ref::<sqlx::postgres::PgDatabaseError>())
        .map(|e| ImportError::MissingReference {
            table: format!("{}.{}", e.schema().unwrap_or("?"), e.table().unwrap_or("?")),
            constraint: e.constraint().unwrap_or("?").to_owned(),
            detail: e.detail().unwrap_or(e.message()).to_owned(),
        });
    found.unwrap_or(ImportError::Db(error))
}

/// SQLSTATE of a refused `ON UPDATE RESTRICT` / `ON DELETE RESTRICT`.
const RESTRICT_VIOLATION: &str = "23001";

/// An error of the update of `t`: a foreign key of another table that refuses the changed values is
/// named as such ([`ImportError::ReferencedValueChanged`]); anything else as [`missing_reference`].
fn changed_reference(t: &TableSql, error: sqlx::Error) -> ImportError {
    let table = t.name.to_string();
    let found = error
        .as_database_error()
        .filter(|e| e.is_foreign_key_violation() || e.code().as_deref() == Some(RESTRICT_VIOLATION))
        .and_then(|e| e.try_downcast_ref::<sqlx::postgres::PgDatabaseError>())
        .map(|e| {
            (
                format!("{}.{}", e.schema().unwrap_or("?"), e.table().unwrap_or("?")),
                e.constraint().unwrap_or("?").to_owned(),
                e.detail().unwrap_or(e.message()).to_owned(),
            )
        })
        .filter(|(referencing, _, _)| *referencing != table);
    match found {
        Some((referencing, constraint, detail)) => ImportError::ReferencedValueChanged {
            table,
            referencing,
            constraint,
            detail,
        },
        None => missing_reference(error),
    }
}

fn join<T>(items: &[T], separator: &str, show: impl Fn(&T) -> String) -> String {
    items.iter().map(show).collect::<Vec<_>>().join(separator)
}

//! Tables and foreign keys as the database catalog describes them. The catalog queries are checked
//! at compile time (K81); `!` marks expressions over catalog columns that are never NULL, which sqlx
//! cannot infer.

use sqlx::PgConnection;

use crate::ident::{TableName, quote};

/// A column of a real table.
#[derive(Debug, Clone)]
pub(crate) struct RealColumn {
    pub name: String,
    /// As `format_type()` prints it.
    pub ty: String,
    pub not_null: bool,
    pub has_default: bool,
    /// Computed by the database: a generated column or `GENERATED ALWAYS AS IDENTITY`.
    pub generated: bool,
    /// Any kind of identity column.
    pub identity: bool,
}

/// A real table.
#[derive(Debug, Clone)]
pub(crate) struct RealTable {
    pub columns: Vec<RealColumn>,
    /// In key order; empty without a primary key.
    pub primary_key: Vec<String>,
}

/// A foreign key to a table in `content`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ForeignKey {
    pub name: String,
    pub child_schema: String,
    pub child_table: String,
    pub child_columns: Vec<String>,
    /// Table in `content`.
    pub parent_table: String,
    /// In the order of `child_columns`.
    pub parent_columns: Vec<String>,
    /// `ON UPDATE` action, `pg_constraint.confupdtype`: `a` no action, `r` restrict, `c` cascade,
    /// `n` set null, `d` set default.
    pub update_action: String,
}

impl ForeignKey {
    /// `true` if it refers to `table`.
    pub fn refers_to(&self, table: &TableName) -> bool {
        self.parent_table == table.table()
    }

    /// `true` if it belongs to `table`, which is in `content` like every imported table.
    pub fn belongs_to(&self, table: &TableName) -> bool {
        self.child_schema == table.schema().as_str() && self.child_table == table.table()
    }

    /// The table that holds the foreign key, quoted.
    pub fn child(&self) -> String {
        format!("{}.{}", quote(&self.child_schema), quote(&self.child_table))
    }

    /// `schema.table (constraint)` for messages.
    pub fn describe(&self) -> String {
        format!("{}.{} ({})", self.child_schema, self.child_table, self.name)
    }
}

/// Reads a table; `None` if it does not exist or is not a table (a view, for example).
pub(crate) async fn table(
    conn: &mut PgConnection,
    name: &TableName,
) -> Result<Option<RealTable>, sqlx::Error> {
    let quoted = name.quoted();
    let is_table = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT FROM pg_class WHERE oid = to_regclass($1) AND relkind IN ('r', 'p'))
               AS "is_table!""#,
        quoted
    )
    .fetch_one(&mut *conn)
    .await?;
    if !is_table {
        return Ok(None);
    }
    let columns = sqlx::query_as!(
        RealColumn,
        r#"SELECT attname::text AS "name!", format_type(atttypid, atttypmod) AS "ty!",
                attnotnull AS "not_null!", atthasdef AS "has_default!",
                attgenerated <> '' OR attidentity = 'a' AS "generated!",
                attidentity <> '' AS "identity!"
         FROM pg_attribute
         WHERE attrelid = to_regclass($1) AND attnum > 0 AND NOT attisdropped ORDER BY attnum"#,
        quoted
    )
    .fetch_all(&mut *conn)
    .await?;
    let primary_key = sqlx::query_scalar!(
        r#"SELECT a.attname::text AS "name!" FROM pg_constraint c
         CROSS JOIN LATERAL unnest(c.conkey) WITH ORDINALITY AS k (attnum, position)
         JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attnum = k.attnum
         WHERE c.conrelid = to_regclass($1) AND c.contype = 'p' ORDER BY k.position"#,
        quoted
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(Some(RealTable {
        columns,
        primary_key,
    }))
}

/// Every foreign key that refers to a table in `content`, from any schema and with any action.
/// The copies PostgreSQL keeps for the partitions of a partitioned table (`conparentid <> 0`) are
/// left out: the key of the partitioned table covers them.
pub(crate) async fn foreign_keys_to_content(
    conn: &mut PgConnection,
) -> Result<Vec<ForeignKey>, sqlx::Error> {
    sqlx::query_as!(
        ForeignKey,
        r#"SELECT c.conname::text AS "name!", cn.nspname::text AS "child_schema!",
                ct.relname::text AS "child_table!", pt.relname::text AS "parent_table!",
                ARRAY(SELECT a.attname::text FROM unnest(c.conkey) WITH ORDINALITY AS k (attnum, position)
                      JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attnum = k.attnum
                      ORDER BY k.position) AS "child_columns!",
                ARRAY(SELECT a.attname::text FROM unnest(c.confkey) WITH ORDINALITY AS k (attnum, position)
                      JOIN pg_attribute a ON a.attrelid = c.confrelid AND a.attnum = k.attnum
                      ORDER BY k.position) AS "parent_columns!",
                c.confupdtype::text AS "update_action!"
         FROM pg_constraint c
         JOIN pg_class ct ON ct.oid = c.conrelid JOIN pg_namespace cn ON cn.oid = ct.relnamespace
         JOIN pg_class pt ON pt.oid = c.confrelid JOIN pg_namespace pn ON pn.oid = pt.relnamespace
         WHERE c.contype = 'f' AND pn.nspname = 'content' AND c.conparentid = 0
         ORDER BY cn.nspname, ct.relname, c.conname"#
    )
    .fetch_all(conn)
    .await
}

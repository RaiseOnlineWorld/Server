//! Companion server-setting tables (K52, `_format.md` section 1): `<parent>_server_setting`, kind
//! `server_owned`, keyed like its imported parent and without a foreign key to it. The import never
//! writes them; the report lists their rows whose parent row is gone.

use sqlx::{AssertSqlSafe, PgConnection};

use super::catalog;
use crate::error::{ImportError, SchemaProblem};
use crate::ident::quote;
use crate::mapping::{Kind, Mapping};

/// The suffix that makes a `server_owned` table the companion of the imported table before it.
pub(crate) const COMPANION_SUFFIX: &str = "_server_setting";

/// The imported parent of `mapping` among `imported`, if `mapping` is a companion table.
pub(crate) fn parent_of<'a>(mapping: &Mapping, imported: &'a [&'a Mapping]) -> Option<&'a Mapping> {
    if mapping.kind != Kind::ServerOwned {
        return None;
    }
    let parent = mapping.target.table().strip_suffix(COMPANION_SUFFIX)?;
    imported.iter().copied().find(|p| {
        p.kind == Kind::Imported
            && p.target.schema() == mapping.target.schema()
            && p.target.table() == parent
    })
}

/// The keys of the rows of `companion` that have no row in `parent`, in key order; each key is its
/// columns as text, joined with ", ". Fails if the companion table does not exist or lacks a key
/// column of its parent, or has it with another type (the parent was compared with its mapping
/// before, so the mapping gives the parent's type).
pub(crate) async fn orphan_keys(
    conn: &mut PgConnection,
    companion: &Mapping,
    parent: &Mapping,
) -> Result<Vec<String>, ImportError> {
    let problems = match catalog::table(conn, &companion.target).await? {
        None => vec![SchemaProblem::MissingTable],
        Some(real) => parent
            .key_columns()
            .filter_map(
                |key| match real.columns.iter().find(|c| c.name == key.target) {
                    None => Some(SchemaProblem::MissingColumn(key.target.clone())),
                    Some(c) if c.ty != key.ty.sql_name() => Some(SchemaProblem::KeyTypeDiffers {
                        column: key.target.clone(),
                        database: c.ty.clone(),
                        parent: key.ty.sql_name().to_owned(),
                    }),
                    Some(_) => None,
                },
            )
            .collect(),
    };
    if !problems.is_empty() {
        return Err(ImportError::Schema {
            table: companion.target.to_string(),
            problems,
        });
    }
    let key: Vec<String> = parent.key.iter().map(|k| quote(k)).collect();
    let text = key
        .iter()
        .map(|k| format!("s.{k}::text"))
        .collect::<Vec<_>>()
        .join(", ");
    let same = key
        .iter()
        .map(|k| format!("p.{k} = s.{k}"))
        .collect::<Vec<_>>()
        .join(" AND ");
    let order = key
        .iter()
        .map(|k| format!("s.{k}"))
        .collect::<Vec<_>>()
        .join(", ");
    let sql = format!(
        "SELECT concat_ws(', ', {text}) FROM {} s WHERE NOT EXISTS (SELECT FROM {} p WHERE {same}) ORDER BY {order}",
        companion.target.quoted(),
        parent.target.quoted(),
    );
    // runtime: built from the companion and parent tables of the mappings (K81)
    Ok(sqlx::query_scalar(AssertSqlSafe(sql))
        .fetch_all(conn)
        .await?)
}

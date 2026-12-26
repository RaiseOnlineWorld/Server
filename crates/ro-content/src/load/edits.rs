//! The values GMs edited (`content.imported_value_override`, Phase 8 Task 22c): read before the tables they
//! lie over, laid over each row between reading and converting it ([`lay!`]), and sifted when the content
//! breaks a rule with them.

use sqlx::PgConnection;

use super::{is_database_fault, read_over};
use crate::overrides::window::rows::client_rows;
use crate::overrides::{OverrideLayer, Sieve, StoredOverride};
use crate::{Content, ContentError};

/// Lays the edited values over the row `$r`, which the loader has just read: each named column of
/// `$table` through the method of [`crate::overrides::RowLayer`] that has its type. A column of
/// `EditTable::columns` that is missing here is reported as "never asked for".
macro_rules! lay {
    ($layer:expr, $table:ident $key:expr, $r:ident { $($method:ident: $($column:ident)+;)+ }) => {
        let mut row = $layer.row(crate::overrides::EditTable::$table, $key);
        $($($r.$column = row.$method(stringify!($column), $r.$column);)+)+
    };
}
pub(super) use lay;

/// The stored edits, the oldest first.
async fn read_stored(conn: &mut PgConnection) -> Result<Vec<StoredOverride>, ContentError> {
    const TABLE: &str = "imported_value_override";
    let rows = sqlx::query!(
        "SELECT override_id, table_name, row_key::text AS \"row_key!\", column_name, \
         value::text AS \"value!\", is_enabled \
         FROM content.imported_value_override ORDER BY updated_at, override_id"
    )
    .fetch_all(&mut *conn)
    .await?;
    let json = |column, text: &str| {
        serde_json::from_str(text).map_err(|_| super::invalid_text(TABLE, column, text))
    };
    rows.into_iter()
        .map(|r| {
            Ok(StoredOverride {
                id: r.override_id,
                row_key: json("row_key", &r.row_key)?,
                value: json("value", &r.value)?,
                table_name: r.table_name,
                column_name: r.column_name,
                is_enabled: r.is_enabled,
            })
        })
        .collect()
}

/// The content with every edit that can lie over it. **An edit never keeps the server down:** when the
/// content breaks a rule with the edits and is sound without them, the edits that break it are found by
/// loading again with half of them, a quarter and so on, and set aside with the rule's message
/// (`Content::edits`). Of two edits that only break a rule together, the later one goes. The imported
/// tables themselves are held to every rule as before.
///
/// # Errors
/// A database error, or a fault of the imported tables, with no edit over them.
pub(super) async fn read_with_edits(conn: &mut PgConnection) -> Result<Content, ContentError> {
    let stored = read_stored(conn).await?;
    let mut sieve = Sieve::new(&stored);
    let mut sound = None;
    while let Some(trial) = sieve.trial() {
        let mut layer = OverrideLayer::new(trial);
        match read_over(conn, &mut layer).await {
            Ok(content) => {
                let report = layer.finish();
                sieve.passed();
                sound = Some((content, report));
            }
            Err(error) if is_database_fault(&error) || trial.is_empty() => return Err(error),
            Err(error) => sieve.failed(&error.to_string()),
        }
    }
    let (mut content, mut report) = sound.ok_or(ContentError::NotImported)?;
    report.set_aside.splice(0..0, sieve.into_set_aside());
    content.client_rows = client_rows(conn, &stored, &report.applied).await?;
    content.edits = report;
    Ok(content)
}

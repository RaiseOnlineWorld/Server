//! The rows of the game's GM window from the database: a row as it is in force, the values GMs laid over the
//! imported ones included.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use ro_db::content_edit;
use serde_json::{Map, Value};
use sqlx::{AssertSqlSafe, PgConnection};

use super::{DoesNotFit, DropSlot, WindowRow};
use crate::ContentError;
use crate::overrides::{Applied, EditTable, RowKey, StoredOverride};

/// The name both set tables have in the client's struct.
const SET_KEY: &str = "item_set_id";

fn broken(table: EditTable, text: &str) -> ContentError {
    ContentError::InvalidValue {
        table: table.name(),
        column: "row",
        value: crate::InvalidValue::Text(text.to_owned()),
    }
}

fn object(table: EditTable, text: &str) -> Result<Map<String, Value>, ContentError> {
    match serde_json::from_str(text) {
        Ok(Value::Object(row)) => Ok(row),
        _ => Err(broken(table, text)),
    }
}

/// The page of `row`, whose edited values are laid over it already.
fn page(
    table: EditTable,
    key: i32,
    mut row: Map<String, Value>,
) -> Option<Result<WindowRow, DoesNotFit>> {
    if table == EditTable::ItemSetExtra {
        row.insert(SET_KEY.to_owned(), Value::from(key));
    }
    WindowRow::read(table, &row)
}

/// The rows `keys` of `table` as the import wrote them.
async fn imported(
    conn: &mut PgConnection,
    table: EditTable,
    keys: &[i32],
) -> Result<BTreeMap<i32, Map<String, Value>>, ContentError> {
    let [key] = table.key_columns() else {
        return Ok(BTreeMap::new());
    };
    // runtime: the table is one of `EditTable`; both names are constants of this crate, nothing of the
    // request is part of the statement (K81)
    let sql = format!(
        "SELECT t.{key}, to_jsonb(t)::text FROM content.{} t WHERE t.{key} = ANY($1)",
        table.name()
    );
    let rows: Vec<(i32, String)> = sqlx::query_as(AssertSqlSafe(sql))
        .bind(keys)
        .fetch_all(&mut *conn)
        .await?;
    rows.into_iter()
        .map(|(key, text)| Ok((key, object(table, &text)?)))
        .collect()
}

/// The row `key` of `table` as the window shows it; `None` when there is none, or no page for the table.
///
/// # Errors
/// A database error; a stored value that is no JSON.
pub async fn window_row(
    conn: &mut PgConnection,
    table: EditTable,
    key: i32,
) -> Result<Option<Result<WindowRow, DoesNotFit>>, ContentError> {
    let Some(mut row) = imported(conn, table, &[key]).await?.remove(&key) else {
        return Ok(None);
    };
    let Some(stored_key) = table.key_to_json(RowKey::one(key)) else {
        return Ok(None);
    };
    let over = content_edit::overrides_of_row(conn, table.name(), &stored_key.to_string()).await?;
    for (column, text) in over {
        let value = serde_json::from_str(&text).map_err(|_| broken(table, &text))?;
        row.insert(column, value);
    }
    Ok(page(table, key, row))
}

/// The slots of the drop table `index`; `None` when no monster has it.
///
/// # Errors
/// A database error.
pub async fn drop_slots(
    conn: &mut PgConnection,
    index: i32,
) -> Result<Option<Vec<DropSlot>>, ContentError> {
    let rows = sqlx::query!(
        r#"SELECT s.slot_number AS "slot_number?", s.item_id AS "item_id?",
                  s.drop_group_id AS "drop_group_id?", s.drop_rate AS "drop_rate?",
                  s.rune_type AS "rune_type?"
           FROM content.monster_drop_table t
           LEFT JOIN content.monster_drop_slot s ON s.drop_table_id = t.drop_table_id
           WHERE t.drop_table_id = $1 ORDER BY s.slot_number"#,
        index
    )
    .fetch_all(&mut *conn)
    .await?;
    if rows.is_empty() {
        return Ok(None);
    }
    let slots = rows.into_iter().filter_map(|row| {
        Some(DropSlot {
            number: row.slot_number?,
            gives: row.item_id.or(row.drop_group_id).unwrap_or(0),
            rate: row.drop_rate,
            runes: row.rune_type?,
        })
    });
    Ok(Some(slots.collect()))
}

/// Whether clients are told of an edit of `table`: they have a message for a skill's and a trigger's row, and
/// none for an item's, a set's or a drop's that a player's client reads.
const fn is_told(table: EditTable) -> bool {
    matches!(
        table,
        EditTable::Magic
            | EditTable::MagicTrigger
            | EditTable::MagicType1
            | EditTable::MagicType2
            | EditTable::MagicType3
            | EditTable::MagicType4
            | EditTable::MagicType5
            | EditTable::MagicType6
            | EditTable::MagicType7
            | EditTable::MagicType8
            | EditTable::MagicType9
            | EditTable::MagicType18
    )
}

/// The skill and trigger rows that were ever edited, as they are in force with the edits `applied`: also those
/// whose edits were all taken back, so that a client that was told of the edit is told of the old value, also one
/// that changed the map meanwhile.
///
/// A row that the client's struct has no room for, and one that the import no longer has, is left out: the
/// clients then show their own, and the server does not stay down for it.
///
/// # Errors
/// A database error.
pub(crate) async fn client_rows(
    conn: &mut PgConnection,
    stored: &[StoredOverride],
    applied: &[Applied],
) -> Result<Vec<Arc<WindowRow>>, ContentError> {
    let mut touched: BTreeMap<EditTable, BTreeSet<i32>> = BTreeMap::new();
    for edit in stored {
        let Some(table) = EditTable::from_name(&edit.table_name).filter(|t| is_told(*t)) else {
            continue;
        };
        if let Some(key) = table.key_from_json(&edit.row_key) {
            touched.entry(table).or_default().insert(key.first);
        }
    }
    let mut out = Vec::new();
    for (table, keys) in touched {
        let keys: Vec<i32> = keys.into_iter().collect();
        for (key, mut row) in imported(conn, table, &keys).await? {
            for edit in applied {
                let cell = edit.cell;
                if (cell.table, cell.row) != (table, RowKey::one(key)) {
                    continue;
                }
                if let Some(value) = edit.value.to_json() {
                    row.insert(cell.column.to_owned(), value);
                }
            }
            if let Some(Ok(row)) = page(table, key, row) {
                out.push(Arc::new(row));
            }
        }
    }
    Ok(out)
}

//! The editor's side of the database (Phase 8 Tasks 22a and 22b): the state of the rows an edit is planned
//! against, the writes of a plan, and the history. Everything runs on the connection of the caller's one
//! `REPEATABLE READ` transaction: what was read is what is written over, or the commit fails.

use std::collections::BTreeMap;

use jiff::Timestamp;
use ro_db::content_edit::{self, ContentEditFilter, ContentEditRow, NewContentEdit};
use ro_db::{DbError, PgPool};
use serde_json::Value;
use sqlx::{AssertSqlSafe, PgConnection, Postgres, Transaction};

use super::edit::{CellChange, CurrentCell, EditId, EditPlan, EditRefusal, LastChange};
use super::rows::{NewRow, RowAfter, RowChange, StoredRowEdit, WHOLE_ROW};
use super::table::{Cell, EditTable, RowKey, Store};
use super::undo::StoredEdit;
use super::value::CellValue;
use crate::ContentError;

/// The editable columns of one row as they stand.
pub type CurrentRow = BTreeMap<&'static str, CurrentCell>;

/// The most edits an undo looks through; more need a later time.
pub const MAX_UNDONE: i64 = 5_000;

fn stored(table: &'static str, column: &'static str, text: &str) -> ContentError {
    ContentError::InvalidValue {
        table,
        column,
        value: crate::InvalidValue::Text(text.to_owned()),
    }
}

fn json(column: &'static str, text: &str) -> Result<Value, ContentError> {
    serde_json::from_str(text).map_err(|_| stored("content_edit", column, text))
}

/// A stored value of `cell`'s column.
fn value_of(cell: Cell, column: &'static str, text: &str) -> Result<CellValue, ContentError> {
    let json = json(column, text)?;
    cell.table
        .column(cell.column)
        .and_then(|c| CellValue::from_json(c.kind, &json))
        .ok_or_else(|| stored("content_edit", column, text))
}

/// The key of `cell`'s row as it is stored.
fn key_text(table: EditTable, row: RowKey) -> Result<String, ContentError> {
    table
        .key_to_json(row)
        .map(|key| key.to_string())
        .ok_or_else(|| stored("content_edit", "row_key", "a key of another table"))
}

/// The two parts of a key as the statements bind them; the second is 0 for a table with one.
fn condition(table: EditTable) -> String {
    match table.key_columns() {
        [first, second] => format!("{first} = $1 AND {second} = $2"),
        [first, ..] => format!("{first} = $1 AND $2::integer IS NOT NULL"),
        [] => "false".to_owned(),
    }
}

/// Opens the transaction of an edit.
///
/// # Errors
/// A database error.
pub async fn begin(pool: &PgPool) -> Result<Transaction<'static, Postgres>, ContentError> {
    let mut tx = pool.begin().await?;
    // runtime: transaction control (K81)
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ")
        .execute(&mut *tx)
        .await?;
    Ok(tx)
}

/// Commits it.
///
/// # Errors
/// A database error; with [`DbError::CommitUnknown`] the edit may stand or not.
pub async fn commit(tx: Transaction<'static, Postgres>) -> Result<(), DbError> {
    tx.commit().await.map_err(DbError::commit)
}

/// The row `row` of `table` with what lies over it and who changed it last; `None` when there is none.
///
/// # Errors
/// A database error; a stored value the column cannot hold.
pub async fn current_row(
    conn: &mut PgConnection,
    table: EditTable,
    row: RowKey,
) -> Result<Option<CurrentRow>, ContentError> {
    // runtime: the table is one of `EditTable`; both names are constants of this crate, nothing of the
    // request is part of the statement (K81)
    let sql = format!(
        "SELECT to_jsonb(t)::text FROM content.{} t WHERE {}",
        table.name(),
        condition(table)
    );
    let found: Option<String> = sqlx::query_scalar(AssertSqlSafe(sql))
        .bind(row.first)
        .bind(row.second.unwrap_or(0))
        .fetch_optional(&mut *conn)
        .await?;
    let Some(found) = found else {
        return Ok(None);
    };
    let values = json("row", &found)?;
    let key = key_text(table, row)?;
    let over = match table.store() {
        Store::Override => content_edit::overrides_of_row(conn, table.name(), &key).await?,
        Store::OwnRow => Vec::new(),
    };
    let last = content_edit::last_edits_of_row(conn, table.name(), &key).await?;
    let mut current = CurrentRow::new();
    for column in table.columns() {
        let cell = Cell {
            table,
            row,
            column: column.name,
        };
        let row_value = values
            .get(column.name)
            .and_then(|value| CellValue::from_json(column.kind, value))
            .ok_or_else(|| stored(table.name(), column.name, "no value of its type"))?;
        let overridden = over
            .iter()
            .find(|(name, _)| name == column.name)
            .map(|(_, text)| value_of(cell, "value", text))
            .transpose()?;
        let last = match last.iter().find(|edit| edit.column_name == column.name) {
            Some(edit) => {
                let replaced = match &edit.old_value {
                    Some(text) => value_of(cell, "old_value", text)?,
                    None => row_value,
                };
                Some(LastChange {
                    edit: EditId(edit.id),
                    account: edit.account,
                    at_ms: edit.at.as_millisecond(),
                    replaced,
                })
            }
            None => None,
        };
        current.insert(
            column.name,
            CurrentCell {
                row_value,
                overridden,
                last,
            },
        );
    }
    Ok(Some(current))
}

/// The whole row `row` of `table` as `to_jsonb` gives it; `None` when there is none.
///
/// # Errors
/// A database error; a stored row that is no JSON.
pub async fn whole_row(
    conn: &mut PgConnection,
    table: EditTable,
    row: RowKey,
) -> Result<Option<Value>, ContentError> {
    // runtime: the table is one of `EditTable`; both names are constants of this crate, nothing of the
    // request is part of the statement (K81)
    let sql = format!(
        "SELECT to_jsonb(t)::text FROM content.{} t WHERE {}",
        table.name(),
        condition(table)
    );
    let found: Option<String> = sqlx::query_scalar(AssertSqlSafe(sql))
        .bind(row.first)
        .bind(row.second.unwrap_or(0))
        .fetch_optional(&mut *conn)
        .await?;
    found.map(|text| json("row", &text)).transpose()
}

/// Whether `content.{table}` has a row whose `column` is `id`.
async fn exists(
    conn: &mut PgConnection,
    table: &'static str,
    column: &'static str,
    id: i64,
) -> Result<bool, ContentError> {
    // runtime: table and column are constants of this module, the number is bound (K81)
    let sql = format!("SELECT EXISTS (SELECT 1 FROM content.{table} WHERE {column} = $1::bigint)");
    let found: bool = sqlx::query_scalar(AssertSqlSafe(sql))
        .bind(id)
        .fetch_one(&mut *conn)
        .await?;
    Ok(found)
}

/// What the new row `new` names and the database does not hold: the monster's drop table, the group, the item.
/// The tables' own keys would refuse the row too, but as a fault of the database.
///
/// # Errors
/// A database error.
pub async fn missing_reference(
    conn: &mut PgConnection,
    new: &NewRow,
) -> Result<Option<EditRefusal>, ContentError> {
    let mut wanted: Vec<(&'static str, &'static str, &'static str, i64)> = Vec::new();
    match new.table {
        EditTable::MonsterDropSlot => wanted.push((
            "drop table",
            "monster_drop_table",
            "drop_table_id",
            i64::from(new.row.first),
        )),
        EditTable::MonsterDropGroupItem => wanted.push((
            "drop group",
            "monster_drop_group",
            "drop_group_id",
            i64::from(new.row.first),
        )),
        _ => {}
    }
    for (name, value) in &new.values {
        let CellValue::Integer(id) = *value else {
            continue;
        };
        match *name {
            "item_id" => wanted.push(("item", "item", "item_id", id)),
            "drop_group_id" => {
                wanted.push(("drop group", "monster_drop_group", "drop_group_id", id))
            }
            _ => {}
        }
    }
    for (what, table, column, id) in wanted {
        if !exists(conn, table, column, id).await? {
            return Ok(Some(EditRefusal::Missing { what, id }));
        }
    }
    Ok(None)
}

/// Writes every change of `plan` and its line of the history. Nothing is committed.
///
/// # Errors
/// A database error; [`ContentError::InvalidValue`] for a time or a value JSON cannot hold.
pub async fn write_plan(conn: &mut PgConnection, plan: &EditPlan) -> Result<(), ContentError> {
    let at = Timestamp::from_millisecond(plan.editor.at_ms)
        .map_err(|_| stored("content_edit", "occurred_at", "out of range"))?;
    for change in &plan.changes {
        let cell = change.cell;
        let text = |value: Option<CellValue>| {
            value
                .map(|value| {
                    value
                        .to_json()
                        .map(|json| json.to_string())
                        .ok_or_else(|| stored(cell.table.name(), cell.column, "not finite"))
                })
                .transpose()
        };
        let edit = NewContentEdit {
            at,
            account: plan.editor.account,
            table_name: cell.table.name(),
            row_key: key_text(cell.table, cell.row)?,
            column_name: cell.column,
            old_value: text(change.old)?,
            new_value: text(change.new)?,
            reverts: change.reverts.map(|id| id.0),
            reason: plan.editor.reason.clone(),
        };
        match cell.table.store() {
            Store::Override => content_edit::write_override(conn, &edit).await?,
            Store::OwnRow => write_own_row(conn, change).await?,
        }
        content_edit::insert_edit(conn, &edit).await?;
    }
    for change in &plan.rows {
        write_row(conn, change).await?;
        let after = whole_row(conn, change.table, change.row).await?;
        let edit = NewContentEdit {
            at,
            account: plan.editor.account,
            table_name: change.table.name(),
            row_key: key_text(change.table, change.row)?,
            column_name: WHOLE_ROW,
            old_value: change.old.as_ref().map(Value::to_string),
            new_value: after.as_ref().map(Value::to_string),
            reverts: change.reverts.map(|id| id.0),
            reason: plan.editor.reason.clone(),
        };
        content_edit::insert_edit(conn, &edit).await?;
    }
    Ok(())
}

/// Removes, adds or puts back one row: the old one only as it was planned against, exactly.
async fn write_row(conn: &mut PgConnection, change: &RowChange) -> Result<(), ContentError> {
    let table = change.table;
    let name = table.name();
    let row = change.row;
    if let Some(old) = &change.old {
        // runtime: table and key columns are constants of this crate, the row is bound (K81)
        let sql = format!(
            "DELETE FROM content.{name} t WHERE {} AND to_jsonb(t) = $3::text::jsonb",
            condition(table)
        );
        let removed = sqlx::query(AssertSqlSafe(sql))
            .bind(row.first)
            .bind(row.second.unwrap_or(0))
            .bind(old.to_string())
            .execute(&mut *conn)
            .await?;
        if removed.rows_affected() != 1 {
            return Err(stored(name, WHOLE_ROW, "the row was changed meanwhile"));
        }
    }
    match &change.new {
        None => {}
        Some(RowAfter::Whole(whole)) => {
            // runtime: the table is one of `EditTable`, the row is bound; its column names are the table's
            // own, as `to_jsonb` wrote them (K81)
            let sql = format!(
                "INSERT INTO content.{name} SELECT * FROM jsonb_populate_record(NULL::content.{name}, $1::text::jsonb)"
            );
            sqlx::query(AssertSqlSafe(sql))
                .bind(whole.to_string())
                .execute(&mut *conn)
                .await?;
        }
        Some(RowAfter::New(values)) => {
            let mut columns: Vec<&str> = table.key_columns().to_vec();
            columns.extend(values.iter().map(|(column, _)| *column));
            let places: Vec<String> = (1..=columns.len())
                .map(|place| format!("${place}::bigint"))
                .collect();
            // runtime: table, key and columns are constants of this crate (`EditTable::key_columns`,
            // `EditTable::new_row_columns`), the values are bound (K81)
            let sql = format!(
                "INSERT INTO content.{name} ({}) VALUES ({})",
                columns.join(", "),
                places.join(", ")
            );
            let mut insert = sqlx::query(AssertSqlSafe(sql)).bind(i64::from(row.first));
            if let Some(second) = row.second {
                insert = insert.bind(i64::from(second));
            }
            for (column, value) in values {
                let number = match *value {
                    CellValue::Integer(n) => Some(n),
                    CellValue::Null => None,
                    CellValue::Real(_) => return Err(stored(name, column, "a real")),
                };
                insert = insert.bind(number);
            }
            insert.execute(&mut *conn).await?;
        }
    }
    Ok(())
}

/// The operator's own tables hold whole numbers only. A chance or a weight loses its measurement in the same
/// statement ([`EditTable::measured_with`], K239).
async fn write_own_row(conn: &mut PgConnection, change: &CellChange) -> Result<(), ContentError> {
    let cell = change.cell;
    let number = match change.becomes {
        CellValue::Integer(n) => Some(n),
        CellValue::Null => None,
        CellValue::Real(_) => return Err(stored(cell.table.name(), cell.column, "a real")),
    };
    let emptied: String = cell
        .table
        .measured_with(cell.column)
        .iter()
        .map(|measured| format!(", {measured} = NULL"))
        .collect();
    // runtime: table, key and columns are constants of this crate (`Cell::column` is a name of
    // `EditTable::columns`, the emptied ones of `EditTable::measured_with`), the values are bound (K81)
    let sql = format!(
        "UPDATE content.{} SET {} = $3::bigint{emptied} WHERE {}",
        cell.table.name(),
        cell.column,
        condition(cell.table)
    );
    let written = sqlx::query(AssertSqlSafe(sql))
        .bind(cell.row.first)
        .bind(cell.row.second.unwrap_or(0))
        .bind(number)
        .execute(&mut *conn)
        .await?;
    if written.rows_affected() == 1 {
        Ok(())
    } else {
        Err(stored(cell.table.name(), cell.column, "the row is gone"))
    }
}

/// An edit of the history as the undo plans with it; `None` for one of a table or a column that this server
/// no longer edits.
///
/// # Errors
/// A stored value the column cannot hold.
pub fn stored_edit(row: &ContentEditRow) -> Result<Option<StoredEdit>, ContentError> {
    let cell = EditTable::from_name(&row.table_name).and_then(|table| {
        let key: Value = serde_json::from_str(&row.row_key).ok()?;
        Some(Cell {
            table,
            row: table.key_from_json(&key)?,
            column: table.column(&row.column_name)?.name,
        })
    });
    let Some(cell) = cell else {
        return Ok(None);
    };
    let value = |column, text: &Option<String>| {
        text.as_deref()
            .map(|text| value_of(cell, column, text))
            .transpose()
    };
    Ok(Some(StoredEdit {
        id: EditId(row.id),
        account: row.account,
        at_ms: row.at.as_millisecond(),
        cell,
        old: value("old_value", &row.old_value)?,
        new: value("new_value", &row.new_value)?,
    }))
}

/// A history line about a whole row ([`WHOLE_ROW`]); `None` for a line of one value, or of a table whose rows
/// this server no longer adds.
///
/// # Errors
/// A stored row or key that is no JSON.
pub fn stored_row_edit(row: &ContentEditRow) -> Result<Option<StoredRowEdit>, ContentError> {
    if row.column_name != WHOLE_ROW {
        return Ok(None);
    }
    let Some(table) = EditTable::from_name(&row.table_name).filter(|t| t.adds_rows()) else {
        return Ok(None);
    };
    let Some(key) = table.key_from_json(&json("row_key", &row.row_key)?) else {
        return Ok(None);
    };
    let whole =
        |column, text: &Option<String>| text.as_deref().map(|text| json(column, text)).transpose();
    Ok(Some(StoredRowEdit {
        id: EditId(row.id),
        account: row.account,
        at_ms: row.at.as_millisecond(),
        table,
        row: key,
        old: whole("old_value", &row.old_value)?,
        new: whole("new_value", &row.new_value)?,
    }))
}

/// Every edit since `since`, for an undo: those of single values and those of whole rows; `None` when there are
/// more than [`MAX_UNDONE`].
///
/// # Errors
/// As [`stored_edit`]; a database error.
pub async fn history_since(
    conn: &mut PgConnection,
    since: Timestamp,
) -> Result<Option<(Vec<StoredEdit>, Vec<StoredRowEdit>)>, ContentError> {
    let filter = ContentEditFilter {
        since: Some(since),
        ..ContentEditFilter::default()
    };
    let rows = content_edit::edits(conn, &filter, MAX_UNDONE.saturating_add(1), 0).await?;
    if i64::try_from(rows.len()).unwrap_or(i64::MAX) > MAX_UNDONE {
        return Ok(None);
    }
    let edits = rows.iter().filter_map(|row| stored_edit(row).transpose());
    let edits = edits.collect::<Result<_, _>>()?;
    let row_edits = rows
        .iter()
        .filter_map(|row| stored_row_edit(row).transpose());
    let row_edits = row_edits.collect::<Result<_, _>>()?;
    Ok(Some((edits, row_edits)))
}

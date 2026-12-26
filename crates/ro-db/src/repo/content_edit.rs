//! The values a GM edits (Phase 8 Task 22): their history (`game.content_edit`, append-only) and the values
//! that lie over the imported ones (`content.imported_value_override`). All of it runs in a transaction of
//! the caller, which loads the content over it before it commits (`ro_content::load_content_in`).
//!
//! Keys and values are JSON as text, in the form `ro_content::overrides` writes them; this module does not
//! look into them.

use jiff::Timestamp;
use ro_util::AccountId;
use sqlx::PgConnection;

use super::timestamp;
use crate::DbError;

/// One value a GM changed or took back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentEditRow {
    /// `content_edit_id`: a later edit has a higher one.
    pub id: i64,
    /// When.
    pub at: Timestamp,
    /// The GM's account.
    pub account: AccountId,
    /// Its login name.
    pub login_name: String,
    /// The table.
    pub table_name: String,
    /// The key of the row, a JSON object.
    pub row_key: String,
    /// The column.
    pub column_name: String,
    /// The state before, JSON; `None`: nothing lay over the imported value.
    pub old_value: Option<String>,
    /// The state after, as `old_value`.
    pub new_value: Option<String>,
    /// The edit this one takes back.
    pub reverts: Option<i64>,
    /// Why.
    pub reason: String,
}

/// An edit to write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewContentEdit {
    /// When (injected clock).
    pub at: Timestamp,
    /// The GM's account.
    pub account: AccountId,
    /// The table.
    pub table_name: &'static str,
    /// The key of the row, a JSON object.
    pub row_key: String,
    /// The column.
    pub column_name: &'static str,
    /// The state before, JSON.
    pub old_value: Option<String>,
    /// The state after, JSON.
    pub new_value: Option<String>,
    /// The edit this one takes back.
    pub reverts: Option<i64>,
    /// Why.
    pub reason: String,
}

/// Which edits to read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ContentEditFilter {
    /// Those made at this time or later.
    pub since: Option<Timestamp>,
    /// Those of this GM.
    pub account: Option<AccountId>,
    /// Those of this table.
    pub table_name: Option<String>,
}

/// The edits `filter` names, the newest first: `limit` of them after the first `skip`.
///
/// # Errors
/// [`DbError`].
pub async fn edits(
    conn: &mut PgConnection,
    filter: &ContentEditFilter,
    limit: i64,
    skip: i64,
) -> Result<Vec<ContentEditRow>, DbError> {
    let rows = sqlx::query!(
        r#"SELECT e.content_edit_id, e.account_id, a.login_name, e.table_name, e.column_name,
                  (extract(epoch FROM e.occurred_at) * 1000000)::bigint AS "at_micros!",
                  e.row_key::text AS "row_key!", e.old_value::text AS old_value,
                  e.new_value::text AS new_value, e.reverts_edit_id, e.reason
           FROM game.content_edit e JOIN game.account a USING (account_id)
           WHERE ($1::bigint IS NULL
                  OR e.occurred_at >= TIMESTAMPTZ 'epoch' + $1::bigint * INTERVAL '1 microsecond')
             AND ($2::bigint IS NULL OR e.account_id = $2)
             AND ($3::text IS NULL OR e.table_name = $3)
           ORDER BY e.content_edit_id DESC LIMIT $4 OFFSET $5"#,
        filter.since.map(Timestamp::as_microsecond),
        filter.account.map(|a| a.0),
        filter.table_name.as_deref(),
        limit,
        skip,
    )
    .fetch_all(&mut *conn)
    .await?;
    rows.into_iter()
        .map(|r| {
            Ok(ContentEditRow {
                id: r.content_edit_id,
                at: timestamp("occurred_at", r.at_micros)?,
                account: AccountId(r.account_id),
                login_name: r.login_name,
                table_name: r.table_name,
                row_key: r.row_key,
                column_name: r.column_name,
                old_value: r.old_value,
                new_value: r.new_value,
                reverts: r.reverts_edit_id,
                reason: r.reason,
            })
        })
        .collect()
}

/// The last edit of each column of the row `row_key` of `table_name`.
///
/// # Errors
/// [`DbError`].
pub async fn last_edits_of_row(
    conn: &mut PgConnection,
    table_name: &str,
    row_key: &str,
) -> Result<Vec<ContentEditRow>, DbError> {
    let rows = sqlx::query!(
        r#"SELECT DISTINCT ON (e.column_name)
                  e.content_edit_id, e.account_id, a.login_name, e.column_name,
                  (extract(epoch FROM e.occurred_at) * 1000000)::bigint AS "at_micros!",
                  e.old_value::text AS old_value, e.new_value::text AS new_value,
                  e.reverts_edit_id, e.reason
           FROM game.content_edit e JOIN game.account a USING (account_id)
           WHERE e.table_name = $1 AND e.row_key = $2::text::jsonb
           ORDER BY e.column_name, e.content_edit_id DESC"#,
        table_name,
        row_key,
    )
    .fetch_all(&mut *conn)
    .await?;
    rows.into_iter()
        .map(|r| {
            Ok(ContentEditRow {
                id: r.content_edit_id,
                at: timestamp("occurred_at", r.at_micros)?,
                account: AccountId(r.account_id),
                login_name: r.login_name,
                table_name: table_name.to_owned(),
                row_key: row_key.to_owned(),
                column_name: r.column_name,
                old_value: r.old_value,
                new_value: r.new_value,
                reverts: r.reverts_edit_id,
                reason: r.reason,
            })
        })
        .collect()
}

/// The edit `id`.
///
/// # Errors
/// [`DbError`].
pub async fn edit(conn: &mut PgConnection, id: i64) -> Result<Option<ContentEditRow>, DbError> {
    let row = sqlx::query!(
        r#"SELECT e.account_id, a.login_name, e.table_name, e.column_name,
                  (extract(epoch FROM e.occurred_at) * 1000000)::bigint AS "at_micros!",
                  e.row_key::text AS "row_key!", e.old_value::text AS old_value,
                  e.new_value::text AS new_value, e.reverts_edit_id, e.reason
           FROM game.content_edit e JOIN game.account a USING (account_id)
           WHERE e.content_edit_id = $1"#,
        id,
    )
    .fetch_optional(&mut *conn)
    .await?;
    row.map(|r| {
        Ok(ContentEditRow {
            id,
            at: timestamp("occurred_at", r.at_micros)?,
            account: AccountId(r.account_id),
            login_name: r.login_name,
            table_name: r.table_name,
            row_key: r.row_key,
            column_name: r.column_name,
            old_value: r.old_value,
            new_value: r.new_value,
            reverts: r.reverts_edit_id,
            reason: r.reason,
        })
    })
    .transpose()
}

/// Writes `edit` into the history.
///
/// # Errors
/// [`DbError`].
pub async fn insert_edit(conn: &mut PgConnection, edit: &NewContentEdit) -> Result<(), DbError> {
    sqlx::query!(
        "INSERT INTO game.content_edit
             (occurred_at, account_id, table_name, row_key, column_name, old_value, new_value,
              reverts_edit_id, reason)
         VALUES (TIMESTAMPTZ 'epoch' + $1::bigint * INTERVAL '1 microsecond', $2, $3,
                 $4::text::jsonb, $5, $6::text::jsonb, $7::text::jsonb, $8, $9)",
        edit.at.as_microsecond(),
        edit.account.0,
        edit.table_name,
        edit.row_key,
        edit.column_name,
        edit.old_value.as_deref(),
        edit.new_value.as_deref(),
        edit.reverts,
        edit.reason,
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// The values in force over the row `row_key` of `table_name`: column and value, JSON.
///
/// # Errors
/// [`DbError`].
pub async fn overrides_of_row(
    conn: &mut PgConnection,
    table_name: &str,
    row_key: &str,
) -> Result<Vec<(String, String)>, DbError> {
    let rows = sqlx::query!(
        r#"SELECT column_name, value::text AS "value!" FROM content.imported_value_override
           WHERE table_name = $1 AND row_key = $2::text::jsonb AND is_enabled"#,
        table_name,
        row_key,
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows.into_iter().map(|r| (r.column_name, r.value)).collect())
}

/// Lays the value of `edit` over the imported one, or takes the one that lies there away.
///
/// # Errors
/// [`DbError`].
pub async fn write_override(conn: &mut PgConnection, edit: &NewContentEdit) -> Result<(), DbError> {
    let micros = edit.at.as_microsecond();
    if let Some(value) = &edit.new_value {
        sqlx::query!(
            "INSERT INTO content.imported_value_override
                 (table_name, row_key, column_name, value, is_enabled, changed_by_account_id, updated_at)
             VALUES ($1, $2::text::jsonb, $3, $4::text::jsonb, true, $5,
                     TIMESTAMPTZ 'epoch' + $6::bigint * INTERVAL '1 microsecond')
             ON CONFLICT (table_name, row_key, column_name) DO UPDATE
             SET value = excluded.value, is_enabled = true,
                 changed_by_account_id = excluded.changed_by_account_id,
                 updated_at = excluded.updated_at",
            edit.table_name,
            edit.row_key,
            edit.column_name,
            value,
            edit.account.0,
            micros,
        )
        .execute(&mut *conn)
        .await?;
    } else {
        sqlx::query!(
            "UPDATE content.imported_value_override
             SET is_enabled = false, changed_by_account_id = $4,
                 updated_at = TIMESTAMPTZ 'epoch' + $5::bigint * INTERVAL '1 microsecond'
             WHERE table_name = $1 AND row_key = $2::text::jsonb AND column_name = $3",
            edit.table_name,
            edit.row_key,
            edit.column_name,
            edit.account.0,
            micros,
        )
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// The password hash of `account` if it is an active full GM's now; `lock` holds that until the end of the
/// transaction, so nobody loses the rank while an edit of theirs is being written.
///
/// # Errors
/// [`DbError`].
pub async fn gm_password(
    conn: &mut PgConnection,
    account: AccountId,
    lock: bool,
) -> Result<Option<String>, DbError> {
    let found = if lock {
        sqlx::query_scalar!(
            "SELECT password_hash FROM game.account
             WHERE account_id = $1 AND authority = 0 AND status = 'active' FOR SHARE",
            account.0,
        )
        .fetch_optional(&mut *conn)
        .await?
    } else {
        sqlx::query_scalar!(
            "SELECT password_hash FROM game.account
             WHERE account_id = $1 AND authority = 0 AND status = 'active'",
            account.0,
        )
        .fetch_optional(&mut *conn)
        .await?
    };
    Ok(found)
}

/// The account of a login name, for the filter of the history.
///
/// # Errors
/// [`DbError`].
pub async fn account_of(
    conn: &mut PgConnection,
    login_name: &str,
) -> Result<Option<AccountId>, DbError> {
    let id = sqlx::query_scalar!(
        r#"SELECT account_id FROM game.account
           WHERE lower(login_name COLLATE "C") = lower($1::text COLLATE "C")"#,
        login_name,
    )
    .fetch_optional(&mut *conn)
    .await?;
    Ok(id.map(AccountId))
}

//! The editor's pages: server-written HTML without any script, in the account panel's design. Whatever does
//! not come from this code (a name, a reason, a value, the text of a refusal) goes through [`escape`].

use std::collections::BTreeMap;
use std::fmt::Write as _;

use axum::response::{Html, IntoResponse as _, Response};
use ro_content::overrides::store::CurrentRow;
use ro_content::overrides::{
    CellValue, ColumnKind, EditTable, KeptBecause, MAX_REASON_CHARS, RowAfter, RowKey, Store,
    WHOLE_ROW,
};
use ro_db::content_edit::ContentEditRow;

use super::gateway::{EditReport, EditorFailure};
use super::handlers::{NEW, SEEN, SEEN_ROW, WANTED};
use super::paths;
use crate::panel::{MAX_PASSWORD_BYTES, STYLES_PATH};
use crate::webshop::page::escape;

/// What every page of a session carries.
pub(super) struct Frame<'a> {
    pub(super) login_name: &'a str,
    pub(super) csrf: &'a str,
}

fn document(title: &str, header: &str, main: &str) -> Response {
    Html(format!(
        r#"<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title><link rel="stylesheet" href="{STYLES_PATH}"></head><body>
<header><h1>Content editor</h1>{header}</header><main>{main}</main></body></html>"#,
        title = escape(title),
    ))
    .into_response()
}

pub(super) fn page(frame: &Frame<'_>, title: &str, main: &str) -> Response {
    let nav = format!(
        r#"<nav><a href="{}">Tables</a><a href="{}">History</a><a href="{}">Tickets</a><a href="{}">Kicks</a><a href="{}">2FA</a><form method="post" action="{}">{}<button class="plain">Log out ({})</button></form></nav>"#,
        paths::HOME,
        paths::HISTORY,
        paths::TICKETS,
        paths::KICKS,
        paths::TWO_FACTOR,
        paths::LOGOUT,
        token(frame),
        escape(frame.login_name),
    );
    document(title, &nav, main)
}

pub(super) fn hidden(name: &str, value: &str) -> String {
    format!(
        r#"<input type="hidden" name="{}" value="{}">"#,
        escape(name),
        escape(value)
    )
}

pub(super) fn token(frame: &Frame<'_>) -> String {
    hidden("csrf", frame.csrf)
}

fn reason_field() -> String {
    format!(
        r#"<label>Reason (it stays in the history)<br><input name="reason" required maxlength="{MAX_REASON_CHARS}" autocomplete="off"></label>"#
    )
}

/// A page without a session.
pub(super) fn plain(text: &str) -> Response {
    document(
        "Content editor",
        "",
        &format!(
            r#"<section><p>{}</p><p><a href="{}">To the editor</a></p></section>"#,
            escape(text),
            paths::HOME
        ),
    )
}

pub(super) fn login(refusal: Option<&str>) -> Response {
    let told = refusal.map_or_else(String::new, |text| {
        format!(
            r#"<section class="bad" role="alert">{}</section>"#,
            escape(text)
        )
    });
    let main = format!(
        r#"{told}<section><h2>Log in</h2><p class="note">For full GMs, with the account of the game.</p><form method="post" action="{}"><label>Account<br><input name="name" required autocomplete="username"></label><label>Password<br><input name="password" type="password" required autocomplete="current-password" maxlength="{MAX_PASSWORD_BYTES}"></label><button>Log in</button></form></section>"#,
        paths::LOGIN
    );
    document("Log in", "", &main)
}

/// What `kind` takes, for the reader of the form.
fn bounds(kind: ColumnKind) -> String {
    match kind {
        ColumnKind::Integer { minimum, maximum } => format!("{minimum} to {maximum}"),
        ColumnKind::Real { minimum, maximum } => format!("{minimum} to {maximum}, a real"),
        ColumnKind::Codes(codes) => {
            let codes: Vec<String> = codes.iter().map(ToString::to_string).collect();
            format!("one of {}", codes.join(", "))
        }
    }
}

/// The fields of the key of a row of `table`.
fn key_fields(table: EditTable) -> String {
    let mut fields = hidden("table", table.name());
    for (part, column) in ["key", "key2"].iter().zip(table.key_columns()) {
        let _ = write!(
            fields,
            r#"<label>{column}<br><input name="{part}" required inputmode="numeric" pattern="-?[0-9]{{1,10}}"></label>"#
        );
    }
    fields
}

/// The form of a new row of `table`, for a table whose rows a GM adds (P9-289).
fn add_form(frame: &Frame<'_>, table: EditTable) -> String {
    let mut columns = String::new();
    for column in table.new_row_columns() {
        let empty = if column.nullable { ", empty: none" } else { "" };
        let _ = write!(
            columns,
            r#"<label>{name}<br><span class="note">{bounds}{empty}</span><br><input name="{NEW}{name}" autocomplete="off"></label>"#,
            name = column.name,
            bounds = bounds(column.kind),
        );
    }
    format!(
        r#"<h3>Add a row</h3><p class="note">Nothing is written before you have seen what it does. The row gets no measurement.</p><form method="post" action="{action}">{token}{what}{key}{columns}{reason}<button>Show what it does</button></form>"#,
        action = paths::PREVIEW,
        token = token(frame),
        what = hidden("do", "add"),
        key = key_fields(table),
        reason = reason_field(),
    )
}

/// The list of the tables, each with the fields of its key and its columns.
pub(super) fn home(frame: &Frame<'_>) -> Response {
    let mut main = String::new();
    for table in EditTable::ALL {
        let fields = key_fields(table);
        let columns: Vec<&str> = table.columns().iter().map(|c| c.name).collect();
        let stored = match table.store() {
            Store::Override => "An edit lies over the imported value; the next import keeps it.",
            Store::OwnRow => "An edit changes the row itself: it is our own table.",
        };
        let adding = if table.adds_rows() {
            add_form(frame, table)
        } else {
            String::new()
        };
        let _ = write!(
            main,
            r#"<section><h2>{name}</h2><p class="note">{stored}</p><p class="note">{columns}</p><form method="get" action="{action}">{fields}<button>Open the row</button></form>{adding}</section>"#,
            name = table.name(),
            columns = columns.join(", "),
            action = paths::ROW,
        );
    }
    page(frame, "Tables", &main)
}

/// A value as a form holds it: empty for none, else what [`super::handlers::value_in`] reads back.
fn text_of(value: CellValue) -> String {
    match value {
        CellValue::Null => String::new(),
        CellValue::Integer(n) => n.to_string(),
        CellValue::Real(x) => x.to_string(),
    }
}

fn shown(value: CellValue) -> String {
    match value {
        CellValue::Null => "empty".to_owned(),
        other => text_of(other),
    }
}

fn row_name(table: EditTable, row: RowKey) -> String {
    row.second.map_or_else(
        || format!("{} {}", table.name(), row.first),
        |second| format!("{} {}, {second}", table.name(), row.first),
    )
}

pub(super) fn row(
    frame: &Frame<'_>,
    table: EditTable,
    key: RowKey,
    current: &CurrentRow,
) -> Response {
    let mut lines = String::new();
    for column in table.columns() {
        let Some(cell) = current.get(column.name) else {
            continue;
        };
        let value = text_of(cell.in_force());
        let below = match cell.overridden {
            Some(_) => format!("edited; imported: {}", shown(cell.row_value)),
            None => String::new(),
        };
        let last = cell.last.map_or_else(String::new, |last| {
            format!("last edit {} by account {}", last.edit.0, last.account.0)
        });
        let _ = write!(
            lines,
            r#"<tr><td>{name}<br><span class="note">{bounds}</span></td><td>{seen}<input name="{WANTED}{name}" value="{value}" autocomplete="off" aria-label="{name}"></td><td class="note">{below}<br>{last}</td></tr>"#,
            name = column.name,
            bounds = bounds(column.kind),
            seen = hidden(&format!("{SEEN}{}", column.name), &value),
            value = escape(&value),
        );
    }
    let row_fields = format!(
        "{}{}{}",
        hidden("table", table.name()),
        hidden("key", &key.first.to_string()),
        key.second
            .map_or_else(String::new, |n| hidden("key2", &n.to_string())),
    );
    let removal = if table.adds_rows() {
        format!(
            r#"<h3>Remove this row</h3><form method="post" action="{action}">{token}{what}{row_fields}{reason}<button>Show what it does</button></form>"#,
            action = paths::PREVIEW,
            token = token(frame),
            what = hidden("do", "remove"),
            reason = reason_field(),
        )
    } else {
        String::new()
    };
    let main = format!(
        r#"<section><h2>{title}</h2><form method="post" action="{action}">{token}{what}{row_fields}<table><tr><th>Column</th><th>Value</th><th></th></tr>{lines}</table>{reason}<button>Show what it does</button></form>{removal}</section>"#,
        title = row_name(table, key),
        action = paths::PREVIEW,
        token = token(frame),
        what = hidden("do", "edit"),
        reason = reason_field(),
    );
    page(frame, &row_name(table, key), &main)
}

/// A whole row as the report shows it: none, or its columns.
fn whole(row: Option<&serde_json::Value>) -> String {
    row.map_or_else(|| "no row".to_owned(), |row| escape(&row.to_string()))
}

/// The name of a column in a report; a line about a whole row has [`WHOLE_ROW`].
fn column_name(column: &str) -> &str {
    if column == WHOLE_ROW {
        "the whole row"
    } else {
        column
    }
}

fn report_table(report: &EditReport) -> String {
    let mut lines = String::new();
    for change in &report.rows {
        let then = match &change.new {
            None => "no row".to_owned(),
            Some(RowAfter::Whole(row)) => whole(Some(row)),
            Some(RowAfter::New(values)) => {
                let values: Vec<String> = values
                    .iter()
                    .map(|(column, value)| format!("{column} {}", shown(*value)))
                    .collect();
                format!("new: {}", values.join(", "))
            }
        };
        let _ = write!(
            lines,
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{then}</td></tr>",
            row_name(change.table, change.row),
            column_name(WHOLE_ROW),
            whole(change.old.as_ref()),
        );
    }
    for change in &report.changes {
        let back = match (change.cell.table.store(), change.new) {
            (Store::Override, None) => " (the imported value again)",
            _ => "",
        };
        let _ = write!(
            lines,
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}{back}</td></tr>",
            row_name(change.cell.table, change.cell.row),
            change.cell.column,
            shown(change.was),
            shown(change.becomes),
        );
    }
    let mut out = format!(
        "<table><tr><th>Row</th><th>Column</th><th>Now</th><th>Then</th></tr>{lines}</table>"
    );
    for note in &report.notes {
        let _ = write!(out, r#"<p class="note">{}</p>"#, escape(note));
    }
    if !report.kept.is_empty() {
        out.push_str("<h2>These stay as they are</h2><ul>");
        for kept in &report.kept {
            let why = match &kept.because {
                KeptBecause::ChangedBy(account) => {
                    format!("account {} changed it afterwards", account.0)
                }
                KeptBecause::Refused(refusal) => refusal.to_string(),
            };
            let _ = write!(
                out,
                "<li>{} {}: {}</li>",
                row_name(kept.cell.table, kept.cell.row),
                column_name(kept.cell.column),
                escape(&why)
            );
        }
        out.push_str("</ul>");
    }
    out
}

fn refused(failure: &EditorFailure) -> String {
    format!(
        r#"<section class="bad" role="alert"><p>{}</p></section>"#,
        escape(&failure.to_string())
    )
}

/// What an action would do, with the button that does it: it sends the same fields again.
pub(super) fn preview(
    frame: &Frame<'_>,
    fields: &BTreeMap<String, String>,
    result: &Result<EditReport, EditorFailure>,
) -> Response {
    let main = match result {
        Err(failure) => format!(
            "{}<section><p>Nothing was changed. Go back to correct it.</p></section>",
            refused(failure)
        ),
        Ok(report) => {
            let mut again: String = fields
                .iter()
                .filter(|(name, _)| *name != "csrf")
                .map(|(name, value)| hidden(name, value))
                .collect();
            // A removal is written only as the row stands on this page.
            let removed = report.rows.iter().find_map(|change| change.old.as_ref());
            if let (Some("remove"), None, Some(row)) = (
                fields.get("do").map(String::as_str),
                fields.get(SEEN_ROW),
                removed,
            ) {
                again.push_str(&hidden(SEEN_ROW, &row.to_string()));
            }
            let button = if report.changes.is_empty() && report.rows.is_empty() {
                "<p>There is nothing to write.</p>".to_owned()
            } else {
                format!(
                    r#"<form method="post" action="{}">{}{again}<button>Write it now</button></form>"#,
                    paths::COMMIT,
                    token(frame)
                )
            };
            format!(
                r#"<section class="good"><p>The whole content was loaded with this change and breaks no rule. Nothing is written yet.</p></section><section><h2>What it does</h2>{}<p>Reason: {}</p>{button}</section>"#,
                report_table(report),
                escape(fields.get("reason").map_or("", String::as_str)),
            )
        }
    };
    page(frame, "What it does", &main)
}

pub(super) fn written(frame: &Frame<'_>, result: &Result<EditReport, EditorFailure>) -> Response {
    let main = match result {
        Err(failure) => refused(failure),
        Ok(report) => format!(
            r#"<section class="good" role="status"><p>Written, and in force in every channel from its next moment on. It can be taken back in the history.</p></section><section>{}</section>"#,
            report_table(report)
        ),
    };
    page(frame, "Written", &main)
}

fn table_choice(chosen: Option<EditTable>) -> String {
    let mut options = String::from(r#"<option value="">every table</option>"#);
    for table in EditTable::ALL {
        let mark = if Some(table) == chosen {
            " selected"
        } else {
            ""
        };
        let _ = write!(options, "<option{mark}>{}</option>", table.name());
    }
    format!(r#"<label>Table<br><select name="table">{options}</select></label>"#)
}

/// The history, with an undo for each line and one for everything since a time.
pub(super) fn history(
    frame: &Frame<'_>,
    edits: &[ContentEditRow],
    (gm, table): (&str, Option<EditTable>),
    page_number: u16,
    is_more: bool,
) -> Response {
    let mut lines = String::new();
    for edit in edits {
        // SQL NULL: the imported value of one column, no row of a whole one.
        let none = if edit.column_name == WHOLE_ROW {
            "no row"
        } else {
            "imported"
        };
        let state = |value: &Option<String>| value.clone().unwrap_or_else(|| none.to_owned());
        let reverts = edit
            .reverts
            .map_or_else(String::new, |id| format!(" (takes back {id})"));
        let _ = write!(
            lines,
            r#"<tr><td>{id}{reverts}<br><span class="note">{at}</span></td><td>{who}</td><td>{table} {key}<br>{column}</td><td>{old} &rarr; {new}</td><td>{reason}</td><td><form method="post" action="{action}">{token}{what}{id_field}<input name="reason" required maxlength="{MAX_REASON_CHARS}" placeholder="Reason" aria-label="Reason" autocomplete="off"><button class="plain">Take back</button></form></td></tr>"#,
            id = edit.id,
            at = edit.at.strftime("%Y-%m-%d %H:%M UTC"),
            who = escape(&edit.login_name),
            table = escape(&edit.table_name),
            key = escape(&edit.row_key),
            column = escape(column_name(&edit.column_name)),
            old = escape(&state(&edit.old_value)),
            new = escape(&state(&edit.new_value)),
            reason = escape(&edit.reason),
            action = paths::UNDO,
            token = token(frame),
            what = hidden("do", "undo"),
            id_field = hidden("id", &edit.id.to_string()),
        );
    }
    let gm_field = format!(
        r#"<label>GM (account name, empty: everybody)<br><input name="gm" value="{}" autocomplete="off"></label>"#,
        escape(gm)
    );
    let query = |page: u16| {
        // The name of an account is of letters, digits and `_ . -` (`valid_login_name`), but this one
        // comes from the address.
        let gm: String = gm
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
            .collect();
        format!(
            "{}?gm={gm}&amp;table={}&amp;page={page}",
            paths::HISTORY,
            table.map_or("", EditTable::name)
        )
    };
    let mut turn = String::new();
    if page_number > 0 {
        let _ = write!(turn, r#"<a href="{}">Newer</a> "#, query(page_number - 1));
    }
    if let (true, Some(next)) = (is_more, page_number.checked_add(1)) {
        let _ = write!(turn, r#"<a href="{}">Older</a>"#, query(next));
    }
    let main = format!(
        r#"<section><h2>History</h2><form method="get" action="{history}">{gm_field}{choice}<button>Show</button></form><table><tr><th>Edit</th><th>GM</th><th>Where</th><th>What</th><th>Why</th><th></th></tr>{lines}</table><p>{turn}</p></section><section><h2>Take back everything since a time</h2><p class="note">Each value returns to what it was before the first of these edits. What another GM changed afterwards stays. You see the list before anything is written.</p><form method="post" action="{since}">{token}{what}<label>Since (UTC, 2026-12-22 18:30)<br><input name="since" required pattern="[0-9]{{4}}-[0-9]{{2}}-[0-9]{{2}} [0-9]{{2}}:[0-9]{{2}}"></label>{gm_field}{choice}{reason}<button>Show what it does</button></form></section>"#,
        history = paths::HISTORY,
        choice = table_choice(table),
        since = paths::UNDO_SINCE,
        token = token(frame),
        what = hidden("do", "undo_since"),
        reason = reason_field(),
    );
    page(frame, "History", &main)
}

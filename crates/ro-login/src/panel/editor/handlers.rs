//! The editor's routes. A `GET` shows; the two `POST`s before a change show what it would do; only
//! [`commit`] writes, with everything the page before it showed, and everything is judged again.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::Arc;

use axum::extract::rejection::{FormRejection, QueryRejection};
use axum::extract::{ConnectInfo, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Form};
use ro_content::overrides::{
    CellValue, ColumnEdit, ColumnKind, EditColumn, EditId, EditRequest, EditTable, Editor,
    Form as Seen, NewRow, RowKey, UndoFilter,
};
use ro_util::AccountId;

use super::gateway::{EditAction, EditorFailure, HistoryFilter};
use super::pages::{self, Frame};
use super::{EditorState, paths};
use crate::gm_networks::Door;
use crate::panel::auth::{self, AuthFailure, Desk};
use crate::panel::handlers::is_same_token;
use crate::panel::lang::cookie;
use crate::panel::session::Session;
use crate::places::count_refused;
use crate::webshop::calls::RunningCall;

pub(super) type Shared = State<Arc<EditorState>>;
type Peer = Option<Extension<ConnectInfo<SocketAddr>>>;
/// A form or a query: every field once. Two of one name are refused.
pub(super) type Fields = BTreeMap<String, String>;
pub(super) type Posted = Result<Form<Vec<(String, String)>>, FormRejection>;
pub(super) type Asked = Result<Query<Vec<(String, String)>>, QueryRejection>;

/// The cookie; plain HTTP on this machine, so it is not `Secure`. Its name is not the account panel's:
/// cookies do not tell ports apart.
const COOKIE: &str = "editor";

/// Before the name of a column: the value the form showed, and the one it holds now.
pub(super) const SEEN: &str = "s_";
pub(super) const WANTED: &str = "v_";
/// Before the name of a column of a new row.
pub(super) const NEW: &str = "n_";
/// The field of a removal's form that holds the row as the page before showed it.
pub(super) const SEEN_ROW: &str = "seen_row";

/// Why a request gets no page of its session.
pub(super) enum Away {
    Login,
    Foreign,
    TooMany,
    /// The address or the form does not say what is meant.
    Unclear(&'static str),
    Failed(EditorFailure),
}

impl IntoResponse for Away {
    fn into_response(self) -> Response {
        let (status, text) = match self {
            Self::Login => return see(paths::LOGIN),
            Self::Foreign => (
                StatusCode::FORBIDDEN,
                "This form is no longer valid. Nothing was changed. Open the page again."
                    .to_owned(),
            ),
            Self::TooMany => (
                StatusCode::TOO_MANY_REQUESTS,
                "Too much at once. Nothing was changed. Try again in a moment.".to_owned(),
            ),
            Self::Unclear(text) => (StatusCode::BAD_REQUEST, text.to_owned()),
            Self::Failed(failure) => (StatusCode::SERVICE_UNAVAILABLE, failure.to_string()),
        };
        let mut response = pages::plain(&text);
        *response.status_mut() = status;
        response
    }
}

pub(super) fn see(path: &'static str) -> Response {
    (
        StatusCode::SEE_OTHER,
        [(header::LOCATION, HeaderValue::from_static(path))],
    )
        .into_response()
}

fn with_cookie(mut response: Response, value: &str) -> Response {
    // The value is ours: a name, hexadecimal digits and attributes.
    if let Ok(value) = HeaderValue::from_str(value) {
        response.headers_mut().append(header::SET_COOKIE, value);
    }
    response
}

pub(super) fn once(pairs: Vec<(String, String)>) -> Option<Fields> {
    let count = pairs.len();
    let fields: Fields = pairs.into_iter().collect();
    (fields.len() == count).then_some(fields)
}

pub(super) fn field<'a>(fields: &'a Fields, name: &str) -> &'a str {
    fields.get(name).map_or("", |text| text.trim())
}

/// A request of a live session of somebody who is a full GM now.
pub(super) struct Visit {
    id: String,
    pub(super) session: Session,
    _running: RunningCall,
}

impl Visit {
    pub(super) async fn of(state: &EditorState, headers: &HeaderMap) -> Result<Self, Away> {
        let now = state.clock().now();
        let id = cookie(headers, COOKIE).ok_or(Away::Login)?;
        let session = state.sessions().find(id, now).ok_or(Away::Login)?;
        let running = state
            .calls
            .begin(session.account.0, now)
            .ok_or(Away::TooMany)?;
        let password = state
            .gateway
            .gm_password(session.account)
            .await
            .map_err(Away::Failed)?;
        if password.is_none() || password != session.password {
            // No GM any more, or another password: whoever is here has to log in again.
            state.sessions().close(id);
            return Err(Away::Login);
        }
        Ok(Self {
            id: id.to_owned(),
            session,
            _running: running,
        })
    }

    /// The visit and the fields of a form that comes from a page of its session.
    pub(super) async fn posted(
        state: &EditorState,
        headers: &HeaderMap,
        form: Posted,
    ) -> Result<(Self, Fields), Away> {
        let visit = Self::of(state, headers).await?;
        let fields = form.ok().and_then(|Form(pairs)| once(pairs));
        match fields {
            Some(fields) if is_same_token(field(&fields, "csrf"), &visit.session.csrf) => {
                Ok((visit, fields))
            }
            _ => {
                count_refused("panel_foreign_form");
                Err(Away::Foreign)
            }
        }
    }

    pub(super) fn frame(&self) -> Frame<'_> {
        Frame {
            login_name: &self.session.login_name,
            csrf: &self.session.csrf,
        }
    }

    fn editor(&self, state: &EditorState, fields: &Fields) -> Editor {
        Editor {
            account: self.session.account,
            at_ms: state.clock().unix_millis(),
            reason: field(fields, "reason").to_owned(),
        }
    }
}

pub(super) async fn to_home() -> Response {
    see(paths::HOME)
}

pub(super) async fn not_found() -> Response {
    let mut response = pages::plain("There is no such page.");
    *response.status_mut() = StatusCode::NOT_FOUND;
    response
}

pub(super) async fn login_page() -> Response {
    pages::login(None)
}

fn login_refused(failure: AuthFailure) -> Response {
    let (status, text) = match failure {
        AuthFailure::Wrong => (
            StatusCode::FORBIDDEN,
            "The account name or the password is wrong, or it is no full GM's.",
        ),
        AuthFailure::Wait => (
            StatusCode::TOO_MANY_REQUESTS,
            "Too many wrong passwords. Try again later.",
        ),
        AuthFailure::Busy | AuthFailure::Unavailable => (
            StatusCode::SERVICE_UNAVAILABLE,
            "That is not possible now. Try again in a moment.",
        ),
    };
    let mut response = pages::login(Some(text));
    *response.status_mut() = status;
    response
}

pub(super) async fn login(
    State(state): Shared,
    peer: Peer,
    headers: HeaderMap,
    form: Posted,
) -> Response {
    let Some(Extension(ConnectInfo(peer))) = peer else {
        tracing::error!("editor login without the peer address");
        return login_refused(AuthFailure::Unavailable);
    };
    let Some(fields) = form.ok().and_then(|Form(pairs)| once(pairs)) else {
        return login_refused(AuthFailure::Wrong);
    };
    let desk = Desk {
        login: &state.login,
        passwords: &state.passwords,
        checks: &state.checks,
        door: Door::Editor,
    };
    // Not trimmed: a password may begin or end with a blank.
    let password = fields.get("password").map_or("", String::as_str);
    let name = field(&fields, "name");
    let account = match auth::check_at(desk, name, password, peer.ip()).await {
        Ok(account) => account,
        Err(failure) => return login_refused(failure),
    };
    if let Some(old) = cookie(&headers, COOKIE) {
        state.sessions().close(old);
    }
    let (id, csrf) = (state.draw(), state.draw());
    {
        let mut sessions = state.sessions();
        let who = (account.id, account.login_name);
        sessions.open(id.clone(), csrf, who, state.clock().now());
        sessions.bind(&id, account.password_hash);
    }
    tracing::warn!(account_id = account.id.0, "content editor: a GM logged in");
    if let Err(error) = state.gateway.logged_in(account.id).await {
        tracing::warn!(account_id = account.id.0, %error, "editor login missing in the account's history");
    }
    with_cookie(
        see(paths::HOME),
        &format!("{COOKIE}={id}; Path=/; HttpOnly; SameSite=Strict"),
    )
}

pub(super) async fn logout(
    State(state): Shared,
    headers: HeaderMap,
    form: Posted,
) -> Result<Response, Away> {
    let (visit, _) = Visit::posted(&state, &headers, form).await?;
    state.sessions().close(&visit.id);
    Ok(with_cookie(
        see(paths::LOGIN),
        &format!("{COOKIE}=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0"),
    ))
}

// ---------------------------------------------------------------- pages

pub(super) async fn home(State(state): Shared, headers: HeaderMap) -> Result<Response, Away> {
    let visit = Visit::of(&state, &headers).await?;
    Ok(pages::home(&visit.frame()))
}

/// The table and the row a request names.
fn row_of(fields: &Fields) -> Result<(EditTable, RowKey), Away> {
    let table = EditTable::from_name(field(fields, "table"))
        .ok_or(Away::Unclear("There is no such table to edit."))?;
    let part = |name: &str| field(fields, name).parse::<i32>().ok();
    let key = match (table.key_columns().len(), part("key"), part("key2")) {
        (1, Some(first), _) => RowKey::one(first),
        (2, Some(first), Some(second)) => RowKey::two(first, second),
        _ => return Err(Away::Unclear("The key of the row is missing or no number.")),
    };
    Ok((table, key))
}

pub(super) async fn row(
    State(state): Shared,
    headers: HeaderMap,
    asked: Asked,
) -> Result<Response, Away> {
    let visit = Visit::of(&state, &headers).await?;
    let fields = asked
        .ok()
        .and_then(|Query(pairs)| once(pairs))
        .ok_or(Away::Unclear("The address is not complete."))?;
    let (table, key) = row_of(&fields)?;
    let current = state
        .gateway
        .row(table, key)
        .await
        .map_err(Away::Failed)?
        .ok_or(Away::Unclear("The table has no such row."))?;
    Ok(pages::row(&visit.frame(), table, key, &current))
}

/// The value a field holds, in the type of its column; `None` for a text that is none.
pub(super) fn value_in(column: &EditColumn, text: &str) -> Option<CellValue> {
    if text.is_empty() {
        return Some(CellValue::Null);
    }
    match column.kind {
        ColumnKind::Integer { .. } | ColumnKind::Codes(_) => {
            text.parse().ok().map(CellValue::Integer)
        }
        ColumnKind::Real { .. } => text.parse().ok().map(CellValue::Real),
    }
}

/// The edit of a row's form: every column it shows, with the value it showed.
fn edit_of(fields: &Fields, editor: Editor) -> Result<EditRequest, Away> {
    let (table, row) = row_of(fields)?;
    let mut columns = Vec::new();
    for column in table.columns() {
        let seen = fields.get(&format!("{SEEN}{}", column.name));
        let wanted = fields.get(&format!("{WANTED}{}", column.name));
        let (Some(seen), Some(wanted)) = (seen, wanted) else {
            continue;
        };
        let read = |text: &str| {
            value_in(column, text.trim()).ok_or(Away::Unclear(
                "One of the values is no number. Go back and look at it. Nothing was changed.",
            ))
        };
        columns.push(ColumnEdit {
            column: column.name.to_owned(),
            seen: read(seen)?,
            wanted: read(wanted)?,
        });
    }
    Ok(EditRequest {
        editor,
        table,
        row,
        form: Seen::Loaded,
        columns,
    })
}

/// A new row of an operator's drop table: its key and a value of each column it is given; an empty field is an
/// empty value, which the plan refuses where the column needs one.
fn new_row_of(fields: &Fields) -> Result<NewRow, Away> {
    let (table, row) = row_of(fields)?;
    let columns = table.new_row_columns();
    if columns.is_empty() {
        return Err(Away::Unclear("Rows of this table are not added here."));
    }
    let mut values = Vec::with_capacity(columns.len());
    for column in columns {
        let text = field(fields, &format!("{NEW}{}", column.name));
        let value = value_in(column, text).ok_or(Away::Unclear(
            "One of the values is no number. Go back and look at it. Nothing was changed.",
        ))?;
        values.push((column.name, value));
    }
    Ok(NewRow { table, row, values })
}

/// The removal of a row; the page before the button shows the row and sends it along.
fn removal_of(fields: &Fields, editor: Editor) -> Result<EditAction, Away> {
    let (table, row) = row_of(fields)?;
    let seen = match fields.get(SEEN_ROW) {
        None => None,
        Some(text) => Some(
            serde_json::from_str(text)
                .map_err(|_| Away::Unclear("The form does not say which row it showed."))?,
        ),
    };
    Ok(EditAction::RemoveRow {
        editor,
        table,
        row,
        seen,
    })
}

/// The time of a form, `2026-12-22 18:30`, in UTC.
fn time_of(text: &str) -> Option<i64> {
    let time = jiff::civil::DateTime::strptime("%Y-%m-%d %H:%M", text).ok()?;
    let zoned = time.to_zoned_datetime(jiff::tz::TimeZone::UTC).ok()?;
    Some(zoned.timestamp().as_millisecond())
}

/// What a form asks for; the field `do` says which it is.
async fn action_of(
    state: &EditorState,
    visit: &Visit,
    fields: &Fields,
) -> Result<EditAction, Away> {
    let editor = visit.editor(state, fields);
    match field(fields, "do") {
        "edit" => edit_of(fields, editor).map(EditAction::Edit),
        "add" => new_row_of(fields).map(|row| EditAction::AddRow { editor, row }),
        "remove" => removal_of(fields, editor),
        "undo" => {
            let id = field(fields, "id")
                .parse()
                .map_err(|_| Away::Unclear("There is no such edit."))?;
            Ok(EditAction::UndoOne {
                id: EditId(id),
                editor,
            })
        }
        "undo_since" => {
            let from_ms = time_of(field(fields, "since")).ok_or(Away::Unclear(
                "The time is written as 2026-12-22 18:30, in UTC.",
            ))?;
            let table = match field(fields, "table") {
                "" => None,
                name => Some(
                    EditTable::from_name(name)
                        .ok_or(Away::Unclear("There is no such table to edit."))?,
                ),
            };
            Ok(EditAction::UndoSince {
                filter: UndoFilter {
                    from_ms,
                    account: gm_of(state, field(fields, "gm")).await?,
                    table,
                },
                editor,
            })
        }
        _ => Err(Away::Unclear("The form does not say what to do.")),
    }
}

/// The account of the GM a filter names; an empty name is everybody.
async fn gm_of(state: &EditorState, name: &str) -> Result<Option<AccountId>, Away> {
    if name.is_empty() {
        return Ok(None);
    }
    state
        .gateway
        .account_named(name.to_owned())
        .await
        .map_err(Away::Failed)?
        .map(Some)
        .ok_or(Away::Unclear("There is no account of this name."))
}

async fn show_first(
    state: &EditorState,
    headers: &HeaderMap,
    form: Posted,
) -> Result<Response, Away> {
    let (visit, fields) = Visit::posted(state, headers, form).await?;
    let action = action_of(state, &visit, &fields).await?;
    let result = state.gateway.run(action, false).await;
    Ok(pages::preview(&visit.frame(), &fields, &result))
}

pub(super) async fn preview(
    State(state): Shared,
    headers: HeaderMap,
    form: Posted,
) -> Result<Response, Away> {
    show_first(&state, &headers, form).await
}

pub(super) async fn undo_one(
    State(state): Shared,
    headers: HeaderMap,
    form: Posted,
) -> Result<Response, Away> {
    show_first(&state, &headers, form).await
}

pub(super) async fn undo_since(
    State(state): Shared,
    headers: HeaderMap,
    form: Posted,
) -> Result<Response, Away> {
    show_first(&state, &headers, form).await
}

pub(super) async fn commit(
    State(state): Shared,
    headers: HeaderMap,
    form: Posted,
) -> Result<Response, Away> {
    let (visit, fields) = Visit::posted(&state, &headers, form).await?;
    let action = action_of(&state, &visit, &fields).await?;
    let result = state.gateway.run(action, true).await;
    Ok(pages::written(&visit.frame(), &result))
}

pub(super) async fn history(
    State(state): Shared,
    headers: HeaderMap,
    asked: Asked,
) -> Result<Response, Away> {
    let visit = Visit::of(&state, &headers).await?;
    let fields = asked
        .ok()
        .and_then(|Query(pairs)| once(pairs))
        .unwrap_or_default();
    let filter = HistoryFilter {
        account: gm_of(&state, field(&fields, "gm")).await?,
        table: EditTable::from_name(field(&fields, "table")),
    };
    let page = field(&fields, "page").parse().unwrap_or(0);
    let (edits, is_more) = state
        .gateway
        .history(filter, page)
        .await
        .map_err(Away::Failed)?;
    Ok(pages::history(
        &visit.frame(),
        &edits,
        (field(&fields, "gm"), filter.table),
        page,
        is_more,
    ))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use super::*;

    #[test]
    fn a_time_is_read_in_utc_only() {
        assert_eq!(time_of("1970-01-02 00:01"), Some(86_460_000));
        for bad in [
            "",
            "yesterday",
            "2026-13-01 00:00",
            "2026-12-22",
            "2026-12-22T18:30",
        ] {
            assert_eq!(time_of(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_value_is_read_in_the_type_of_its_column() {
        let whole = EditTable::Item.column("damage").unwrap();
        let real = EditTable::Magic.column("cast_time").unwrap();
        assert_eq!(value_in(whole, "-5"), Some(CellValue::Integer(-5)));
        assert_eq!(value_in(whole, "1.5"), None);
        assert_eq!(value_in(whole, "0x10"), None);
        assert_eq!(value_in(whole, ""), Some(CellValue::Null));
        assert_eq!(value_in(real, "1.5"), Some(CellValue::Real(1.5)));
        // Not finite: read, and then refused by the column's bounds.
        assert_eq!(value_in(real, "inf"), Some(CellValue::Real(f32::INFINITY)));
        assert!(real.check(CellValue::Real(f32::INFINITY)).is_err());
    }

    #[test]
    fn a_field_named_twice_is_no_form() {
        let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        assert!(once(vec![pair("a", "1"), pair("a", "2")]).is_none());
        assert_eq!(once(vec![pair("a", "1"), pair("b", "2")]).unwrap().len(), 2);
    }
}

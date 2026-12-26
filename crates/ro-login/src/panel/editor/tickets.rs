//! The GMs' support ticket pages (K301 (3), K308 (6); `docs/phase-8/support-tickets.md`): the list by state, one
//! ticket with its messages, an answer, a close. Every request is a [`Visit`]: a live session of somebody who
//! is a full GM at that moment, asked of the database again (K240 (5)); a form also carries its origin and its
//! token. The answer and the close write their line in the account's history in the same transaction as the
//! change ([`ro_db::support_ticket`]); here only the number of the ticket is logged, never a text.

use std::fmt::Write as _;

use axum::extract::{Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse as _, Response};
use ro_db::support_ticket::{
    BODY_MAX_CHARS, TicketBody, TicketError, TicketStatus, TicketSummary, TicketView,
};

use super::EditorState;
use super::gateway::EditorFailure;
use super::handlers::{Asked, Away, Fields, Posted, Shared, Visit, field, once};
use super::pages::{self, Frame, hidden, token};
use super::paths;
use crate::support::TicketStore;
use crate::webshop::page::escape;

fn store(state: &EditorState) -> Result<&dyn TicketStore, Away> {
    state
        .tickets
        .as_deref()
        .ok_or(Away::Unclear("The support tickets are not served here."))
}

fn now(state: &EditorState) -> jiff::Timestamp {
    jiff::Timestamp::from_millisecond(state.clock().unix_millis())
        .unwrap_or(jiff::Timestamp::UNIX_EPOCH)
}

/// A refusal of the store as the GM reads it.
fn refused(error: TicketError) -> Away {
    match error {
        TicketError::NotFound => Away::Unclear("There is no such ticket."),
        TicketError::Closed => Away::Unclear("The ticket is closed. Nothing was written."),
        TicketError::TooManyOpen | TicketError::TooManyMessages => {
            Away::Unclear("A player's limit refused it. Nothing was written.")
        }
        TicketError::Db(error) => {
            tracing::warn!(%error, "support ticket request of a GM failed");
            Away::Failed(EditorFailure::Unavailable)
        }
    }
}

fn status_of(text: &str) -> Option<TicketStatus> {
    match text {
        "open" => Some(TicketStatus::Open),
        "answered" => Some(TicketStatus::Answered),
        "closed" => Some(TicketStatus::Closed),
        _ => None,
    }
}

fn status_name(status: TicketStatus) -> &'static str {
    match status {
        TicketStatus::Open => "open",
        TicketStatus::Answered => "answered",
        TicketStatus::Closed => "closed",
    }
}

fn ticket_of(fields: &Fields) -> Result<i64, Away> {
    field(fields, "id")
        .parse::<i64>()
        .ok()
        .filter(|id| *id > 0)
        .ok_or(Away::Unclear("The number of the ticket is missing."))
}

/// A 303 to the page of `ticket`.
fn to_ticket(ticket: i64) -> Response {
    let location = format!("{}?id={ticket}", paths::TICKET);
    match HeaderValue::from_str(&location) {
        Ok(location) => (StatusCode::SEE_OTHER, [(header::LOCATION, location)]).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

pub(super) async fn list(
    State(state): Shared,
    headers: HeaderMap,
    asked: Asked,
) -> Result<Response, Away> {
    let visit = Visit::of(&state, &headers).await?;
    let store = store(&state)?;
    let fields = asked
        .ok()
        .and_then(|Query(pairs)| once(pairs))
        .unwrap_or_default();
    let status = status_of(field(&fields, "status"));
    let page = field(&fields, "page").parse().unwrap_or(0);
    let (tickets, is_more) = store.gm_list(status, page).await.map_err(refused)?;
    Ok(list_page(&visit.frame(), &tickets, status, page, is_more))
}

pub(super) async fn show(
    State(state): Shared,
    headers: HeaderMap,
    asked: Asked,
) -> Result<Response, Away> {
    let visit = Visit::of(&state, &headers).await?;
    let store = store(&state)?;
    let fields = asked
        .ok()
        .and_then(|Query(pairs)| once(pairs))
        .ok_or(Away::Unclear("The address is not complete."))?;
    let ticket = store.gm_read(ticket_of(&fields)?).await.map_err(refused)?;
    Ok(ticket_page(&visit.frame(), &ticket))
}

pub(super) async fn answer(
    State(state): Shared,
    headers: HeaderMap,
    form: Posted,
) -> Result<Response, Away> {
    let (visit, fields) = Visit::posted(&state, &headers, form).await?;
    let store = store(&state)?;
    let ticket = ticket_of(&fields)?;
    let body = TicketBody::new(field(&fields, "body")).ok_or(Away::Unclear(
        "An answer has 1 to 2000 characters and no control character. Nothing was written.",
    ))?;
    let gm = visit.session.account;
    store
        .gm_answer(gm, ticket, body, now(&state))
        .await
        .map_err(refused)?;
    tracing::info!(account_id = gm.0, ticket, "a GM answered a support ticket");
    Ok(to_ticket(ticket))
}

pub(super) async fn close(
    State(state): Shared,
    headers: HeaderMap,
    form: Posted,
) -> Result<Response, Away> {
    let (visit, fields) = Visit::posted(&state, &headers, form).await?;
    let store = store(&state)?;
    let ticket = ticket_of(&fields)?;
    let gm = visit.session.account;
    store
        .gm_close(gm, ticket, now(&state))
        .await
        .map_err(refused)?;
    tracing::info!(account_id = gm.0, ticket, "a GM closed a support ticket");
    Ok(to_ticket(ticket))
}

fn who(ticket: &TicketSummary) -> String {
    let character = ticket
        .character
        .as_ref()
        .map_or_else(String::new, |(_, name)| format!(" ({})", escape(name)));
    format!("{}{character}", escape(&ticket.account_name))
}

fn list_page(
    frame: &Frame<'_>,
    tickets: &[TicketSummary],
    status: Option<TicketStatus>,
    page: u16,
    is_more: bool,
) -> Response {
    let mut filters = format!(r#"<p><a href="{}">all</a>"#, paths::TICKETS);
    for shown in TicketStatus::ALL {
        let _ = write!(
            filters,
            r#" · <a href="{}?status={name}">{name}</a>"#,
            paths::TICKETS,
            name = status_name(shown)
        );
    }
    filters.push_str("</p>");
    let mut rows = String::new();
    for ticket in tickets {
        let new = if ticket.gm_unread { " <b>new</b>" } else { "" };
        let _ = write!(
            rows,
            r#"<tr><td><a href="{}?id={id}">#{id}</a>{new}</td><td>{}</td><td>{:?}</td><td>{}</td><td>{}</td></tr>"#,
            paths::TICKET,
            who(ticket),
            ticket.category,
            status_name(ticket.status),
            ticket.updated_at.strftime("%Y-%m-%d %H:%M UTC"),
            id = ticket.id,
        );
    }
    let filter = status.map_or_else(String::new, |s| format!("status={}&amp;", status_name(s)));
    let mut more = String::new();
    if page > 0 {
        let _ = write!(
            more,
            r#"<a href="{}?{filter}page={}">Newer page</a> "#,
            paths::TICKETS,
            page - 1
        );
    }
    if is_more {
        let _ = write!(
            more,
            r#"<a href="{}?{filter}page={}">Next page</a>"#,
            paths::TICKETS,
            page.saturating_add(1)
        );
    }
    let main = format!(
        "<section><h2>Support tickets</h2>{filters}<table><tr><th>Ticket</th><th>Account (character)</th><th>Subject</th><th>State</th><th>Last change</th></tr>{rows}</table><p>{more}</p></section>"
    );
    pages::page(frame, "Support tickets", &main)
}

fn ticket_page(frame: &Frame<'_>, ticket: &TicketView) -> Response {
    let summary = &ticket.summary;
    let mut main = format!(
        "<section><h2>Ticket #{} · {:?} · {}</h2><p>{}</p>",
        summary.id,
        summary.category,
        status_name(summary.status),
        who(summary),
    );
    for message in &ticket.messages {
        let author = if message.from_gm { "GM" } else { "Player" };
        let _ = write!(
            main,
            r#"<div class="note">{author} · {}</div><pre>{}</pre>"#,
            message.written_at.strftime("%Y-%m-%d %H:%M UTC"),
            escape(&message.body),
        );
    }
    if summary.status != TicketStatus::Closed {
        let id = hidden("id", &summary.id.to_string());
        let _ = write!(
            main,
            r#"<form method="post" action="{}">{}{id}<label>Answer (the player reads it in the game's support window)<br><textarea name="body" required maxlength="{BODY_MAX_CHARS}"></textarea></label><button>Answer</button></form><form method="post" action="{}">{}{id}<button class="plain">Close the ticket</button></form>"#,
            paths::TICKET_ANSWER,
            token(frame),
            paths::TICKET_CLOSE,
            token(frame),
        );
    }
    main.push_str("</section>");
    pages::page(frame, "Support ticket", &main)
}

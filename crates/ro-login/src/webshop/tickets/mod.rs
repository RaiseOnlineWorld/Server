//! The player's support ticket window (K301 (3), K308 (6); `docs/phase-8/support-tickets.md`).
//!
//! The client's support button opens `WebTicketSystem`, a web window like the shop's: the same embedded
//! browser and the same `?sessionKey=…&user_id=…` (`docs/phase-9/re-p9-static-batch10.md` P8-T1, batch 13). Its
//! address (`GetURLToBrowserByType` of the ticket type) is not clear text in the client, so where the pages
//! are served is configured ([`TicketPlace`]): by default beside the shop, on its host, under `/support`.
//!
//! **Session.** Exactly the shop's: the first open names the login session and its account, which World checks
//! (its character must be in the game); the page then carries the shop's page token of that session in every
//! link and form, and every request checks the session again ([`super::handlers::token_call`]). The token is
//! random, never sent by a browser on its own and never logged, so it is also the forms' guard against
//! forged requests: a form without the token of a live session changes nothing.
//!
//! **Pages.** Server-written HTML without any script; every text from outside is escaped ([`pages`]). The
//! rules (own account only, the limits) are the store's ([`crate::support::TicketStore`]). The text of a ticket
//! never reaches a log line.

mod pages;

use std::sync::Arc;

use axum::extract::rejection::FormRejection;
use axum::extract::{Query, Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Form, Router};
use ro_db::support_ticket::{TicketBody, TicketCategory, TicketError};

use super::handlers::{PageQuery, Peer, ShopCall, address, bounded, page_session, token_call};
use super::texts::Lang;
use super::{ShopFailure, ShopState};
use crate::support::{TicketStore, TicketWriter};

type Shared = Arc<ShopState>;
type Posted = Result<Form<Vec<(String, String)>>, FormRejection>;

/// The largest form: a message of 2000 characters of four bytes each, percent-encoded, and the rest.
pub const TICKET_BODY_LIMIT_BYTES: usize = 32 * 1024;

/// The path of the ticket pages when the configuration names none.
pub const DEFAULT_TICKET_PATH: &str = "/support";

/// Where the ticket pages are served: a host and the path they begin with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketPlace {
    host: String,
    /// `""` for the root, else `/a/b` without a slash at the end.
    base: String,
}

/// Why a configured place is refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TicketPlaceError {
    /// The host is empty or holds more than a host name.
    #[error("the support ticket host must be a plain host name")]
    Host,
    /// The path does not begin with `/` or holds more than letters, digits, `-`, `_` and single slashes.
    #[error("the support ticket path must be like /support")]
    Path,
    /// The pages would take the shop's own front page.
    #[error("on the shop's host the support ticket path cannot be /")]
    ShopRoot,
}

impl TicketPlace {
    /// The place of `path` on `host`; `shop_host` is the shop's, whose root the pages may not take.
    ///
    /// # Errors
    /// [`TicketPlaceError`].
    pub fn new(host: &str, path: &str, shop_host: &str) -> Result<Self, TicketPlaceError> {
        let is_host = !host.is_empty()
            && host
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
        if !is_host {
            return Err(TicketPlaceError::Host);
        }
        let base = path.trim_end_matches('/');
        let is_path = path.starts_with('/')
            && !base.contains("//")
            && base
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '-' | '_'));
        if !is_path {
            return Err(TicketPlaceError::Path);
        }
        if base.is_empty() && host.eq_ignore_ascii_case(shop_host) {
            return Err(TicketPlaceError::ShopRoot);
        }
        Ok(Self {
            host: host.to_ascii_lowercase(),
            base: base.to_owned(),
        })
    }

    /// Whether `host` (a port and the case do not matter) is the place's.
    pub fn is_host(&self, host: Option<&str>) -> bool {
        host.and_then(|h| h.split(':').next())
            .is_some_and(|name| name.eq_ignore_ascii_case(&self.host))
    }

    /// Whether a request for `path` on `host` is one of the pages.
    pub fn serves(&self, host: Option<&str>, path: &str) -> bool {
        self.is_host(host)
            && path
                .strip_prefix(self.base.as_str())
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    }

    /// The path of the page `page` (`""` is the list).
    fn path(&self, page: &str) -> String {
        format!("{}/{page}", self.base)
    }
}

/// The ticket side of the shop: where and what.
pub(super) struct ShopTickets {
    pub(super) place: TicketPlace,
    store: Arc<dyn TicketStore>,
}

impl ShopTickets {
    pub(super) fn new(place: TicketPlace, store: Arc<dyn TicketStore>) -> Self {
        Self { place, store }
    }
}

/// The pages' router, when the shop has them.
pub(super) fn router(state: &Shared) -> Option<Router> {
    let place = &state.tickets.as_ref()?.place;
    let mut routes = Router::new()
        .route(&place.path(""), get(list))
        .route(&place.path("new"), get(new_form).post(open))
        .route(&place.path("view"), get(view))
        .route(&place.path("reply"), axum::routing::post(reply))
        .route(&place.path("close"), axum::routing::post(close))
        .route(&place.path(pages::STYLES), get(pages::styles));
    if !place.base.is_empty() {
        routes = routes.route(&place.base, get(list));
    }
    Some(
        routes
            .fallback(not_found)
            .layer(axum::extract::DefaultBodyLimit::max(
                TICKET_BODY_LIMIT_BYTES,
            ))
            .layer(axum::middleware::from_fn(crate::router::request_timeout))
            .layer(axum::middleware::from_fn(protective_headers))
            .with_state(Arc::clone(state)),
    )
}

/// What a browser may do with a ticket page: load its style file and send forms to it, nothing else.
const CONTENT_POLICY: &str = "default-src 'none'; style-src 'self'; form-action 'self'; \
                              frame-ancestors 'none'; base-uri 'none'";

async fn protective_headers(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers
        .entry(header::CACHE_CONTROL)
        .or_insert(HeaderValue::from_static("no-store"));
    for (name, value) in [
        (header::CONTENT_SECURITY_POLICY, CONTENT_POLICY),
        (header::REFERRER_POLICY, "no-referrer"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::X_FRAME_OPTIONS, "DENY"),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    response
}

async fn not_found(Query(query): Query<PageQuery>) -> Response {
    let lang = query.lang();
    pages::refusal(
        lang,
        StatusCode::NOT_FOUND,
        pages::say(lang, "There is no such page.", "Böyle bir sayfa yok."),
    )
}

/// The answer to a request without a live session, or that the shop had no place for.
fn failure(lang: Lang, failure: &ShopFailure) -> Response {
    let (status, text) = match failure {
        ShopFailure::NotInGame => (
            StatusCode::FORBIDDEN,
            pages::say(
                lang,
                "Your character is not in the game right now. Try again in a moment.",
                "Karakterin şu anda oyunda değil. Birazdan tekrar dene.",
            ),
        ),
        ShopFailure::TooManyCalls => (
            StatusCode::TOO_MANY_REQUESTS,
            pages::say(
                lang,
                "Too many requests at once. Try again in a moment.",
                "Aynı anda çok fazla istek. Birazdan tekrar dene.",
            ),
        ),
        ShopFailure::OutcomeUnknown | ShopFailure::Unavailable => (
            StatusCode::SERVICE_UNAVAILABLE,
            pages::say(
                lang,
                "The support pages are unavailable. Try again later.",
                "Destek sayfaları şu anda kullanılamıyor. Daha sonra tekrar dene.",
            ),
        ),
        ShopFailure::SessionRejected
        | ShopFailure::Refused(_)
        | ShopFailure::RefusedLine { .. } => (
            StatusCode::FORBIDDEN,
            pages::say(
                lang,
                "Open the support window from the game while your character is in the game.",
                "Destek penceresini, karakterin oyundayken oyunun içinden aç.",
            ),
        ),
    };
    pages::refusal(lang, status, text)
}

/// The answer to a refusal of the store, as a page of its own.
fn store_failure(lang: Lang, error: &TicketError) -> Response {
    let (status, text) = match error {
        TicketError::NotFound => (
            StatusCode::NOT_FOUND,
            pages::say(
                lang,
                "There is no such ticket.",
                "Böyle bir destek talebi yok.",
            ),
        ),
        TicketError::Db(_) => {
            tracing::warn!(error = %error, "support ticket request failed");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                pages::say(
                    lang,
                    "The support pages are unavailable. Nothing may have been saved: look at your tickets before you write again.",
                    "Destek sayfaları şu anda kullanılamıyor. Kaydedilmemiş olabilir: tekrar yazmadan önce taleplerine bak.",
                ),
            )
        }
        TicketError::TooManyOpen | TicketError::TooManyMessages | TicketError::Closed => {
            (StatusCode::BAD_REQUEST, pages::limit_text(lang, error))
        }
    };
    pages::refusal(lang, status, text)
}

/// A request of a page link: the session of its `token`, or of the client's first open.
async fn visit(
    state: &ShopState,
    peer: Peer,
    query: &PageQuery,
) -> Result<(ShopCall, String), ShopFailure> {
    page_session(state, address(peer), query).await
}

/// A form of a page: its fields, once each, and the session of its `token`.
async fn posted(
    state: &ShopState,
    peer: Peer,
    form: Posted,
) -> Result<(ShopCall, String, Vec<(String, String)>), (Lang, ShopFailure)> {
    let fields = form.map(|Form(fields)| fields).unwrap_or_default();
    let lang = Lang::of(field(&fields, "lang"));
    let token = field(&fields, "token")
        .filter(|token| bounded(token))
        .ok_or((lang, ShopFailure::SessionRejected))?
        .to_owned();
    let call = token_call(state, &token, address(peer))
        .await
        .map_err(|f| (lang, f))?;
    Ok((call, token, fields))
}

/// The one value of the field `name`; `None` when it is missing or given twice.
fn field<'a>(fields: &'a [(String, String)], name: &str) -> Option<&'a str> {
    let mut found = fields.iter().filter(|(key, _)| key == name);
    match (found.next(), found.next()) {
        (Some((_, value)), None) => Some(value.as_str()),
        _ => None,
    }
}

fn tickets_of(state: &ShopState) -> Option<&ShopTickets> {
    state.tickets.as_ref()
}

/// A 303 to the page `page` of the place with the token and the language.
fn see(
    tickets: &ShopTickets,
    page: &str,
    token: &str,
    lang: Lang,
    ticket: Option<i64>,
) -> Response {
    let id = ticket.map_or_else(String::new, |id| format!("&id={id}"));
    let location = format!(
        "{}?token={token}&lang={}{id}",
        tickets.place.path(page),
        lang.code()
    );
    // The location is ours: a configured path, hexadecimal digits and a number.
    match HeaderValue::from_str(&location) {
        Ok(location) => (StatusCode::SEE_OTHER, [(header::LOCATION, location)]).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

fn now(state: &ShopState) -> jiff::Timestamp {
    jiff::Timestamp::from_millisecond(state.clock.unix_millis())
        .unwrap_or(jiff::Timestamp::UNIX_EPOCH)
}

async fn list(State(state): State<Shared>, peer: Peer, Query(query): Query<PageQuery>) -> Response {
    let lang = query.lang();
    let Some(tickets) = tickets_of(&state) else {
        return not_found(Query(query)).await;
    };
    let (call, token) = match visit(&state, peer, &query).await {
        Ok(found) => found,
        Err(f) => return failure(lang, &f),
    };
    let own = match tickets.store.own(call.account).await {
        Ok(own) => own,
        Err(error) => return store_failure(lang, &error),
    };
    pages::list(&pages::Frame::new(lang, &tickets.place, &token), &own)
}

async fn new_form(
    State(state): State<Shared>,
    peer: Peer,
    Query(query): Query<PageQuery>,
) -> Response {
    let lang = query.lang();
    let Some(tickets) = tickets_of(&state) else {
        return not_found(Query(query)).await;
    };
    match visit(&state, peer, &query).await {
        Ok((_, token)) => {
            pages::new_form(&pages::Frame::new(lang, &tickets.place, &token), None, "")
        }
        Err(f) => failure(lang, &f),
    }
}

async fn open(State(state): State<Shared>, peer: Peer, form: Posted) -> Response {
    let Some(tickets) = tickets_of(&state) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let (call, token, fields) = match posted(&state, peer, form).await {
        Ok(found) => found,
        Err((lang, f)) => return failure(lang, &f),
    };
    let lang = Lang::of(field(&fields, "lang"));
    let frame = pages::Frame::new(lang, &tickets.place, &token);
    let typed = field(&fields, "body").unwrap_or_default();
    let category = field(&fields, "category")
        .and_then(|code| code.parse::<i16>().ok())
        .and_then(TicketCategory::from_code);
    let (Some(category), Some(body)) = (category, TicketBody::new(typed)) else {
        return pages::new_form(&frame, Some(pages::body_text(lang)), typed);
    };
    let writer = TicketWriter {
        account: call.account,
        character: call.character,
    };
    match tickets
        .store
        .open(writer, category, body, now(&state))
        .await
    {
        Ok(id) => {
            tracing::info!(
                account_id = call.account.0,
                ticket = id,
                "support ticket opened"
            );
            see(tickets, "view", &token, lang, Some(id))
        }
        Err(error @ (TicketError::TooManyOpen | TicketError::TooManyMessages)) => {
            pages::new_form(&frame, Some(pages::limit_text(lang, &error)), typed)
        }
        Err(error) => store_failure(lang, &error),
    }
}

/// The `id` of a page link.
fn ticket_id(text: Option<&str>) -> Option<i64> {
    text.and_then(|id| id.parse::<i64>().ok())
        .filter(|id| *id > 0)
}

async fn view(
    State(state): State<Shared>,
    peer: Peer,
    Query(query): Query<PageQuery>,
    Query(id): Query<IdQuery>,
) -> Response {
    let lang = query.lang();
    let Some(tickets) = tickets_of(&state) else {
        return not_found(Query(query)).await;
    };
    let (call, token) = match visit(&state, peer, &query).await {
        Ok(found) => found,
        Err(f) => return failure(lang, &f),
    };
    let Some(id) = ticket_id(id.id.as_deref()) else {
        return store_failure(lang, &TicketError::NotFound);
    };
    match tickets.store.read_own(call.account, id).await {
        Ok(ticket) => pages::view(
            &pages::Frame::new(lang, &tickets.place, &token),
            &ticket,
            None,
        ),
        Err(error) => store_failure(lang, &error),
    }
}

/// The ticket number of a page link.
#[derive(Debug, Default, serde::Deserialize)]
struct IdQuery {
    id: Option<String>,
}

async fn reply(State(state): State<Shared>, peer: Peer, form: Posted) -> Response {
    let Some(tickets) = tickets_of(&state) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let (call, token, fields) = match posted(&state, peer, form).await {
        Ok(found) => found,
        Err((lang, f)) => return failure(lang, &f),
    };
    let lang = Lang::of(field(&fields, "lang"));
    let Some(id) = ticket_id(field(&fields, "id")) else {
        return store_failure(lang, &TicketError::NotFound);
    };
    let typed = field(&fields, "body").unwrap_or_default();
    let refused = match TicketBody::new(typed) {
        None => pages::body_text(lang),
        Some(body) => match tickets
            .store
            .reply(call.account, id, body, now(&state))
            .await
        {
            Ok(()) => {
                tracing::info!(
                    account_id = call.account.0,
                    ticket = id,
                    "support ticket answered by its player"
                );
                return see(tickets, "view", &token, lang, Some(id));
            }
            Err(error @ (TicketError::TooManyMessages | TicketError::Closed)) => {
                pages::limit_text(lang, &error)
            }
            Err(error) => return store_failure(lang, &error),
        },
    };
    // The page again, with the refusal and what was typed.
    match tickets.store.read_own(call.account, id).await {
        Ok(ticket) => pages::view(
            &pages::Frame::new(lang, &tickets.place, &token),
            &ticket,
            Some((refused, typed)),
        ),
        Err(error) => store_failure(lang, &error),
    }
}

async fn close(State(state): State<Shared>, peer: Peer, form: Posted) -> Response {
    let Some(tickets) = tickets_of(&state) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let (call, token, fields) = match posted(&state, peer, form).await {
        Ok(found) => found,
        Err((lang, f)) => return failure(lang, &f),
    };
    let lang = Lang::of(field(&fields, "lang"));
    let Some(id) = ticket_id(field(&fields, "id")) else {
        return store_failure(lang, &TicketError::NotFound);
    };
    match tickets.store.close_own(call.account, id, now(&state)).await {
        // A closed one stays closed: the page shows it as it is.
        Ok(()) | Err(TicketError::Closed) => see(tickets, "view", &token, lang, Some(id)),
        Err(error) => store_failure(lang, &error),
    }
}

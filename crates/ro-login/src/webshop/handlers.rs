//! The shop's routes: the pages, the design files, and the JSON call of a purchase
//! (`/ajax/buy`; the cart's and the gift's: [`super::cart_routes`], the orders box's:
//! [`super::order_routes`]). Every call checks the session again ([`super::ShopGateway::open`]).

use std::collections::BTreeSet;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

use axum::Extension;
use axum::Json;
use axum::Router;
use axum::extract::rejection::JsonRejection;
use axum::extract::{ConnectInfo, Path as UrlPath, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use ro_content::CashShopProductId;
use ro_protocol::enums::CashShopCategory;
use ro_util::credential::SessionKey;
use serde::Deserialize;
use serde_json::json;

use super::assets::{AssetKind, CACHE_CONTROL};
use super::calls::RunningCall;
use super::page::{FAVOURITES, MAX_QUERY_CHARS, PageView, listed, page_of, render};
use super::requests::{MALFORMED_TEXT, Outcome, Repeat, STILL_RUNNING_TEXT};
use super::texts::Lang;
use super::{ShopFailure, ShopSession, ShopState, refuse};

type Shared = Arc<ShopState>;

/// The peer address of a request, as the listener adds it to every request.
pub(super) type Peer = Option<Extension<ConnectInfo<SocketAddr>>>;

/// The longest session key or page token accepted (a session key is 20 hex characters).
const MAX_KEY_CHARS: usize = 64;

pub(super) fn routes() -> Router<Shared> {
    Router::new()
        .route("/", get(home))
        .route("/assets/{*path}", get(site_file))
        .route("/imgs/{*path}", get(site_image))
        .route("/images/{*path}", get(product_image))
        .route(super::STYLESHEET_PATH, get(stylesheet))
        .route("/ajax/buy", post(buy))
        .route("/ajax/favourite", post(favourite))
        .route("/{page}", get(page))
}

/// The query of a page: the client's first open carries `session_key` and `user_id`, a link of the
/// page carries `token`; `page` is the page of the list (a malformed one is the first), `q` the search.
/// The support ticket window names the key `sessionKey` (`docs/phase-9/re-p9-static-batch13.md`).
#[derive(Debug, Default, Deserialize)]
pub(super) struct PageQuery {
    #[serde(alias = "sessionKey")]
    session_key: Option<String>,
    user_id: Option<String>,
    token: Option<String>,
    lang: Option<String>,
    page: Option<String>,
    q: Option<String>,
}

impl PageQuery {
    /// The language the page asks for.
    pub(super) fn lang(&self) -> Lang {
        Lang::of(self.lang.as_deref())
    }

    /// The page of the list asked for, from 1.
    fn list_page(&self) -> usize {
        self.page
            .as_deref()
            .and_then(|page| page.trim().parse::<usize>().ok())
            .unwrap_or(1)
    }

    /// The search text, trimmed and cut to [`MAX_QUERY_CHARS`] characters.
    fn search(&self) -> String {
        let text = self.q.as_deref().unwrap_or_default().trim();
        text.chars().take(MAX_QUERY_CHARS).collect()
    }
}

pub(super) fn bounded(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= MAX_KEY_CHARS
        && text.chars().all(|c| c.is_ascii_alphanumeric())
}

/// A call of a live session. It counts against the account's limit ([`super::calls`]) until it is
/// dropped, so a handler keeps it to its end.
#[derive(Debug)]
pub(super) struct ShopCall {
    session: ShopSession,
    _running: RunningCall,
}

impl std::ops::Deref for ShopCall {
    type Target = ShopSession;

    fn deref(&self) -> &ShopSession {
        &self.session
    }
}

/// The session of a page request, and the page token to write into the page.
pub(super) async fn page_session(
    state: &ShopState,
    peer: Option<IpAddr>,
    query: &PageQuery,
) -> Result<(ShopCall, String), ShopFailure> {
    if let (Some(key), Some(user)) = (&query.session_key, &query.user_id) {
        let user_id = user
            .parse::<i64>()
            .map_err(|_| ShopFailure::SessionRejected)?;
        if !bounded(key) {
            return Err(ShopFailure::SessionRejected);
        }
        let session = state
            .open_for(peer, &SessionKey::new(key.clone()), user_id)
            .await?;
        // Counted once World knows the account: a forged `user_id` must not use up another's calls.
        let running = state.begin_call(user_id)?;
        let token = state.issue_page(session.session.clone(), user_id, peer);
        let call = ShopCall {
            session,
            _running: running,
        };
        return Ok((call, token));
    }
    let token = query
        .token
        .as_deref()
        .filter(|t| bounded(t))
        .ok_or(ShopFailure::SessionRejected)?;
    let call = token_call(state, token, peer).await?;
    Ok((call, token.to_owned()))
}

/// The call of a page of ours from `peer`: counted before World is asked. A token whose session is over is
/// forgotten (area review M-7). Every call names its address, so the session of a GM answers only at the
/// address of the GM's login (K309 (6)), and a player's shop session only at its login's (K407 (3)); a refusal
/// from another address than the token's keeps the token for the page at home.
pub(super) async fn token_call(
    state: &ShopState,
    token: &str,
    peer: Option<IpAddr>,
) -> Result<ShopCall, ShopFailure> {
    let known = super::locked(&state.pages).session_of(token);
    let (key, user_id) = known.ok_or(ShopFailure::SessionRejected)?;
    let running = state.begin_call(user_id)?;
    match state.open_session(&key, user_id, peer).await {
        Ok(session) => Ok(ShopCall {
            session,
            _running: running,
        }),
        Err(failure) => {
            if failure == ShopFailure::SessionRejected {
                super::locked(&state.pages).forget_after_refusal(token, peer);
            }
            Err(failure)
        }
    }
}

/// The answer of a purchase whose outcome is not known (our own text, `guessed`).
const OUTCOME_UNKNOWN_TEXT: &str =
    "Your purchase was not confirmed. Look in your orders box before you buy again.";

/// The answer without a live session (our own text, `guessed`).
const NO_SESSION_TEXT: &str = "Open the shop from the game while your character is in the game.";

/// The answer while the character of a live session is away, for example between two zones (our own
/// text, `guessed`); the page stays good.
const NOT_IN_GAME_TEXT: &str =
    "Your character is not in the game right now. Try again in a moment.";

/// The answer beyond the call limit (our own text, `guessed`); nothing was asked or paid.
const TOO_MANY_CALLS_TEXT: &str = "Too many requests at once. Try again in a moment.";

/// The answer while World or the database is unavailable (our own text, `guessed`).
const UNAVAILABLE_TEXT: &str = "The shop is unavailable. Try again later.";

fn failure_page(lang: Lang, failure: &ShopFailure) -> Response {
    let status = match failure {
        ShopFailure::SessionRejected | ShopFailure::NotInGame => StatusCode::FORBIDDEN,
        ShopFailure::TooManyCalls => StatusCode::TOO_MANY_REQUESTS,
        ShopFailure::Refused(_) | ShopFailure::RefusedLine { .. } => StatusCode::BAD_REQUEST,
        ShopFailure::OutcomeUnknown | ShopFailure::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
    };
    let text = match failure {
        ShopFailure::SessionRejected => NO_SESSION_TEXT,
        ShopFailure::NotInGame => NOT_IN_GAME_TEXT,
        ShopFailure::TooManyCalls => TOO_MANY_CALLS_TEXT,
        ShopFailure::Refused(text) | ShopFailure::RefusedLine { text, .. } => text,
        ShopFailure::OutcomeUnknown => OUTCOME_UNKNOWN_TEXT,
        ShopFailure::Unavailable => UNAVAILABLE_TEXT,
    };
    (
        status,
        Html(format!(
            r#"<!DOCTYPE html><html lang="{}"><head><meta charset="utf-8"></head><body><p>{}</p></body></html>"#,
            lang.code(),
            lang.say(text)
        )),
    )
        .into_response()
}

async fn home(State(state): State<Shared>, peer: Peer, Query(query): Query<PageQuery>) -> Response {
    render_page(&state, "", address(peer), &query).await
}

async fn page(
    State(state): State<Shared>,
    peer: Peer,
    UrlPath(path): UrlPath<String>,
    Query(query): Query<PageQuery>,
) -> Response {
    render_page(&state, &path, address(peer), &query).await
}

/// The client's address; the listener adds it to every request.
pub(super) fn address(peer: Peer) -> Option<IpAddr> {
    peer.map(|Extension(ConnectInfo(peer))| peer.ip())
}

async fn render_page(
    state: &ShopState,
    path: &str,
    peer: Option<IpAddr>,
    query: &PageQuery,
) -> Response {
    let lang = Lang::of(query.lang.as_deref());
    let Some((_, category)) = page_of(path) else {
        return refuse(StatusCode::NOT_FOUND, "no such page");
    };
    let (session, token) = match page_session(state, peer, query).await {
        Ok(found) => found,
        Err(failure) => return failure_page(lang, &failure),
    };
    let wallet = match state.gateway.wallet(&session).await {
        Ok(wallet) => wallet,
        Err(failure) => return failure_page(lang, &failure),
    };
    let favourites: BTreeSet<CashShopProductId> = match state.gateway.favourites(&session).await {
        Ok(marked) => marked.into_iter().collect(),
        Err(failure) => return failure_page(lang, &failure),
    };
    let content = state.content();
    let mut products = listed(&content.cash_shop, category);
    if path == FAVOURITES {
        products.retain(|product| favourites.contains(&product.id));
    }
    let popular = listed(&content.cash_shop, Some(CashShopCategory::PopularColumn));
    let search = query.search();
    Html(render(&PageView {
        lang,
        path,
        products: &products,
        page: query.list_page(),
        query: &search,
        popular: &popular,
        favourites: &favourites,
        token: &token,
        wallet,
        in_cart: super::cart::pieces(super::locked(&state.carts).lines(session.account)),
    }))
    .into_response()
}

async fn serve_file(state: &ShopState, kind: AssetKind, path: &str) -> Response {
    let Some(asset) = state.assets.open(kind, path).await else {
        return refuse(StatusCode::NOT_FOUND, "not found");
    };
    (
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static(asset.content_type),
            ),
            (header::CONTENT_LENGTH, HeaderValue::from(asset.length)),
            (
                header::CACHE_CONTROL,
                HeaderValue::from_static(CACHE_CONTROL),
            ),
        ],
        asset.into_body(),
    )
        .into_response()
}

async fn site_file(State(state): State<Shared>, UrlPath(path): UrlPath<String>) -> Response {
    serve_file(&state, AssetKind::Site, &format!("assets/{path}")).await
}

async fn site_image(State(state): State<Shared>, UrlPath(path): UrlPath<String>) -> Response {
    serve_file(&state, AssetKind::Site, &format!("imgs/{path}")).await
}

async fn product_image(State(state): State<Shared>, UrlPath(path): UrlPath<String>) -> Response {
    serve_file(&state, AssetKind::ProductImage, &path).await
}

/// The official styles and ours: one copy in memory, whoever reads it how slowly.
async fn stylesheet(State(state): State<Shared>) -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/css; charset=utf-8"),
            (header::CACHE_CONTROL, CACHE_CONTROL),
        ],
        state.stylesheet.clone(),
    )
        .into_response()
}

/// The call of a JSON request from `peer`: its `token` header.
pub(super) async fn call_session(
    state: &ShopState,
    headers: &HeaderMap,
    peer: Option<IpAddr>,
) -> Result<ShopCall, ShopFailure> {
    let token = headers
        .get("token")
        .and_then(|v| v.to_str().ok())
        .filter(|t| bounded(t))
        .ok_or(ShopFailure::SessionRejected)?;
    token_call(state, token, peer).await
}

/// A refusal of a call with its text.
pub(super) fn refusal_json(lang: Lang, text: &'static str) -> Response {
    error_json(lang.say(text))
}

/// A refusal whose text is made up already.
pub(super) fn error_json(text: &str) -> Response {
    Json(json!({"type": "error", "message": text})).into_response()
}

pub(super) fn failure_json(lang: Lang, failure: &ShopFailure) -> Response {
    let (status, message) = failure_status(failure);
    let mut answer = refusal_json(lang, message);
    *answer.status_mut() = status;
    answer
}

/// The status and the text of a failed call: a refusal is an answer (200) with its own text.
pub(super) fn failure_status(failure: &ShopFailure) -> (StatusCode, &'static str) {
    match failure {
        ShopFailure::SessionRejected => (StatusCode::FORBIDDEN, NO_SESSION_TEXT),
        ShopFailure::NotInGame => (StatusCode::FORBIDDEN, NOT_IN_GAME_TEXT),
        ShopFailure::TooManyCalls => (StatusCode::TOO_MANY_REQUESTS, TOO_MANY_CALLS_TEXT),
        ShopFailure::Refused(text) | ShopFailure::RefusedLine { text, .. } => {
            (StatusCode::OK, text)
        }
        ShopFailure::OutcomeUnknown => (StatusCode::SERVICE_UNAVAILABLE, OUTCOME_UNKNOWN_TEXT),
        ShopFailure::Unavailable => (StatusCode::SERVICE_UNAVAILABLE, UNAVAILABLE_TEXT),
    }
}

/// The body of `/ajax/buy`; `request` is the page's key of this purchase (P9-614, [`super::requests`]).
#[derive(Debug, Deserialize)]
pub(super) struct BuyBody {
    id: i32,
    #[serde(default)]
    request: Option<String>,
}

/// The answer to a purchase that was bought.
pub(super) const BOUGHT_TEXT: &str = "Bought. Your order waits in your orders box.";

/// The success answer of a purchase or a gift, with the balance after it.
pub(super) async fn bought_json(
    state: &ShopState,
    session: &ShopSession,
    lang: Lang,
    text: &'static str,
) -> Response {
    let balance = state.gateway.balance(session).await.ok();
    Json(json!({
        "type": "success",
        "message": lang.say(text),
        "balance": balance,
    }))
    .into_response()
}

/// The answer to a request whose key ran already ([`super::requests`]): the first one's success again,
/// that it still runs, or that it was not confirmed; nothing is asked for again.
pub(super) async fn repeat_json(
    state: &ShopState,
    session: &ShopSession,
    lang: Lang,
    repeat: Repeat,
    bought: &'static str,
) -> Response {
    match repeat {
        Repeat::Malformed => refusal_json(lang, MALFORMED_TEXT),
        Repeat::Running => refusal_json(lang, STILL_RUNNING_TEXT),
        Repeat::Finished(Outcome::Bought) => bought_json(state, session, lang, bought).await,
        Repeat::Finished(Outcome::Unconfirmed) => failure_json(lang, &ShopFailure::OutcomeUnknown),
    }
}

async fn buy(
    State(state): State<Shared>,
    headers: HeaderMap,
    peer: Peer,
    body: Result<Json<BuyBody>, JsonRejection>,
) -> Response {
    let lang = Lang::of_call(&headers);
    let session = match call_session(&state, &headers, address(peer)).await {
        Ok(session) => session,
        Err(failure) => return failure_json(lang, &failure),
    };
    let Ok(Json(body)) = body else {
        return failure_json(lang, &ShopFailure::Refused("no such product"));
    };
    let pending = match state.begin_request(session.account.0, body.request.as_deref()) {
        Ok(pending) => pending,
        Err(repeat) => return repeat_json(&state, &session, lang, repeat, BOUGHT_TEXT).await,
    };
    let answer = state
        .gateway
        .buy(&session, CashShopProductId(body.id))
        .await;
    pending.finish(&answer);
    match answer {
        Ok(()) => {
            tracing::info!(
                account_id = session.account.0,
                product = body.id,
                "web shop purchase"
            );
            bought_json(&state, &session, lang, BOUGHT_TEXT).await
        }
        Err(failure) => failure_json(lang, &failure),
    }
}

/// The body of `/ajax/favourite`: the state the page wants, so that a double click changes nothing.
#[derive(Debug, Deserialize)]
struct FavouriteBody {
    id: i32,
    marked: bool,
}

async fn favourite(
    State(state): State<Shared>,
    headers: HeaderMap,
    peer: Peer,
    body: Result<Json<FavouriteBody>, JsonRejection>,
) -> Response {
    let lang = Lang::of_call(&headers);
    let session = match call_session(&state, &headers, address(peer)).await {
        Ok(session) => session,
        Err(failure) => return failure_json(lang, &failure),
    };
    let known = body.ok().map(|Json(body)| body);
    let Some(body) = known.filter(|b| {
        state
            .content()
            .cash_shop
            .get(CashShopProductId(b.id))
            .is_some()
    }) else {
        return refusal_json(lang, "no such product");
    };
    let product = CashShopProductId(body.id);
    match state
        .gateway
        .set_favourite(&session, product, body.marked)
        .await
    {
        Ok(()) => {
            Json(json!({"type": "success", "id": body.id, "marked": body.marked})).into_response()
        }
        Err(failure) => failure_json(lang, &failure),
    }
}

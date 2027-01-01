//! The panel's routes. A page shows; a form changes one thing and leads back to a page (303), so that a
//! reload repeats nothing. What a form came to waits in the session ([`Notice`]), never in the address.
//!
//! A change of a password, of a reset or of a gift runs in a task of its own: a browser that goes away,
//! or the request timeout, cannot stop it halfway between the database and what must follow.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::extract::rejection::{FormRejection, QueryRejection};
use axum::extract::{ConnectInfo, Path, Query, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Form};
use jiff::Timestamp;
use ro_db::{AccountRow, PasswordError, PasswordHash, SealReset};
use ro_util::AccountId;
use serde::Deserialize;

use super::auth::{self, AuthFailure};
use super::gateway::PanelFailure;
use super::lang::{LANG_COOKIE, Lang, cookie};
use super::notice::Notice;
use super::pages::{self, Frame};
use super::session::Session;
use super::{MAX_PASSWORD_BYTES, MIN_PASSWORD_CHARS, PanelOrigin, PanelState, paths};
use crate::places::count_refused;
use crate::webshop::calls::RunningCall;

pub(super) type Shared = State<Arc<PanelState>>;
pub(super) type Peer = Option<Extension<ConnectInfo<SocketAddr>>>;
pub(super) type Posted<T> = Result<Form<T>, FormRejection>;

/// The digits of an item protection password (K194), and of the old one as the game's window may have
/// taught it, with one more at the end.
const SEAL_DIGITS: std::ops::RangeInclusive<usize> = 4..=9;
const OLD_SEAL_DIGITS: std::ops::RangeInclusive<usize> = 4..=10;

// ---------------------------------------------------------------- before every handler

/// Lets through only requests for the panel's own host, and forms only from its own pages.
pub(super) async fn own_address_only(
    State(state): Shared,
    request: Request,
    next: Next,
) -> Response {
    match foreign(&state.origin, request.method(), request.headers()) {
        Some(refusal) => refusal,
        None => next.run(request).await,
    }
}

/// The refusal of a request that is not for `origin`, or of a form that does not come from it.
///
/// A foreign name that points here (DNS rebinding) has another `Host`. A form of another site has
/// another `Origin`, or none; browsers send it with every POST. The session's token in the form is the
/// second lock, and the cookie's `SameSite` the third.
pub(super) fn foreign(
    origin: &PanelOrigin,
    method: &Method,
    headers: &HeaderMap,
) -> Option<Response> {
    let text = |name: header::HeaderName| headers.get(name).and_then(|v| v.to_str().ok());
    let lang = Lang::of_request(headers);
    if text(header::HOST) != Some(origin.host()) {
        let mut response = pages::plain(
            lang,
            lang.of(
                "This page has another address.",
                "Bu sayfanın adresi başka.",
            ),
        );
        *response.status_mut() = StatusCode::MISDIRECTED_REQUEST;
        return Some(response);
    }
    if matches!(*method, Method::GET | Method::HEAD) {
        return None;
    }
    let site = headers
        .get("sec-fetch-site")
        .and_then(|value| value.to_str().ok());
    let is_ours = text(header::ORIGIN) == Some(origin.as_str())
        && site.is_none_or(|site| site == "same-origin");
    if is_ours {
        return None;
    }
    tracing::info!("panel form of another site refused");
    count_refused("panel_foreign_form");
    Some(Away::Foreign(lang).into_response())
}

/// Why a request gets no page of its session.
pub(super) enum Away {
    /// No live session.
    Login,
    /// A form that does not come from a page of the session.
    Foreign(Lang),
    /// The account asks too much at once.
    TooMany(Lang),
    /// The server side failed.
    Failed(Lang, PanelFailure),
}

impl IntoResponse for Away {
    fn into_response(self) -> Response {
        let (status, lang, notice) = match self {
            Self::Login => return see(paths::LOGIN),
            Self::Foreign(lang) => {
                let mut response = pages::plain(
                    lang,
                    lang.of(
                        "This form is no longer valid. Nothing was changed. Open the page again.",
                        "Bu form artık geçerli değil. Hiçbir şey değiştirilmedi. Sayfayı yeniden aç.",
                    ),
                );
                *response.status_mut() = StatusCode::FORBIDDEN;
                return response;
            }
            Self::TooMany(lang) => (StatusCode::TOO_MANY_REQUESTS, lang, Notice::Busy),
            Self::Failed(lang, failure) => (
                StatusCode::SERVICE_UNAVAILABLE,
                lang,
                Notice::Failed(failure),
            ),
        };
        let mut response = pages::plain(lang, &notice.text(lang));
        *response.status_mut() = status;
        response
    }
}

/// 303 to `path`.
fn see(path: &'static str) -> Response {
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

impl PanelState {
    /// The name of the session's cookie. `__Host-` makes browsers refuse it from any other host and
    /// without TLS; plain HTTP exists on this machine only.
    fn cookie_name(&self) -> &'static str {
        if self.origin.is_https() {
            "__Host-panel"
        } else {
            "panel"
        }
    }

    fn session_cookie(&self, id: &str, rest: &str) -> String {
        let secure = if self.origin.is_https() {
            "; Secure"
        } else {
            ""
        };
        format!(
            "{}={id}; Path=/; HttpOnly; SameSite=Strict{secure}{rest}",
            self.cookie_name()
        )
    }

    /// Opens a session for `account` and leads to `path` with its cookie.
    pub(super) fn enter(
        &self,
        account: AccountId,
        login_name: String,
        notice: Option<Notice>,
        path: &'static str,
    ) -> (String, Response) {
        let (id, csrf) = (self.draw(), self.draw());
        {
            let mut sessions = self.sessions();
            sessions.open(id.clone(), csrf, (account, login_name), self.clock().now());
            if let Some(notice) = notice {
                sessions.tell(&id, notice);
            }
        }
        let response = with_cookie(see(path), &self.session_cookie(&id, ""));
        (id, response)
    }

    fn now(&self) -> Timestamp {
        Timestamp::from_millisecond(self.clock().unix_millis()).unwrap_or(Timestamp::UNIX_EPOCH)
    }
}

/// A request of a live session. It counts against the account's calls until it is dropped.
pub(super) struct Visit {
    id: String,
    pub(super) session: Session,
    pub(super) lang: Lang,
    _running: RunningCall,
}

impl Visit {
    pub(super) fn of(state: &PanelState, headers: &HeaderMap) -> Result<Self, Away> {
        let lang = Lang::of_request(headers);
        let now = state.clock().now();
        let id = cookie(headers, state.cookie_name()).ok_or(Away::Login)?;
        let session = state.sessions().find(id, now).ok_or(Away::Login)?;
        let running = state
            .calls
            .begin(session.account.0, now)
            .ok_or(Away::TooMany(lang))?;
        Ok(Self {
            id: id.to_owned(),
            session,
            lang,
            _running: running,
        })
    }

    /// What a failure of the server side leads to: an account that is not what it was ends the session.
    pub(super) fn failed(&self, state: &PanelState, failure: PanelFailure) -> Away {
        if failure == PanelFailure::AccountGone {
            state.sessions().close(&self.id);
            return Away::Login;
        }
        Away::Failed(self.lang, failure)
    }

    /// Leads to `path`, which tells `notice`.
    pub(super) fn back(&self, state: &PanelState, path: &'static str, notice: Notice) -> Response {
        if notice == Notice::Failed(PanelFailure::AccountGone) {
            state.sessions().close(&self.id);
            return see(paths::LOGIN);
        }
        state.sessions().tell(&self.id, notice);
        see(path)
    }

    /// The page `draw` writes, with the reset's warning and the waiting notice.
    pub(super) async fn show(
        &self,
        state: &PanelState,
        draw: impl FnOnce(&Frame<'_>) -> Response,
    ) -> Result<Response, Away> {
        let reset = state
            .gateway
            .reset(self.session.account)
            .await
            .map_err(|failure| self.failed(state, failure))?;
        let page = draw(&Frame {
            lang: self.lang,
            login_name: &self.session.login_name,
            csrf: &self.session.csrf,
            reset,
            notice: self.session.notice,
        });
        if self.session.notice.is_some() {
            state.sessions().told(&self.id);
        }
        Ok(page)
    }
}

/// The token every form carries.
pub(super) trait SessionForm {
    fn csrf(&self) -> &str;
}

/// Compared without telling by the time how much of it fits.
pub(super) fn is_same_token(sent: &str, kept: &str) -> bool {
    sent.len() == kept.len()
        && sent
            .bytes()
            .zip(kept.bytes())
            .fold(0_u8, |differing, (a, b)| differing | (a ^ b))
            == 0
}

/// The visit and the fields of a form that comes from a page of its session.
pub(super) fn posted<T: SessionForm>(
    state: &PanelState,
    headers: &HeaderMap,
    form: Posted<T>,
) -> Result<(Visit, T), Away> {
    let visit = Visit::of(state, headers)?;
    match form {
        Ok(Form(form)) if is_same_token(form.csrf(), &visit.session.csrf) => Ok((visit, form)),
        _ => {
            count_refused("panel_foreign_form");
            Err(Away::Foreign(visit.lang))
        }
    }
}

/// Runs `change` to its end, whatever becomes of the request.
pub(super) async fn to_its_end<F>(change: F) -> Result<(), PanelFailure>
where
    F: Future<Output = Result<(), PanelFailure>> + Send + 'static,
{
    tokio::spawn(change).await.unwrap_or_else(|error| {
        tracing::error!(%error, "a change of the panel did not end");
        Err(PanelFailure::OutcomeUnknown)
    })
}

/// The notice of a change that came to `result`.
fn outcome(result: Result<(), PanelFailure>, good: Notice) -> Notice {
    result.map_or_else(Notice::Failed, |()| good)
}

// ---------------------------------------------------------------- without a session

pub(super) async fn home() -> Response {
    see(paths::OVERVIEW)
}

pub(super) async fn not_found(headers: HeaderMap) -> Response {
    let lang = Lang::of_request(&headers);
    let mut response = pages::plain(
        lang,
        lang.of("There is no such page.", "Böyle bir sayfa yok."),
    );
    *response.status_mut() = StatusCode::NOT_FOUND;
    response
}

pub(super) async fn styles() -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/css; charset=utf-8"),
            (header::CACHE_CONTROL, "public, max-age=3600"),
        ],
        pages::STYLES,
    )
        .into_response()
}

pub(super) async fn language(Path(code): Path<String>) -> Response {
    let Some(lang) = Lang::from_code(&code) else {
        return see(paths::OVERVIEW);
    };
    let chosen = format!(
        "{LANG_COOKIE}={}; Path=/; HttpOnly; SameSite=Lax; Max-Age=31536000",
        lang.code()
    );
    with_cookie(see(paths::OVERVIEW), &chosen)
}

pub(super) async fn login_page(headers: HeaderMap) -> Response {
    pages::login(Lang::of_request(&headers), None)
}

/// The fields of the login. No `Debug`: it holds a password.
#[derive(Deserialize)]
pub(super) struct LoginForm {
    name: String,
    password: String,
}

fn login_refused(lang: Lang, failure: AuthFailure) -> Response {
    let (status, text) = match failure {
        AuthFailure::Wrong => (
            StatusCode::FORBIDDEN,
            lang.of(
                "The account name or the password is wrong.",
                "Hesap adı veya şifre yanlış.",
            )
            .to_owned(),
        ),
        AuthFailure::Wait => (
            StatusCode::TOO_MANY_REQUESTS,
            Notice::PasswordWait.text(lang),
        ),
        AuthFailure::Busy => (StatusCode::SERVICE_UNAVAILABLE, Notice::Busy.text(lang)),
        AuthFailure::Unavailable => (
            StatusCode::SERVICE_UNAVAILABLE,
            Notice::Failed(PanelFailure::Unavailable).text(lang),
        ),
    };
    let mut response = pages::login(lang, Some(&text));
    *response.status_mut() = status;
    response
}

pub(super) async fn login(
    State(state): Shared,
    peer: Peer,
    headers: HeaderMap,
    form: Posted<LoginForm>,
) -> Response {
    let lang = Lang::of_request(&headers);
    let Some(Extension(ConnectInfo(peer))) = peer else {
        tracing::error!("panel login without the peer address");
        return login_refused(lang, AuthFailure::Unavailable);
    };
    let Ok(Form(form)) = form else {
        return login_refused(lang, AuthFailure::Wrong);
    };
    let started = state.clock().now();
    let account = match auth::check(&state, form.name.trim(), &form.password, peer.ip()).await {
        Ok(account) => account,
        Err(failure) => return login_refused(lang, failure),
    };
    // The browser gets a new session; the one it had ends.
    if let Some(old) = cookie(&headers, state.cookie_name()) {
        state.sessions().close(old);
    }
    let (id, response) = state.enter(account.id, account.login_name, None, paths::OVERVIEW);
    // The password changed while it was checked: this session came too late to be ended with the others.
    if state
        .login
        .inner()
        .password_changes
        .since(account.id, started)
    {
        state.sessions().close(&id);
        return login_refused(lang, AuthFailure::Wrong);
    }
    tracing::info!(account_id = account.id.0, "panel login accepted");
    if let Err(error) = state.gateway.logged_in(account.id, peer.ip()).await {
        tracing::warn!(account_id = account.id.0, %error, "panel login missing in the account's history");
    }
    response
}

// ---------------------------------------------------------------- pages

pub(super) async fn overview(State(state): Shared, headers: HeaderMap) -> Result<Response, Away> {
    let visit = Visit::of(&state, &headers)?;
    let account = state
        .gateway
        .account(visit.session.account)
        .await
        .map_err(|failure| visit.failed(&state, failure))?;
    let now = state.now();
    visit
        .show(&state, |frame| pages::overview(frame, &account, now))
        .await
}

/// `?page=`, from 0.
#[derive(Debug, Default, Deserialize)]
pub(super) struct PageQuery {
    #[serde(default)]
    page: u16,
}

pub(super) async fn orders(
    State(state): Shared,
    headers: HeaderMap,
    query: Result<Query<PageQuery>, QueryRejection>,
) -> Result<Response, Away> {
    let visit = Visit::of(&state, &headers)?;
    let page = query.map_or(0, |Query(query)| query.page);
    let (orders, is_more) = state
        .gateway
        .orders(visit.session.account, page)
        .await
        .map_err(|failure| visit.failed(&state, failure))?;
    visit
        .show(&state, |frame| pages::orders(frame, &orders, page, is_more))
        .await
}

pub(super) async fn gifts(State(state): Shared, headers: HeaderMap) -> Result<Response, Away> {
    let visit = Visit::of(&state, &headers)?;
    let (gifts, is_more) = state
        .gateway
        .gifts(visit.session.account)
        .await
        .map_err(|failure| visit.failed(&state, failure))?;
    visit
        .show(&state, |frame| pages::gifts(frame, &gifts, is_more))
        .await
}

pub(super) async fn security(State(state): Shared, headers: HeaderMap) -> Result<Response, Away> {
    let visit = Visit::of(&state, &headers)?;
    let account = state
        .gateway
        .account(visit.session.account)
        .await
        .map_err(|failure| visit.failed(&state, failure))?;
    let two_factor = super::two_factor::shown(&state, &visit).await?;
    visit
        .show(&state, |frame| {
            pages::security(
                frame,
                account.has_seal_password,
                account.has_email,
                &two_factor,
            )
        })
        .await
}

pub(super) async fn history(State(state): Shared, headers: HeaderMap) -> Result<Response, Away> {
    let visit = Visit::of(&state, &headers)?;
    let events = state
        .gateway
        .history(visit.session.account)
        .await
        .map_err(|failure| visit.failed(&state, failure))?;
    visit
        .show(&state, |frame| pages::history(frame, &events))
        .await
}

// ---------------------------------------------------------------- forms

/// A form without fields of its own.
#[derive(Deserialize)]
pub(super) struct BareForm {
    csrf: String,
}

/// The present account password alone.
#[derive(Deserialize)]
pub(super) struct PresentForm {
    csrf: String,
    present: String,
}

/// The present account password and a new password, twice.
#[derive(Deserialize)]
pub(super) struct NewPasswordForm {
    csrf: String,
    present: String,
    new: String,
    again: String,
}

/// The old item protection password and the new one, twice.
#[derive(Deserialize)]
pub(super) struct SealForm {
    csrf: String,
    old: String,
    new: String,
    again: String,
}

/// The gift to refuse.
#[derive(Deserialize)]
pub(super) struct GiftForm {
    csrf: String,
    order: i64,
    #[serde(default)]
    sure: String,
}

macro_rules! session_forms {
    ($($form:ty),*) => {$(
        impl SessionForm for $form {
            fn csrf(&self) -> &str {
                &self.csrf
            }
        }
    )*};
}
session_forms!(BareForm, PresentForm, NewPasswordForm, SealForm, GiftForm);

pub(super) async fn logout(
    State(state): Shared,
    headers: HeaderMap,
    form: Posted<BareForm>,
) -> Result<Response, Away> {
    let (visit, _) = posted(&state, &headers, form)?;
    state.sessions().close(&visit.id);
    let gone = state.session_cookie("", "; Max-Age=0");
    Ok(with_cookie(see(paths::LOGIN), &gone))
}

/// The account of the session once more, by its present password: the session alone is not enough.
pub(super) async fn proven(
    state: &PanelState,
    visit: &Visit,
    peer: Peer,
    present: &str,
) -> Result<AccountRow, Notice> {
    let Some(Extension(ConnectInfo(peer))) = peer else {
        tracing::error!("panel form without the peer address");
        return Err(Notice::Failed(PanelFailure::Unavailable));
    };
    match auth::check(state, &visit.session.login_name, present, peer.ip()).await {
        Ok(account) if account.id == visit.session.account => Ok(account),
        Ok(_) => Err(Notice::Failed(PanelFailure::AccountGone)),
        Err(AuthFailure::Wrong) => Err(Notice::WrongPassword),
        Err(AuthFailure::Wait) => Err(Notice::PasswordWait),
        Err(AuthFailure::Busy) => Err(Notice::Busy),
        Err(AuthFailure::Unavailable) => Err(Notice::Failed(PanelFailure::Unavailable)),
    }
}

/// The hash of a new password.
pub(super) async fn hashed(state: &PanelState, new: &str) -> Result<PasswordHash, Notice> {
    let _running = state.checks.try_acquire().map_err(|_| Notice::Busy)?;
    state.passwords.hash(new).await.map_err(|error| {
        if error == PasswordError::Busy {
            return Notice::Busy;
        }
        tracing::error!(%error, "panel password hashing failed");
        Notice::Failed(PanelFailure::Unavailable)
    })
}

/// A new account password: what the game's login window can send.
pub(super) fn is_good_password(new: &str) -> bool {
    new.chars().count() >= MIN_PASSWORD_CHARS
        && new.len() <= MAX_PASSWORD_BYTES
        && !new.chars().any(char::is_control)
}

fn has_digits(text: &str, digits: &std::ops::RangeInclusive<usize>) -> bool {
    digits.contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit())
}

pub(super) async fn password(
    State(state): Shared,
    peer: Peer,
    headers: HeaderMap,
    form: Posted<NewPasswordForm>,
) -> Result<Response, Away> {
    let (visit, form) = posted(&state, &headers, form)?;
    let refused = if form.new != form.again {
        Some(Notice::NotTheSame)
    } else if !is_good_password(&form.new) {
        Some(Notice::BadPassword)
    } else if form.new == form.present {
        Some(Notice::SameAsBefore)
    } else {
        None
    };
    if let Some(notice) = refused {
        return Ok(visit.back(&state, paths::SECURITY, notice));
    }
    let judged = async {
        let account = proven(&state, &visit, peer, &form.present).await?;
        Ok::<_, Notice>((account, hashed(&state, &form.new).await?))
    };
    let (account, new) = match judged.await {
        Ok(judged) => judged,
        Err(notice) => return Ok(visit.back(&state, paths::SECURITY, notice)),
    };
    let AccountRow {
        id,
        login_name,
        password_hash: old,
        email,
        ..
    } = account;
    let changed = replace_password(&state, id, old, new).await;
    Ok(match changed {
        Ok(()) => {
            tracing::info!(account_id = id.0, "account password changed in the panel");
            super::recovery::warn_of_password_change(
                &state,
                visit.lang,
                id,
                email,
                &login_name,
                super::recovery::PasswordChange::OnThePanel,
            );
            state
                .enter(
                    id,
                    login_name,
                    Some(Notice::PasswordChanged),
                    paths::SECURITY,
                )
                .1
        }
        Err(PanelFailure::OutcomeUnknown) => pages::login(
            visit.lang,
            Some(visit.lang.of(
                "The change was not confirmed. Log in with the new password; if it is refused, the old one still holds.",
                "Değişiklik onaylanmadı. Yeni şifreyle giriş yap; kabul edilmezse eski şifre hâlâ geçerlidir.",
            )),
        ),
        Err(failure) => visit.back(&state, paths::SECURITY, Notice::Failed(failure)),
    })
}

/// Stores the account password `new` in place of `old`, and ends what the old one held: every session
/// of the account in the panel and in the game, every mailed reset link (K300 (2)) and every mailed
/// confirmation link of an address (K309 (4)). Runs to its end.
pub(super) async fn replace_password(
    state: &Arc<PanelState>,
    id: AccountId,
    old: PasswordHash,
    new: PasswordHash,
) -> Result<(), PanelFailure> {
    let changing = Arc::clone(state);
    to_its_end(async move {
        let stored = changing.gateway.store_password(id, old, new).await;
        // An unconfirmed change may stand: then the old sessions must not.
        if matches!(stored, Ok(()) | Err(PanelFailure::OutcomeUnknown)) {
            let login = changing.login.inner();
            login.password_changes.note(id, login.clock.now());
            changing.sessions().close_account(id);
            changing.recovery().end_account(id);
            changing.emails().end_account(id);
            if let Err(error) = changing.gateway.end_game_sessions(id).await {
                tracing::error!(account_id = id.0, %error, "the account's sessions of the game were not ended with its password");
            }
        }
        stored
    })
    .await
}

pub(super) async fn seal_password(
    State(state): Shared,
    headers: HeaderMap,
    form: Posted<SealForm>,
) -> Result<Response, Away> {
    let (visit, form) = posted(&state, &headers, form)?;
    let refused = if form.new != form.again {
        Some(Notice::NotTheSame)
    } else if !has_digits(&form.new, &SEAL_DIGITS) || !has_digits(&form.old, &OLD_SEAL_DIGITS) {
        Some(Notice::BadSealPassword)
    } else if form.new == form.old {
        Some(Notice::SameAsBefore)
    } else {
        None
    };
    if let Some(notice) = refused {
        return Ok(visit.back(&state, paths::SECURITY, notice));
    }
    let new = match hashed(&state, &form.new).await {
        Ok(new) => new,
        Err(notice) => return Ok(visit.back(&state, paths::SECURITY, notice)),
    };
    let account = visit.session.account;
    let changing = Arc::clone(&state);
    let changed = to_its_end(async move {
        changing
            .gateway
            .change_seal_password(account, form.old, new)
            .await
    })
    .await;
    Ok(visit.back(
        &state,
        paths::SECURITY,
        outcome(changed, Notice::SealChanged),
    ))
}

pub(super) async fn request_reset(
    State(state): Shared,
    peer: Peer,
    headers: HeaderMap,
    form: Posted<PresentForm>,
) -> Result<Response, Away> {
    let (visit, form) = posted(&state, &headers, form)?;
    let owner = match proven(&state, &visit, peer, &form.present).await {
        Ok(account) => account,
        Err(notice) => return Ok(visit.back(&state, paths::SECURITY, notice)),
    };
    let account = owner.id;
    let changing = Arc::clone(&state);
    let asked = to_its_end(async move { changing.gateway.request_reset(account).await }).await;
    if asked.is_ok() {
        // K395: an owner with an e-mail address is warned by mail too.
        super::recovery::warn_of_seal_reset(&state, Lang::of_request(&headers), &owner);
    }
    Ok(visit.back(&state, paths::SECURITY, outcome(asked, Notice::ResetAsked)))
}

/// One click: the session is enough, since stopping harms nobody but who asked for the reset.
pub(super) async fn stop_reset(
    State(state): Shared,
    headers: HeaderMap,
    form: Posted<BareForm>,
) -> Result<Response, Away> {
    let (visit, _) = posted(&state, &headers, form)?;
    let account = visit.session.account;
    let changing = Arc::clone(&state);
    let stopped = to_its_end(async move { changing.gateway.stop_reset(account).await }).await;
    Ok(visit.back(
        &state,
        paths::SECURITY,
        outcome(stopped, Notice::ResetStopped),
    ))
}

pub(super) async fn finish_reset(
    State(state): Shared,
    peer: Peer,
    headers: HeaderMap,
    form: Posted<NewPasswordForm>,
) -> Result<Response, Away> {
    let (visit, form) = posted(&state, &headers, form)?;
    let refused = if form.new != form.again {
        Some(Notice::NotTheSame)
    } else if !has_digits(&form.new, &SEAL_DIGITS) {
        Some(Notice::BadSealPassword)
    } else {
        None
    };
    if let Some(notice) = refused {
        return Ok(visit.back(&state, paths::SECURITY, notice));
    }
    // Before any hash: the state is asked again when it is written.
    let reset = state.gateway.reset(visit.session.account).await;
    if !matches!(reset, Ok(SealReset::Open(_))) {
        let failure = reset.err().unwrap_or(PanelFailure::Reset);
        return Ok(visit.back(&state, paths::SECURITY, Notice::Failed(failure)));
    }
    let judged = async {
        let account = proven(&state, &visit, peer, &form.present).await?;
        Ok::<_, Notice>((account.id, hashed(&state, &form.new).await?))
    };
    let (account, new) = match judged.await {
        Ok(judged) => judged,
        Err(notice) => return Ok(visit.back(&state, paths::SECURITY, notice)),
    };
    let changing = Arc::clone(&state);
    let done = to_its_end(async move { changing.gateway.finish_reset(account, new).await }).await;
    Ok(visit.back(&state, paths::SECURITY, outcome(done, Notice::SealChanged)))
}

pub(super) async fn refuse_gift(
    State(state): Shared,
    headers: HeaderMap,
    form: Posted<GiftForm>,
) -> Result<Response, Away> {
    let (visit, form) = posted(&state, &headers, form)?;
    if form.sure != "1" {
        return Ok(visit.back(&state, paths::GIFTS, Notice::NotConfirmed));
    }
    let account = visit.session.account;
    let changing = Arc::clone(&state);
    let refused =
        to_its_end(async move { changing.gateway.refuse_gift(account, form.order).await }).await;
    Ok(visit.back(&state, paths::GIFTS, outcome(refused, Notice::GiftRefused)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_fits_only_itself() {
        assert!(is_same_token("ab12", "ab12"));
        for other in ["ab13", "ab1", "ab123", "", "AB12"] {
            assert!(!is_same_token(other, "ab12"), "{other}");
        }
    }

    #[test]
    fn a_new_password_is_one_the_game_can_send() {
        for good in ["123456", "a b c d", "şifreğ", &"x".repeat(64)] {
            assert!(is_good_password(good), "{good}");
        }
        for bad in ["", "12345", "line\nbreak", &"x".repeat(65), &"ş".repeat(33)] {
            assert!(!is_good_password(bad), "{bad}");
        }
    }
}

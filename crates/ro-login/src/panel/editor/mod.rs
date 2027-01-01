//! The content editor (Phase 8 Tasks 22a and 22b; K52, K132 Q9; `docs/phase-8/content-editor.md`): a full GM
//! looks a row up, changes its values, sees what the change does and what the rules say, and writes it with a
//! reason; every edit can be taken back. The rules are `ro_content::overrides`', the database and the running
//! game are behind [`EditorGateway`].
//!
//! It has the locks of the account panel beside it, and shares their code: a listener, places and call limits
//! of its own; a request must name its `Host`, a form its `Origin` and its session's token; a cookie no script
//! reads and no other site sends; a policy that allows no script at all; every text from outside escaped. On
//! top of that:
//! - *It listens on the machine itself only* ([`crate::PanelListener`] refuses another address without a
//!   certificate, and the editor is never given one). A GM comes in through an SSH tunnel.
//! - *Full GMs only*, with the game's password and its count of wrong ones. The database is asked again with
//!   every page, and the rank is locked while an edit is written; a changed password ends the session.
//! - *Nothing is written without a look*: the page before shows the changes and has the button.
//!
//! Beside the content, the GMs answer the players' support tickets here ([`tickets`], K301 (3), K308 (6)), and
//! read the kicks of the rules and clear those that were our fault ([`kicks`], G-P8-53), and switch a player's 2FA
//! off after a lost phone ([`two_factor`], K414 (3)), under the same locks: a full GM checked at every request, a
//! form's origin and token.

mod gateway;
mod handlers;
mod kicks;
mod pages;
mod tickets;
mod two_factor;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use axum::Router;
use axum::extract::{Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::Response;
use axum::routing::{get, post};
use rand::CryptoRng;
use ro_db::PasswordHasher;
use tokio::sync::Semaphore;

use super::{CHECKS_AT_ONCE, PanelOrigin, STYLES_PATH, protective_headers, session};
use crate::config::BODY_LIMIT_BYTES;
use crate::state::LoginState;
use crate::webshop::calls::CallLimit;

pub use gateway::{
    EditAction, EditReport, EditorFailure, EditorFuture, EditorGateway, HISTORY_PER_PAGE,
    HistoryFilter,
};

mod paths {
    pub(super) const HOME: &str = "/editor";
    pub(super) const LOGIN: &str = "/editor/login";
    pub(super) const LOGOUT: &str = "/editor/logout";
    pub(super) const ROW: &str = "/editor/row";
    pub(super) const PREVIEW: &str = "/editor/preview";
    pub(super) const COMMIT: &str = "/editor/commit";
    pub(super) const HISTORY: &str = "/editor/history";
    pub(super) const UNDO: &str = "/editor/undo";
    pub(super) const UNDO_SINCE: &str = "/editor/undo-since";
    pub(super) const TICKETS: &str = "/editor/tickets";
    pub(super) const TICKET: &str = "/editor/ticket";
    pub(super) const TICKET_ANSWER: &str = "/editor/ticket/answer";
    pub(super) const TICKET_CLOSE: &str = "/editor/ticket/close";
    pub(super) const KICKS: &str = "/editor/kicks";
    pub(super) const KICKS_CLEAR: &str = "/editor/kicks/clear";
    pub(super) const TWO_FACTOR: &str = "/editor/2fa";
    pub(super) const TWO_FACTOR_OFF: &str = "/editor/2fa/off";
}

/// How long a request may take: a preview loads the whole content, and one that breaks a rule loads it a few
/// times. Guessed.
const EDIT_TIMEOUT: Duration = Duration::from_secs(120);

/// What the editor is built from.
pub struct EditorDeps {
    /// The login API's state: the accounts, the clock, and the count of wrong passwords.
    pub login: LoginState,
    /// The database and the running game.
    pub gateway: Arc<dyn EditorGateway>,
    /// Argon2id with permits of its own.
    pub passwords: PasswordHasher,
    /// The source of cookies and form tokens: a cryptographically secure generator.
    pub rng: Box<dyn CryptoRng + Send>,
    /// The address browsers reach the editor at.
    pub origin: PanelOrigin,
}

/// The editor's shared state.
pub struct EditorState {
    login: LoginState,
    gateway: Arc<dyn EditorGateway>,
    passwords: PasswordHasher,
    checks: Semaphore,
    origin: PanelOrigin,
    rng: Mutex<Box<dyn CryptoRng + Send>>,
    sessions: Mutex<session::Sessions>,
    calls: Arc<CallLimit>,
    /// The support tickets the GMs answer here (K308 (6)); `None`: the pages say they are off.
    tickets: Option<Arc<dyn crate::support::TicketStore>>,
    /// The kicks of the rules and how they are reviewed (G-P8-53); `None`: the page says it is off.
    kicks: Option<(Arc<dyn crate::kicks::KickStore>, crate::kicks::KickReview)>,
    /// The GMs' switch-off of a player's 2FA (K414 (3)); `None`: the page says it is off.
    two_factor: Option<Arc<dyn crate::gm_two_factor::GmTwoFactorDesk>>,
}

impl std::fmt::Debug for EditorState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EditorState")
            .field("origin", &self.origin)
            .finish_non_exhaustive()
    }
}

impl EditorState {
    /// The editor of `deps`.
    pub fn new(deps: EditorDeps) -> Self {
        Self {
            login: deps.login,
            gateway: deps.gateway,
            passwords: deps.passwords,
            checks: Semaphore::new(CHECKS_AT_ONCE),
            origin: deps.origin,
            rng: Mutex::new(deps.rng),
            sessions: Mutex::default(),
            calls: Arc::default(),
            tickets: None,
            kicks: None,
            two_factor: None,
        }
    }

    /// The editor that also serves the GMs' support ticket pages, on `store` (K308 (6)).
    #[must_use]
    pub fn with_tickets(mut self, store: Arc<dyn crate::support::TicketStore>) -> Self {
        self.tickets = Some(store);
        self
    }

    /// The editor that also serves the GMs' list of kicks, on `store`, read as `review` says (G-P8-53).
    #[must_use]
    pub fn with_kicks(
        mut self,
        store: Arc<dyn crate::kicks::KickStore>,
        review: crate::kicks::KickReview,
    ) -> Self {
        self.kicks = Some((store, review));
        self
    }

    /// The editor that also serves the GMs' switch-off of a player's 2FA, on `desk` (K414 (3)).
    #[must_use]
    pub fn with_two_factor(mut self, desk: Arc<dyn crate::gm_two_factor::GmTwoFactorDesk>) -> Self {
        self.two_factor = Some(desk);
        self
    }

    pub(crate) fn clock(&self) -> &Arc<dyn ro_util::Clock> {
        &self.login.inner().clock
    }

    fn sessions(&self) -> MutexGuard<'_, session::Sessions> {
        self.sessions.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn draw(&self) -> String {
        super::draw(&self.rng)
    }
}

/// The editor's router; the layers are the panel's, but for the time a request has.
pub fn router(state: Arc<EditorState>) -> Router {
    let is_https = state.origin.is_https();
    Router::new()
        .route("/", get(handlers::to_home))
        .route(STYLES_PATH, get(super::handlers::styles))
        .route(paths::HOME, get(handlers::home))
        .route(
            paths::LOGIN,
            get(handlers::login_page).post(handlers::login),
        )
        .route(paths::LOGOUT, post(handlers::logout))
        .route(paths::ROW, get(handlers::row))
        .route(paths::PREVIEW, post(handlers::preview))
        .route(paths::COMMIT, post(handlers::commit))
        .route(paths::HISTORY, get(handlers::history))
        .route(paths::UNDO, post(handlers::undo_one))
        .route(paths::UNDO_SINCE, post(handlers::undo_since))
        .route(paths::TICKETS, get(tickets::list))
        .route(paths::TICKET, get(tickets::show))
        .route(paths::TICKET_ANSWER, post(tickets::answer))
        .route(paths::TICKET_CLOSE, post(tickets::close))
        .route(paths::KICKS, get(kicks::list))
        .route(paths::KICKS_CLEAR, post(kicks::clear))
        .route(paths::TWO_FACTOR, get(two_factor::show))
        .route(paths::TWO_FACTOR_OFF, post(two_factor::switch_off))
        .fallback(handlers::not_found)
        .method_not_allowed_fallback(handlers::not_found)
        .layer(axum::extract::DefaultBodyLimit::max(BODY_LIMIT_BYTES))
        .layer(axum::middleware::from_fn_with_state(
            Arc::clone(&state),
            own_address_only,
        ))
        .layer(axum::middleware::from_fn(request_timeout))
        .layer(axum::middleware::from_fn(
            move |request: Request, next: Next| protective_headers(is_https, request, next),
        ))
        .with_state(state)
}

async fn own_address_only(
    State(state): State<Arc<EditorState>>,
    request: Request,
    next: Next,
) -> Response {
    match super::handlers::foreign(&state.origin, request.method(), request.headers()) {
        Some(refusal) => refusal,
        None => next.run(request).await,
    }
}

async fn request_timeout(request: Request, next: Next) -> Response {
    match tokio::time::timeout(EDIT_TIMEOUT, next.run(request)).await {
        Ok(response) => response,
        Err(_) => {
            tracing::warn!("editor request not complete in time, connection closed");
            let mut response = pages::plain(
                "That took too long. Look at the history before you try again: it may have been written.",
            );
            *response.status_mut() = StatusCode::REQUEST_TIMEOUT;
            response
                .headers_mut()
                .insert(header::CONNECTION, HeaderValue::from_static("close"));
            response
        }
    }
}

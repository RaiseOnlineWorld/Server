//! The account web panel (Phase 8 Task 12; K193 (2), K203, K223 (2), K233 (3);
//! `docs/phase-8/web-panel.md`): the owner of an account sees its Rise Cash, characters, premiums,
//! orders, waiting gifts and logins, and changes its two passwords and its two-factor authentication of
//! the item lock ([`two_factor`], K412 (2)). It moves no item, and money only back to the giver of a
//! refused gift.
//!
//! **It is a public page.** What holds it:
//! - *Its own places:* a listener, connection places, password checks and call limits apart from the
//!   login's and the shop's ([`crate::PanelListener`], [`PanelDeps::passwords`]); the count of wrong
//!   passwords is the login's own ([`crate::throttle`]), so nobody gets a second set of attempts.
//! - *Sessions* ([`session`]): a random cookie no script reads and no other site sends; every one of
//!   an account ends with its password.
//! - *Forged requests:* a form must name this origin in `Origin` ([`PanelOrigin`]) and carry its
//!   session's token; a request for another `Host` is refused, so no foreign name can point here.
//! - *Nothing is told about accounts:* one text and one Argon2 run for an unknown name, a wrong
//!   password and a closed account.
//! - *No script at all:* the content policy allows the panel's one style file and forms to itself.
//!   Every text from outside is escaped ([`pages`]).
//!
//! No password, cookie or token ever reaches a log line (R-SEC-1).

mod auth;
pub mod editor;
pub mod email;
mod gateway;
mod handlers;
mod lang;
pub mod mail;
mod notice;
mod origin;
mod pages;
pub mod recovery;
pub mod register;
pub mod session;
pub mod smtp;
mod transfer;
mod two_factor;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use axum::Router;
use axum::extract::Request;
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::Response;
use axum::routing::{get, post};
use rand::CryptoRng;
use ro_db::PasswordHasher;
use ro_db::totp::TotpKey;
use tokio::sync::Semaphore;

use crate::config::{BODY_LIMIT_BYTES, REQUEST_TIMEOUT};
use crate::state::LoginState;
use crate::webshop::calls::CallLimit;

pub use gateway::{OrderPage, PanelFailure, PanelFuture, PanelGateway, Registration};
pub use mail::{FileMail, LogOnlyMail, Mail, MailError, MailFuture, MailSender};
pub use origin::PanelOrigin;
pub use smtp::{SmtpMail, SmtpSettings, SmtpSetupError, SmtpTls};

/// The panel's routes.
pub(crate) mod paths {
    pub(crate) const LOGIN: &str = "/panel/login";
    pub(crate) const LOGOUT: &str = "/panel/logout";
    pub(crate) const LANGUAGE: &str = "/panel/language";
    pub(crate) const OVERVIEW: &str = "/panel/overview";
    pub(crate) const ORDERS: &str = "/panel/orders";
    pub(crate) const GIFTS: &str = "/panel/gifts";
    pub(crate) const GIFT_REFUSE: &str = "/panel/gifts/refuse";
    pub(crate) const SECURITY: &str = "/panel/security";
    pub(crate) const PASSWORD: &str = "/panel/password";
    pub(crate) const SEAL_PASSWORD: &str = "/panel/seal-password";
    pub(crate) const RESET_REQUEST: &str = "/panel/seal-reset/request";
    pub(crate) const RESET_STOP: &str = "/panel/seal-reset/stop";
    pub(crate) const RESET_FINISH: &str = "/panel/seal-reset/finish";
    pub(crate) const HISTORY: &str = "/panel/history";
    pub(crate) const TRANSFER: &str = "/panel/transfer";
    pub(crate) const TRANSFER_GIVE: &str = "/panel/transfer/give";
    pub(crate) const TRANSFER_BACK: &str = "/panel/transfer/take-back";
    pub(crate) const TRANSFER_TAKE: &str = "/panel/transfer/take";
    pub(crate) const REGISTER: &str = "/panel/register";
    pub(crate) const FORGOT: &str = "/panel/forgot";
    pub(crate) const RESET: &str = "/panel/reset";
    pub(crate) const EMAIL_ADD: &str = "/panel/email/add";
    pub(crate) const EMAIL_CONFIRM: &str = "/panel/email/confirm";
    pub(crate) const TWO_FACTOR_SETUP: &str = "/panel/2fa/setup";
    pub(crate) const TWO_FACTOR_VERIFY: &str = "/panel/2fa/verify";
    pub(crate) const TWO_FACTOR_OFF: &str = "/panel/2fa/off";
}

/// The panel's one style file.
const STYLES_PATH: &str = "/panel.css";

/// The shortest new account password: the client's own text at the registration (`account.md`).
pub const MIN_PASSWORD_CHARS: usize = 6;
/// The longest new account password: what the game's login carries (catalog `LoginRequest.password`).
pub const MAX_PASSWORD_BYTES: usize = 64;

/// Password checks of the panel that may run or wait at once; one more is told to try again
/// (guessed).
pub const CHECKS_AT_ONCE: usize = 32;

/// Random bytes of a session cookie and of a form token.
const TOKEN_BYTES: usize = 32;

/// What the panel is built from.
pub struct PanelDeps {
    /// The login API's state: the accounts, the clock, and the count of wrong passwords it shares.
    pub login: LoginState,
    /// The database, World and the game.
    pub gateway: Arc<dyn PanelGateway>,
    /// Argon2id with permits of its own: a crowd here never takes the login's.
    pub passwords: PasswordHasher,
    /// The source of cookies and form tokens: a cryptographically secure generator.
    pub rng: Box<dyn CryptoRng + Send>,
    /// The address browsers reach the panel at.
    pub origin: PanelOrigin,
    /// Whether the registration page makes accounts (K300 (4)).
    pub registration: bool,
    /// What sends the reset links of forgotten passwords (K308 (7)) and the confirmation links of new
    /// e-mail addresses (K309 (4)).
    pub mail: Arc<dyn MailSender>,
    /// The key the 2FA secrets are sealed under (`RO_TOTP_KEY`, K412 (2)); `None`: 2FA is not offered.
    pub totp: Option<TotpKey>,
}

/// The panel's shared state.
pub struct PanelState {
    login: LoginState,
    gateway: Arc<dyn PanelGateway>,
    passwords: PasswordHasher,
    checks: Semaphore,
    origin: PanelOrigin,
    rng: Mutex<Box<dyn CryptoRng + Send>>,
    sessions: Mutex<session::Sessions>,
    calls: Arc<CallLimit>,
    /// The wrong transfer codes of the last hour.
    codes: Mutex<transfer::WrongCodes>,
    registration: bool,
    mail: Arc<dyn MailSender>,
    /// The mailed reset links and their limits.
    recovery: Mutex<recovery::Recovery>,
    /// The mailed links that confirm a new e-mail address (K309 (4)).
    emails: Mutex<email::Confirmations>,
    /// The key of the 2FA secrets (K412 (2)).
    totp: Option<TotpKey>,
    /// The wrong codes of pending 2FA secrets of the last hour.
    totp_codes: Mutex<transfer::WrongCodes>,
    /// The panel session that started each account's pending 2FA setup (r2-gm-auth-2).
    totp_setups: Mutex<two_factor::Setups>,
}

impl std::fmt::Debug for PanelState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PanelState")
            .field("origin", &self.origin)
            .field("registration", &self.registration)
            .field("totp", &self.totp.is_some())
            .finish_non_exhaustive()
    }
}

impl PanelState {
    /// The panel of `deps`.
    pub fn new(deps: PanelDeps) -> Self {
        let recovery = {
            let inner = deps.login.inner();
            recovery::Recovery::new(inner.throttle.sources(), inner.clock.now())
        };
        Self {
            login: deps.login,
            gateway: deps.gateway,
            passwords: deps.passwords,
            checks: Semaphore::new(CHECKS_AT_ONCE),
            origin: deps.origin,
            rng: Mutex::new(deps.rng),
            sessions: Mutex::default(),
            calls: Arc::default(),
            codes: Mutex::default(),
            registration: deps.registration,
            mail: deps.mail,
            recovery: Mutex::new(recovery),
            emails: Mutex::default(),
            totp: deps.totp,
            totp_codes: Mutex::default(),
            totp_setups: Mutex::default(),
        }
    }

    pub(crate) fn clock(&self) -> &Arc<dyn ro_util::Clock> {
        &self.login.inner().clock
    }

    fn sessions(&self) -> MutexGuard<'_, session::Sessions> {
        self.sessions.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn recovery(&self) -> MutexGuard<'_, recovery::Recovery> {
        self.recovery.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn emails(&self) -> MutexGuard<'_, email::Confirmations> {
        self.emails.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A random text of [`TOKEN_BYTES`] bytes.
    fn draw(&self) -> String {
        draw(&self.rng)
    }
}

fn draw(rng: &Mutex<Box<dyn CryptoRng + Send>>) -> String {
    let mut bytes = [0_u8; TOKEN_BYTES];
    rng.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .fill_bytes(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The panel's router. A body over the login's limit is refused, and a request not answered within
/// the login's request timeout ends with its connection. Every answer carries [`protective_headers`].
pub fn router(state: Arc<PanelState>) -> Router {
    let is_https = state.origin.is_https();
    Router::new()
        .route("/", get(handlers::home))
        .route(STYLES_PATH, get(handlers::styles))
        .route(
            paths::LOGIN,
            get(handlers::login_page).post(handlers::login),
        )
        .route(paths::LOGOUT, post(handlers::logout))
        .route(
            &format!("{}/{{code}}", paths::LANGUAGE),
            get(handlers::language),
        )
        .route(paths::OVERVIEW, get(handlers::overview))
        .route(paths::ORDERS, get(handlers::orders))
        .route(paths::GIFTS, get(handlers::gifts))
        .route(paths::GIFT_REFUSE, post(handlers::refuse_gift))
        .route(paths::SECURITY, get(handlers::security))
        .route(paths::PASSWORD, post(handlers::password))
        .route(paths::SEAL_PASSWORD, post(handlers::seal_password))
        .route(paths::RESET_REQUEST, post(handlers::request_reset))
        .route(paths::RESET_STOP, post(handlers::stop_reset))
        .route(paths::RESET_FINISH, post(handlers::finish_reset))
        .route(paths::HISTORY, get(handlers::history))
        .route(paths::TRANSFER, get(transfer::show))
        .route(paths::TRANSFER_GIVE, post(transfer::give))
        .route(paths::TRANSFER_BACK, post(transfer::take_back))
        .route(paths::TRANSFER_TAKE, post(transfer::take))
        .route(
            paths::REGISTER,
            get(register::register_page).post(register::register),
        )
        .route(
            paths::FORGOT,
            get(recovery::forgot_page_get).post(recovery::forgot),
        )
        .route(
            paths::RESET,
            get(recovery::reset_page).post(recovery::reset),
        )
        .route(paths::EMAIL_ADD, post(email::add))
        .route(
            paths::EMAIL_CONFIRM,
            get(email::confirm_page).post(email::confirm),
        )
        .route(paths::TWO_FACTOR_SETUP, post(two_factor::start))
        .route(paths::TWO_FACTOR_VERIFY, post(two_factor::verify))
        .route(paths::TWO_FACTOR_OFF, post(two_factor::switch_off))
        .fallback(handlers::not_found)
        .method_not_allowed_fallback(handlers::not_found)
        .layer(axum::extract::DefaultBodyLimit::max(BODY_LIMIT_BYTES))
        // Outside the handlers: a request that names another host or origin reaches none of them.
        .layer(axum::middleware::from_fn_with_state(
            Arc::clone(&state),
            handlers::own_address_only,
        ))
        .layer(axum::middleware::from_fn(request_timeout))
        .layer(axum::middleware::from_fn(
            move |request: Request, next: Next| protective_headers(is_https, request, next),
        ))
        .with_state(state)
}

/// Bounds the whole request, its body included.
async fn request_timeout(request: Request, next: Next) -> Response {
    let lang = lang::Lang::of_request(request.headers());
    match tokio::time::timeout(REQUEST_TIMEOUT, next.run(request)).await {
        Ok(response) => response,
        Err(_) => {
            tracing::info!("panel request not complete in time, connection closed");
            let mut response = pages::plain(
                lang,
                lang.of(
                    "That took too long. Look at the history before you try again.",
                    "İşlem çok uzun sürdü. Tekrar denemeden önce geçmişe bak.",
                ),
            );
            *response.status_mut() = StatusCode::REQUEST_TIMEOUT;
            response
                .headers_mut()
                .insert(header::CONNECTION, HeaderValue::from_static("close"));
            response
        }
    }
}

/// What a browser may do with an answer of the panel: load its style file and send forms to it, nothing
/// else; no page frames it, no cache keeps it, and other sites learn nothing of its address.
const CONTENT_POLICY: &str = "default-src 'none'; style-src 'self'; form-action 'self'; \
                              frame-ancestors 'none'; base-uri 'none'";

async fn protective_headers(is_https: bool, request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    protect(&mut response, is_https);
    response
}

fn protect(response: &mut Response, is_https: bool) {
    let headers = response.headers_mut();
    headers
        .entry(header::CACHE_CONTROL)
        .or_insert(HeaderValue::from_static("no-store"));
    let fixed = [
        (header::CONTENT_SECURITY_POLICY, CONTENT_POLICY),
        // Not `no-referrer`: with it browsers send `Origin: null` for the panel's own forms.
        (header::REFERRER_POLICY, "same-origin"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::X_FRAME_OPTIONS, "DENY"),
        (
            header::HeaderName::from_static("cross-origin-opener-policy"),
            "same-origin",
        ),
        (
            header::HeaderName::from_static("cross-origin-resource-policy"),
            "same-origin",
        ),
    ];
    for (name, value) in fixed {
        headers.insert(name, HeaderValue::from_static(value));
    }
    if is_https {
        headers.insert(
            header::STRICT_TRANSPORT_SECURITY,
            HeaderValue::from_static("max-age=31536000"),
        );
    }
}

/// The answer to a connection the panel has no place for: nothing was asked.
pub(crate) fn busy(request: &Request) -> Response {
    let lang = lang::Lang::of_request(request.headers());
    let mut response = pages::plain(
        lang,
        lang.of(
            "The page is busy. Nothing was changed. Try again in a moment.",
            "Sayfa çok yoğun. Hiçbir şey değiştirilmedi. Birazdan tekrar dene.",
        ),
    );
    *response.status_mut() = StatusCode::SERVICE_UNAVAILABLE;
    protect(&mut response, false);
    response
        .headers_mut()
        .insert(header::CONNECTION, HeaderValue::from_static("close"));
    response
}

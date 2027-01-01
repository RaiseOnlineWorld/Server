//! `POST /login`: checks the pre-login ticket, then the name and password; an unknown name creates
//! the account when `auto_register` is on (K21); opens the login session with World and answers
//! with the official 12 keys (catalog `LoginResponse`, K94 P2). The session token carries the
//! official 13 claims (catalog `SessionTokenClaims`, K123).
//!
//! The password is moved into the hashing job and never logged (R-SEC-1); log lines carry the
//! account id and the reason, never the name, the password, the ticket or a token.
//!
//! **Limits** ([`crate::throttle`], Phase 8 Task 3). A name that failed too often from an address waits
//! there, and only there; an address has a share of the logins that run at once. A name without an
//! account costs the same Argon2 run as a wrong password, so the time of the answer does not tell which
//! names exist.
//!
//! A GM logs in only from the allowed networks ([`crate::gm_networks`]); elsewhere the right password is
//! answered like a wrong one.
//!
//! A password that the account web panel changes while a login checks the old one ends that login too
//! ([`crate::password_changes`]).
//!
//! **2FA** (K414 (4), [`crate::two_factor`]): for an account with 2FA on the answer has `redirect: "security"`, and
//! World only holds the session until `/security` took the current code (r2-gm-auth-1): it names nobody at any door
//! and replaces no session of the account before that. The token and the session key are the ones the client keeps.

use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use axum::Extension;
use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{ConnectInfo, State};
use axum::response::{IntoResponse, Response};
use ro_db::{AccountRow, CreateAccountError, PasswordError, valid_login_name};
use ro_protocol::facts;
use ro_protocol::http::{Endpoint, HttpBody, LoginRequest, LoginResponse};

use super::pre_login::ticket_address;
use super::{request_body, success};
use crate::config::{AUTO_REGISTER_DEFAULT, AUTO_REGISTER_SETTING};
use crate::error::Refusal;
use crate::gateway::GatewayError;
use crate::gm_networks::{self, Door};
use crate::jwt::{PreLoginTicketClaims, SessionTokenClaims};
use crate::places::count_refused;
use crate::state::{Inner, LoginState};
use crate::throttle::{Attempt, SLOWED_ANSWER, Throttled};
use crate::two_factor::GateFull;

/// `game.account.status` of an account that may log in (`account_status_check`: `active` or
/// `closed`).
const ACTIVE_STATUS: &str = "active";

/// The time from the read request to its answer.
const DURATION_SECONDS: &str = "ro_login_duration_seconds";
/// Refused logins, by reason.
const REFUSED_TOTAL: &str = "ro_login_refused_total";
/// Answers held back because their name is tried from many addresses.
const SLOWED_TOTAL: &str = "ro_login_slowed_total";

pub(crate) async fn handle(
    State(state): State<LoginState>,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    body: Result<Bytes, BytesRejection>,
) -> Response {
    let request = match request_body(state.inner(), Endpoint::Login, body) {
        Ok(Some(HttpBody::LoginRequest(request))) => request,
        Ok(_) => return Refusal::BAD_REQUEST.into_response(),
        Err(refusal) => return refusal.into_response(),
    };
    let Some(Extension(ConnectInfo(peer))) = peer else {
        tracing::error!("login request without the peer address");
        return Refusal::SERVER_ERROR.into_response();
    };
    let inner = state.inner();
    let started = inner.clock.now();
    let answer = login(inner, request, peer).await;
    metrics::histogram!(DURATION_SECONDS).record(
        inner
            .clock
            .now()
            .saturating_duration_since(started)
            .as_secs_f64(),
    );
    match answer {
        Ok(response) => success(&response),
        Err(refusal) => refusal.into_response(),
    }
}

/// `refusal` for `reason`, counted in `ro_login_refused_total{reason}`.
fn refused(reason: &'static str, refusal: Refusal) -> Refusal {
    metrics::counter!(REFUSED_TOTAL, "reason" => reason).increment(1);
    refusal
}

/// Logs a refusal that a stranger can repeat at will, once a minute for each reason
/// ([`Inner::refusal_line`]).
fn log_repeated(inner: &Inner, reason: &'static str) {
    if let Some(repeats) = inner.refusal_line(reason) {
        tracing::info!(reason, repeats, "login refused");
    }
}

/// The refusal of a login whose hash could not run.
fn hash_failed(inner: &Inner, error: PasswordError) -> Refusal {
    if error == PasswordError::Busy {
        if let Some(repeats) = inner.refusal_line("hash_queue_full") {
            tracing::warn!(reason = "hash_queue_full", repeats, "login refused");
        }
        return refused("hash_queue_full", Refusal::SERVER_ERROR);
    }
    tracing::error!(%error, "password hashing failed");
    refused("server_error", Refusal::SERVER_ERROR)
}

async fn login(
    inner: &Inner,
    request: LoginRequest,
    peer: SocketAddr,
) -> Result<LoginResponse, Refusal> {
    check_ticket(inner, &request)?;
    if !valid_login_name(&request.user_name) {
        log_repeated(inner, "invalid_name");
        return Err(refused("invalid_name", Refusal::CREDENTIALS));
    }
    let attempt = inner
        .throttle
        .begin(&request.user_name, peer.ip(), inner.clock.now())
        .map_err(|throttled| {
            let reason = throttled.as_str();
            log_repeated(inner, reason);
            count_refused(match throttled {
                Throttled::NameWaits => "failed_logins_of_name",
                Throttled::SourceWaits => "failed_logins",
                Throttled::AtOnce => "running_logins",
                Throttled::SlowedName => "slowed_name",
            });
            refused(reason, throttled.refusal())
        })?;
    let started = inner.clock.now();
    let found = authenticate(
        inner,
        &attempt,
        &request.user_name,
        request.password,
        peer.ip(),
    )
    .await;
    // Right or wrong: the wait must not tell which it was.
    if attempt.is_slowed(inner.clock.now()) {
        metrics::counter!(SLOWED_TOTAL).increment(1);
        tokio::time::sleep(SLOWED_ANSWER).await;
    }
    let account = found?;
    if account.status != ACTIVE_STATUS {
        tracing::info!(
            account_id = account.id.0,
            reason = "closed",
            "login refused"
        );
        return Err(refused("closed", Refusal::CREDENTIALS));
    }
    let now = jiff::Timestamp::from_millisecond(inner.clock.unix_millis())
        .unwrap_or(jiff::Timestamp::UNIX_EPOCH);
    // Only who knows the password learns of it, as of a ban.
    if account.is_login_paused(now) {
        tracing::info!(
            account_id = account.id.0,
            reason = "clan_nation_change",
            "login refused"
        );
        return Err(refused("login_paused", Refusal::LOGIN_PAUSED));
    }
    let user_id = i32::try_from(account.id.0).map_err(|_| {
        tracing::error!(
            account_id = account.id.0,
            "account id out of the wire range"
        );
        Refusal::SERVER_ERROR
    })?;
    if let Err(error) = inner.accounts.touch_login(account.id, now).await {
        tracing::error!(account_id = account.id.0, %error, "last login time not stored");
        return Err(Refusal::SERVER_ERROR);
    }
    // K414 (4): an account with 2FA on gets a session World holds until `/security` took its code.
    let awaits_code = asks_code(inner, &account).await?;
    let opened = if awaits_code {
        inner.gateway.hold_session_from(&account, peer.ip()).await
    } else {
        inner.gateway.open_session_from(&account, peer.ip()).await
    };
    let session = opened.map_err(|error| match error {
        // Only who knows the password learns of it.
        GatewayError::Punished => {
            tracing::info!(
                account_id = account.id.0,
                reason = "banned",
                "login refused"
            );
            Refusal::PUNISHED
        }
        error => {
            if let Some(repeats) = inner.refusal_line("session_not_opened") {
                tracing::error!(account_id = account.id.0, %error, repeats, "session not opened");
            }
            match error {
                GatewayError::Unavailable => Refusal::SERVER_ERROR,
                _ => Refusal::CREDENTIALS,
            }
        }
    })?;
    if inner.password_changes.since(account.id, started) {
        // The panel ended the account's sessions before this one was there.
        if let Err(error) = inner.gateway.logout(&session).await {
            tracing::error!(account_id = account.id.0, %error, "session of an old password not ended");
        }
        tracing::info!(
            account_id = account.id.0,
            reason = "password_changed",
            "login refused"
        );
        return Err(refused("password_changed", Refusal::CREDENTIALS));
    }
    if awaits_code {
        wait_for_code(inner, &account, &session).await?;
    }
    // The account's history: the login with its shortened address (K300 (3)).
    inner.gateway.logged_in(account.id, peer.ip()).await;
    let iat = inner.now_s();
    let ttl = i64::try_from(inner.session_ttl_s).unwrap_or(i64::MAX);
    let mobile_login = i32::try_from(facts::HTTP_TOKEN_MOBILE_LOGIN).map_err(|_| {
        tracing::error!("http.token.mobile_login is out of the i32 range");
        Refusal::SERVER_ERROR
    })?;
    let claims = SessionTokenClaims {
        user_id,
        username: account.login_name.clone(),
        // NULL = no address (K123): an empty claim
        email: account.email.clone().unwrap_or_default(),
        ip: ticket_address(peer, inner.lan_public_ip),
        security: facts::HTTP_TOKEN_SECURITY.to_owned(),
        motherboard: request.motherboard.clone(),
        is_login: facts::HTTP_TOKEN_IS_LOGIN,
        mobile_login,
        session_key: session.as_str().to_owned(),
        sub: account.sub.clone(),
        preferred_username: account.login_name.clone(),
        exp: iat.saturating_add(ttl),
        iat,
    };
    let token = inner.keys.sign(&claims).map_err(|error| {
        tracing::error!(%error, "session token could not be signed");
        Refusal::SERVER_ERROR
    })?;
    let last_version = i32::try_from(facts::HTTP_LOGIN_LAST_VERSION).map_err(|_| {
        tracing::error!("http.login.last_version is out of the i32 range");
        Refusal::SERVER_ERROR
    })?;
    let nation = i32::try_from(facts::HTTP_LOGIN_NATION).map_err(|_| {
        tracing::error!("http.login.nation is out of the i32 range");
        Refusal::SERVER_ERROR
    })?;
    let (token2, token3) = inner.token_pair();
    let (redirect, message) = if awaits_code {
        tracing::info!(
            account_id = account.id.0,
            "login accepted, waits for its 2fa code"
        );
        (
            facts::HTTP_LOGIN_REDIRECT_SECURITY,
            facts::HTTP_LOGIN_MESSAGE_SECURITY,
        )
    } else {
        tracing::info!(account_id = account.id.0, %session, "login accepted");
        (facts::HTTP_LOGIN_REDIRECT, facts::HTTP_LOGIN_MESSAGE)
    };
    Ok(LoginResponse {
        outcome: facts::HTTP_OUTCOME_SUCCESS.to_owned(),
        redirect: redirect.to_owned(),
        message: message.to_owned(),
        token,
        token2,
        token3,
        session_key: session.as_str().to_owned(),
        user_id,
        nation,
        account_name: account.login_name,
        client_address: client_address(peer),
        last_version,
    })
}

/// Whether the login of `account` asks the 2FA code (K414 (4)). A state that cannot be read refuses the login
/// before any session is there: never a login without its code.
async fn asks_code(inner: &Inner, account: &AccountRow) -> Result<bool, Refusal> {
    let Some(desk) = inner.two_factor.desk() else {
        return Ok(false);
    };
    match desk.is_on(account.id).await {
        Some(on) => Ok(on),
        None => {
            tracing::error!(
                account_id = account.id.0,
                "2fa state of the account not read, login refused"
            );
            Err(refused("server_error", Refusal::SERVER_ERROR))
        }
    }
}

/// The login of `account`, whose `session` World holds, waits for its code at the gate. Its account's earlier
/// waiting logins end first ([`end_earlier`]); no room to wait ends the held session and refuses the login, under
/// the bound that refused it.
async fn wait_for_code(
    inner: &Inner,
    account: &AccountRow,
    session: &ro_util::credential::SessionKey,
) -> Result<(), Refusal> {
    end_earlier(inner, account.id, session).await;
    let ttl = Duration::from_secs(inner.session_ttl_s);
    let now = inner.clock.now();
    let reason = match inner
        .two_factor
        .close(session.as_str(), account.id, now, ttl)
    {
        Ok(()) => return Ok(()),
        Err(GateFull::Everyone) => "two_factor_full",
        Err(GateFull::Account) => "two_factor_account_full",
    };
    log_repeated(inner, reason);
    if let Err(error) = inner.gateway.logout(session).await {
        tracing::error!(account_id = account.id.0, %error, "session of a refused 2fa login not ended");
    }
    Err(refused(reason, Refusal::LOGIN_WAIT))
}

/// Ends the logins of `account` other than `session` that still wait for their code (auth-web-1, K423 (1)): the
/// newest login of an account wins, as World keeps one session per account, so the earlier ones do not hold the account's places
/// at the gate until their tokens expire. A login is forgotten at the gate only once World ended its held session; one
/// World could not end stays closed and keeps its place (fail closed). Ending one opens nothing: World only held it.
async fn end_earlier(
    inner: &Inner,
    account: ro_util::AccountId,
    session: &ro_util::credential::SessionKey,
) {
    for other in inner.two_factor.others_of(account, session.as_str()) {
        let other = ro_util::credential::SessionKey::new(other);
        match inner.gateway.logout(&other).await {
            Ok(()) => inner.two_factor.open(other.as_str()),
            Err(error) => {
                tracing::warn!(account_id = account.0, %error, "earlier 2fa login of the account not ended");
            }
        }
    }
}

/// The `ip` key: the peer's address and port as the server saw them (K94 P2); an IPv4 peer on a
/// dual-stack socket is written as IPv4.
fn client_address(peer: SocketAddr) -> String {
    SocketAddr::new(peer.ip().to_canonical(), peer.port()).to_string()
}

/// The ticket must be one this process issued at `/pre-login` for the same name, still valid.
fn check_ticket(inner: &Inner, request: &LoginRequest) -> Result<(), Refusal> {
    let claims: PreLoginTicketClaims =
        inner
            .keys
            .verify(&request.ticket, inner.now_s())
            .map_err(|error| {
                if let Some(repeats) = inner.refusal_line("ticket") {
                    tracing::info!(%error, reason = "ticket", repeats, "login refused");
                }
                refused("ticket", Refusal::TICKET_INVALID)
            })?;
    if claims.username.eq_ignore_ascii_case(&request.user_name) {
        Ok(())
    } else {
        log_repeated(inner, "ticket_name");
        Err(refused("ticket_name", Refusal::TICKET_INVALID))
    }
}

/// The account of `name` if `password` is its password; an unknown name is created with it when
/// auto-register is on (K21).
async fn authenticate(
    inner: &Inner,
    attempt: &Attempt,
    name: &str,
    password: String,
    peer: IpAddr,
) -> Result<AccountRow, Refusal> {
    let found = inner.accounts.find_by_login(name).await.map_err(|error| {
        // Everybody who waits tries again and again while the database is away.
        if let Some(repeats) = inner.refusal_line("account_lookup") {
            tracing::error!(%error, repeats, "account lookup failed");
        }
        refused("server_error", Refusal::SERVER_ERROR)
    })?;
    match found {
        Some(account) => verify(inner, attempt, account, &password, peer).await,
        None => register(inner, attempt, name, password, peer).await,
    }
}

async fn verify(
    inner: &Inner,
    attempt: &Attempt,
    account: AccountRow,
    password: &str,
    peer: IpAddr,
) -> Result<AccountRow, Refusal> {
    match inner
        .passwords
        .verify(password, &account.password_hash)
        .await
    {
        // A closed account is refused later, whatever its rights.
        Ok(true)
            if account.status == ACTIVE_STATUS
                && !gm_networks::admits(inner, &account, peer, Door::Game) =>
        {
            attempt.failed(inner.clock.now());
            Err(refused("password", Refusal::CREDENTIALS))
        }
        Ok(true) => {
            attempt.succeeded(inner.clock.now());
            Ok(account)
        }
        Ok(false) => {
            attempt.failed(inner.clock.now());
            tracing::info!(
                account_id = account.id.0,
                reason = "password",
                "login refused"
            );
            Err(refused("password", Refusal::CREDENTIALS))
        }
        Err(PasswordError::Busy) => Err(hash_failed(inner, PasswordError::Busy)),
        Err(error) => {
            tracing::error!(account_id = account.id.0, %error, "password check failed");
            Err(refused("server_error", Refusal::SERVER_ERROR))
        }
    }
}

/// `auto_register`; a missing or unreadable setting falls back to [`AUTO_REGISTER_DEFAULT`] and is
/// logged (inspiration: HDKO `core/db/ConfigValue.h`, "failure is always the caller's default").
async fn auto_register(inner: &Inner) -> bool {
    match inner.settings.get_bool(AUTO_REGISTER_SETTING).await {
        Ok(Some(on)) => on,
        Ok(None) => {
            tracing::warn!(
                setting = AUTO_REGISTER_SETTING,
                default = AUTO_REGISTER_DEFAULT,
                "setting missing, default used"
            );
            AUTO_REGISTER_DEFAULT
        }
        Err(error) => {
            tracing::warn!(
                setting = AUTO_REGISTER_SETTING,
                default = AUTO_REGISTER_DEFAULT,
                %error,
                "setting unreadable, default used"
            );
            AUTO_REGISTER_DEFAULT
        }
    }
}

async fn register(
    inner: &Inner,
    attempt: &Attempt,
    name: &str,
    password: String,
    peer: IpAddr,
) -> Result<AccountRow, Refusal> {
    let refusal = if !auto_register(inner).await {
        Some("unknown_name")
    } else if password.is_empty() {
        Some("empty_password")
    } else {
        None
    };
    if let Some(reason) = refusal {
        // The work of a wrong password.
        inner
            .passwords
            .spend(&password)
            .await
            .map_err(|error| hash_failed(inner, error))?;
        attempt.failed(inner.clock.now());
        tracing::info!(reason, "login refused");
        return Err(refused(reason, Refusal::CREDENTIALS));
    }
    if !attempt.may_auto_register(inner.clock.now()) {
        log_repeated(inner, "new_accounts");
        count_refused("new_accounts");
        return Err(refused("new_accounts", Refusal::LOGIN_WAIT));
    }
    let hash = inner
        .passwords
        .hash(&password)
        .await
        .map_err(|error| hash_failed(inner, error))?;
    match inner.accounts.create(name, &hash).await {
        Ok(account) => {
            attempt.succeeded(inner.clock.now());
            tracing::info!(
                account_id = account.id.0,
                "account created by auto-register"
            );
            Ok(account)
        }
        // Another login created the name in the meantime: check the password against it.
        Err(CreateAccountError::NameTaken) => match inner.accounts.find_by_login(name).await {
            Ok(Some(account)) => verify(inner, attempt, account, &password, peer).await,
            Ok(None) => Err(Refusal::CREDENTIALS),
            Err(error) => {
                tracing::error!(%error, "account lookup failed");
                Err(Refusal::SERVER_ERROR)
            }
        },
        Err(CreateAccountError::InvalidLogin) => {
            tracing::info!(reason = "invalid_name", "login refused");
            Err(Refusal::CREDENTIALS)
        }
        Err(CreateAccountError::Db(error)) => {
            tracing::error!(%error, "account creation failed");
            Err(Refusal::SERVER_ERROR)
        }
    }
}

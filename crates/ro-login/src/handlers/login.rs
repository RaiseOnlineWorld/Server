//! `POST /login`: checks the pre-login ticket, then the name and password; an unknown name creates
//! the account when `auto_register` is on (K21); opens the login session with World and answers
//! with the official 12 keys (catalog `LoginResponse`, K94 P2). The session token carries the
//! official 13 claims (catalog `SessionTokenClaims`, K123).
//!
//! The password is moved into the hashing job and never logged (R-SEC-1); log lines carry the
//! account id and the reason, never the name, the password, the ticket or a token.

use std::net::SocketAddr;

use axum::Extension;
use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{ConnectInfo, State};
use axum::response::{IntoResponse, Response};
use ro_db::{AccountRow, CreateAccountError, valid_login_name};
use ro_protocol::facts;
use ro_protocol::http::{Endpoint, HttpBody, LoginRequest, LoginResponse};

use super::pre_login::ticket_address;
use super::{request_body, success};
use crate::config::{AUTO_REGISTER_DEFAULT, AUTO_REGISTER_SETTING};
use crate::error::Refusal;
use crate::gateway::GatewayError;
use crate::jwt::{PreLoginTicketClaims, SessionTokenClaims};
use crate::state::{Inner, LoginState};

/// `game.account.status` of an account that may log in (`account_status_check`: `active` or
/// `closed`).
const ACTIVE_STATUS: &str = "active";

pub(crate) async fn handle(
    State(state): State<LoginState>,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    body: Result<Bytes, BytesRejection>,
) -> Response {
    let request = match request_body(Endpoint::Login, body) {
        Ok(Some(HttpBody::LoginRequest(request))) => request,
        Ok(_) => return Refusal::BAD_REQUEST.into_response(),
        Err(refusal) => return refusal.into_response(),
    };
    let Some(Extension(ConnectInfo(peer))) = peer else {
        tracing::error!("login request without the peer address");
        return Refusal::SERVER_ERROR.into_response();
    };
    match login(state.inner(), request, peer).await {
        Ok(response) => success(&response),
        Err(refusal) => refusal.into_response(),
    }
}

async fn login(
    inner: &Inner,
    request: LoginRequest,
    peer: SocketAddr,
) -> Result<LoginResponse, Refusal> {
    check_ticket(inner, &request)?;
    if !valid_login_name(&request.user_name) {
        tracing::info!(reason = "invalid_name", "login refused");
        return Err(Refusal::CREDENTIALS);
    }
    let account = authenticate(inner, &request.user_name, request.password).await?;
    if account.status != ACTIVE_STATUS {
        tracing::info!(
            account_id = account.id.0,
            reason = "closed",
            "login refused"
        );
        return Err(Refusal::CREDENTIALS);
    }
    let user_id = i32::try_from(account.id.0).map_err(|_| {
        tracing::error!(
            account_id = account.id.0,
            "account id out of the wire range"
        );
        Refusal::SERVER_ERROR
    })?;
    let now = jiff::Timestamp::from_millisecond(inner.clock.unix_millis())
        .unwrap_or(jiff::Timestamp::UNIX_EPOCH);
    if let Err(error) = inner.accounts.touch_login(account.id, now).await {
        tracing::error!(account_id = account.id.0, %error, "last login time not stored");
        return Err(Refusal::SERVER_ERROR);
    }
    let session = inner
        .gateway
        .open_session(&account)
        .await
        .map_err(|error| match error {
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
                tracing::error!(account_id = account.id.0, %error, "session not opened");
                match error {
                    GatewayError::Unavailable => Refusal::SERVER_ERROR,
                    _ => Refusal::CREDENTIALS,
                }
            }
        })?;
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
    tracing::info!(account_id = account.id.0, %session, "login accepted");
    Ok(LoginResponse {
        outcome: facts::HTTP_OUTCOME_SUCCESS.to_owned(),
        redirect: facts::HTTP_LOGIN_REDIRECT.to_owned(),
        message: facts::HTTP_LOGIN_MESSAGE.to_owned(),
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
                tracing::info!(%error, reason = "ticket", "login refused");
                Refusal::TICKET_INVALID
            })?;
    if claims.username.eq_ignore_ascii_case(&request.user_name) {
        Ok(())
    } else {
        tracing::info!(reason = "ticket_name", "login refused");
        Err(Refusal::TICKET_INVALID)
    }
}

/// The account of `name` if `password` is its password; an unknown name is created with it when
/// auto-register is on (K21).
async fn authenticate(inner: &Inner, name: &str, password: String) -> Result<AccountRow, Refusal> {
    let found = inner.accounts.find_by_login(name).await.map_err(|error| {
        tracing::error!(%error, "account lookup failed");
        Refusal::SERVER_ERROR
    })?;
    match found {
        Some(account) => verify(inner, account, &password).await,
        None => register(inner, name, password).await,
    }
}

async fn verify(inner: &Inner, account: AccountRow, password: &str) -> Result<AccountRow, Refusal> {
    match inner
        .passwords
        .verify(password, &account.password_hash)
        .await
    {
        Ok(true) => Ok(account),
        Ok(false) => {
            tracing::info!(
                account_id = account.id.0,
                reason = "password",
                "login refused"
            );
            Err(Refusal::CREDENTIALS)
        }
        Err(error) => {
            tracing::error!(account_id = account.id.0, %error, "password check failed");
            Err(Refusal::SERVER_ERROR)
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

async fn register(inner: &Inner, name: &str, password: String) -> Result<AccountRow, Refusal> {
    if !auto_register(inner).await {
        tracing::info!(reason = "unknown_name", "login refused");
        return Err(Refusal::CREDENTIALS);
    }
    if password.is_empty() {
        tracing::info!(reason = "empty_password", "login refused");
        return Err(Refusal::CREDENTIALS);
    }
    let hash = inner.passwords.hash(&password).await.map_err(|error| {
        tracing::error!(%error, "password hashing failed");
        Refusal::SERVER_ERROR
    })?;
    match inner.accounts.create(name, &hash).await {
        Ok(account) => {
            tracing::info!(
                account_id = account.id.0,
                "account created by auto-register"
            );
            Ok(account)
        }
        // Another login created the name in the meantime: check the password against it.
        Err(CreateAccountError::NameTaken) => match inner.accounts.find_by_login(name).await {
            Ok(Some(account)) => verify(inner, account, &password).await,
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

//! One module per endpoint, and what they share: reading the request body (bounded before it is
//! parsed, R-PROTO-7) and checking the session a request carries.

pub(crate) mod characters;
pub(crate) mod check;
pub(crate) mod create_character;
pub(crate) mod login;
pub(crate) mod logout;
pub(crate) mod pre_login;
pub(crate) mod security;
pub(crate) mod select_character;
pub(crate) mod servers;

use std::net::{IpAddr, SocketAddr};

use axum::Extension;
use axum::body::Bytes;
use axum::extract::ConnectInfo;
use axum::extract::rejection::BytesRejection;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::Response;
use ro_protocol::Dir;
use ro_protocol::http::{Endpoint, HttpBody, decode_http_json};
use ro_util::AccountId;
use ro_util::credential::SessionKey;
use serde::Serialize;

use crate::config::AUTHORIZATION_LIMIT_BYTES;
use crate::error::{Refusal, json};
use crate::gateway::GatewayError;
use crate::jwt::SessionTokenClaims;
use crate::state::Inner;

/// A success body.
pub(crate) fn success<T: Serialize>(body: &T) -> Response {
    json(StatusCode::OK, body)
}

/// The decoded request body of `endpoint`. The body is already bounded by the router's
/// `DefaultBodyLimit`, so a larger one never reaches the JSON parser. An empty body is `None`, which
/// endpoints whose request has no required key accept.
pub(crate) fn request_body(
    state: &Inner,
    endpoint: Endpoint,
    body: Result<Bytes, BytesRejection>,
) -> Result<Option<HttpBody>, Refusal> {
    let bytes = body.map_err(|rejection| {
        if rejection.status() == StatusCode::PAYLOAD_TOO_LARGE {
            if let Some(repeats) = state.refusal_line("body_too_large") {
                tracing::info!(
                    path = endpoint.path(),
                    repeats,
                    "request body over the limit refused"
                );
            }
            Refusal::TOO_LARGE
        } else {
            if let Some(repeats) = state.refusal_line("body_not_read") {
                tracing::info!(
                    path = endpoint.path(),
                    repeats,
                    "request body could not be read"
                );
            }
            Refusal::BAD_REQUEST
        }
    })?;
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Ok(None);
    }
    decode_http_json(endpoint.path(), Dir::C2S, &bytes)
        .map(Some)
        .map_err(|error| {
            // The error names the object, never a value of the body (R-SEC-1).
            if let Some(repeats) = state.refusal_line("body_malformed") {
                tracing::info!(path = endpoint.path(), %error, repeats, "malformed request body refused");
            }
            Refusal::BAD_REQUEST
        })
}

/// A request with a live login session.
#[derive(Debug)]
pub(crate) struct Authenticated {
    /// The session's account, as World knows it.
    pub account: AccountId,
    /// The session key.
    pub session: SessionKey,
    /// The claims of the session token.
    pub claims: SessionTokenClaims,
}

/// The peer address of a request, as the listener adds it to every request (`serve.rs`).
pub(crate) type Peer = Option<Extension<ConnectInfo<SocketAddr>>>;

/// The address of `peer`, when the listener gave it.
pub(crate) fn peer_ip(peer: &Peer) -> Option<IpAddr> {
    peer.as_ref().map(|Extension(ConnectInfo(addr))| addr.ip())
}

/// [`authenticate_session`] of a session that is open: one whose login still waits for its 2FA code
/// ([`crate::two_factor`], K414 (4)) is "please log in" until `/security` took the code (World does not know it
/// either: it only holds it, r2-gm-auth-1).
pub(crate) async fn authenticate(
    state: &Inner,
    headers: &HeaderMap,
    from: Option<IpAddr>,
) -> Result<Authenticated, Refusal> {
    let auth = authenticate_session(state, headers, from).await?;
    if state.two_factor.is_closed(auth.session.as_str()) {
        tracing::debug!(
            account_id = auth.account.0,
            "session refused: its login waits for the 2fa code"
        );
        return Err(Refusal::NOT_LOGGED_IN);
    }
    Ok(auth)
}

/// The claims of the `Authorization` header: a session token (the raw JWT, no `Bearer`, catalog `endpoints.toml`
/// header note) with a valid signature and expiry. Anything else is "please log in".
fn session_claims(state: &Inner, headers: &HeaderMap) -> Result<SessionTokenClaims, Refusal> {
    let token = headers
        .get(header::AUTHORIZATION)
        .filter(|value| value.len() <= AUTHORIZATION_LIMIT_BYTES)
        .and_then(|value| value.to_str().ok())
        .ok_or(Refusal::NOT_LOGGED_IN)?;
    state.keys.verify(token, state.now_s()).map_err(|error| {
        if let Some(repeats) = state.refusal_line("session_token") {
            tracing::info!(%error, repeats, "session token refused");
        }
        Refusal::NOT_LOGGED_IN
    })
}

/// The request's login that waits for its 2FA code ([`crate::two_factor`], K414 (4)), which only `/security` and
/// `/logout` take. World holds its session and names nobody for it (r2-gm-auth-1), so the token this process
/// signed and the gate's entry vouch for it. `Ok(None)` when the token is valid but its login waits for no code (it
/// may be a live session: [`authenticate_session`]); an invalid token is "please log in".
pub(crate) fn waiting_session(
    state: &Inner,
    headers: &HeaderMap,
) -> Result<Option<Authenticated>, Refusal> {
    let claims = session_claims(state, headers)?;
    let session = SessionKey::new(claims.session_key.clone());
    let Some(account) = state.two_factor.account_of(session.as_str()) else {
        return Ok(None);
    };
    if account.0 != i64::from(claims.user_id) {
        tracing::warn!(
            account_id = account.0,
            token_user_id = claims.user_id,
            "session token names another account than its waiting login"
        );
        return Err(Refusal::NOT_LOGGED_IN);
    }
    Ok(Some(Authenticated {
        account,
        session,
        claims,
    }))
}

/// Checks the `Authorization` header ([`session_claims`]): a valid session token whose session World still knows,
/// live, for the same account. Anything else is "please log in". World also compares `from`, the request's
/// address, with the login's when the session is a GM's (P9-288). A login that waits for its 2FA code has no live
/// session yet ([`waiting_session`]).
pub(crate) async fn authenticate_session(
    state: &Inner,
    headers: &HeaderMap,
    from: Option<IpAddr>,
) -> Result<Authenticated, Refusal> {
    let claims = session_claims(state, headers)?;
    let session = SessionKey::new(claims.session_key.clone());
    let account = match from {
        Some(from) => state.gateway.session_from(&session, from).await,
        None => state.gateway.session(&session).await,
    };
    match account {
        Ok(account) if account.0 == i64::from(claims.user_id) => Ok(Authenticated {
            account,
            session,
            claims,
        }),
        Ok(account) => {
            tracing::warn!(
                account_id = account.0,
                token_user_id = claims.user_id,
                "session token names another account than its session"
            );
            Err(Refusal::NOT_LOGGED_IN)
        }
        Err(GatewayError::Unavailable) => {
            tracing::error!("world unavailable for a session check");
            Err(Refusal::SERVER_ERROR)
        }
        Err(error) => {
            if let Some(repeats) = state.refusal_line("session") {
                tracing::info!(%error, %session, repeats, "session refused");
            }
            Err(Refusal::NOT_LOGGED_IN)
        }
    }
}

//! `POST /security`: the second step of a login whose account has 2FA on (K414 (4), [`crate::two_factor`]). The
//! body is `{code}`, the `Authorization` header the `/login` token; the code is judged by the game's desk, and a
//! right one has World release the session the client already holds the key of (r2-gm-auth-1): only then is it
//! the account's session. Every refusal is the shared envelope with our text, which the client shows (`On Response
//! Security`).
//!
//! No code, token or session key reaches a log line (R-SEC-1).

use axum::body::Bytes;
use axum::extract::State;
use axum::extract::rejection::BytesRejection;
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use ro_protocol::facts;
use ro_protocol::http::{Endpoint, HttpBody, SecurityResponse};
use zeroize::Zeroizing;

use super::{
    Authenticated, Peer, authenticate_session, peer_ip, request_body, success, waiting_session,
};
use crate::error::Refusal;
use crate::gateway::GatewayError;
use crate::state::{Inner, LoginState};
use crate::two_factor::{CodeVerdict, Waits, is_code};

/// A code that is wrong or was used already (200).
const WRONG: Refusal = Refusal::ok(facts::HTTP_REFUSAL_TWO_FACTOR_WRONG);
/// Too many wrong codes: a wait runs (200).
const WAIT: Refusal = Refusal::ok(facts::HTTP_REFUSAL_TWO_FACTOR_WAIT);
/// The code came after [`crate::two_factor::CODE_WINDOW`]; the session ended (200).
const EXPIRED: Refusal = Refusal::ok(facts::HTTP_REFUSAL_TWO_FACTOR_EXPIRED);
/// The session waits for no code (200).
const NOT_ASKED: Refusal = Refusal::ok(facts::HTTP_REFUSAL_TWO_FACTOR_NOT_ASKED);

pub(crate) async fn handle(
    State(state): State<LoginState>,
    headers: HeaderMap,
    peer: Peer,
    body: Result<Bytes, BytesRejection>,
) -> Response {
    let inner = state.inner();
    let request = match request_body(inner, Endpoint::Security, body) {
        Ok(Some(HttpBody::SecurityRequest(request))) => request,
        Ok(_) => return Refusal::BAD_REQUEST.into_response(),
        Err(refusal) => return refusal.into_response(),
    };
    let code = Zeroizing::new(request.code);
    let from = peer_ip(&peer);
    let answer = match waiting_session(inner, &headers) {
        Ok(Some(auth)) => taken(inner, &auth, &code, from).await,
        // A live session, whose login asked no code or took it already.
        Ok(None) => match authenticate_session(inner, &headers, from).await {
            Ok(_) => Err(NOT_ASKED),
            Err(refusal) => Err(refusal),
        },
        Err(refusal) => Err(refusal),
    };
    match answer {
        Ok(()) => success(&SecurityResponse {
            outcome: facts::HTTP_OUTCOME_SUCCESS.to_owned(),
            message: facts::HTTP_SECURITY_MESSAGE.to_owned(),
        }),
        Err(refusal) => refusal.into_response(),
    }
}

/// Opens the held session of `auth`, asked from `from`, if `code` is its account's current code.
async fn taken(
    inner: &Inner,
    auth: &Authenticated,
    code: &str,
    from: Option<std::net::IpAddr>,
) -> Result<(), Refusal> {
    let session = auth.session.as_str();
    let account = match inner.two_factor.waits(session, inner.clock.now()) {
        // Ended a moment ago (a newer login, a logout).
        Waits::No => return Err(Refusal::NOT_LOGGED_IN),
        Waits::TooLate(account) => {
            // The session ends; the player logs in again.
            match inner.gateway.logout(&auth.session).await {
                Ok(()) => inner.two_factor.open(session),
                Err(error) => {
                    tracing::error!(account_id = account.0, %error, "session of a late 2fa code not ended");
                }
            }
            tracing::info!(
                account_id = account.0,
                "2fa code of the login came too late"
            );
            return Err(EXPIRED);
        }
        Waits::Yes(account) => account,
    };
    if account != auth.account {
        tracing::warn!(
            account_id = auth.account.0,
            "2fa code for a session of another account"
        );
        return Err(Refusal::NOT_LOGGED_IN);
    }
    if !is_code(code) {
        return Err(WRONG);
    }
    let Some(desk) = inner.two_factor.desk() else {
        tracing::error!(
            account_id = account.0,
            "a login waits for its 2fa code but the login has no desk"
        );
        return Err(Refusal::SERVER_ERROR);
    };
    match desk.check(account, code.to_owned()).await {
        // Switched off since the login (a GM's switch-off, K414 (3)): no code is asked any more.
        CodeVerdict::Correct | CodeVerdict::NotOn => release(inner, auth, from).await,
        CodeVerdict::Wrong(_) => Err(WRONG),
        CodeVerdict::Wait(_) => Err(WAIT),
        CodeVerdict::Unavailable => Err(Refusal::SERVER_ERROR),
    }
}

/// World opens the held session of `auth`, asked from `from`; the gate forgets it once World opened it or ended it.
async fn release(
    inner: &Inner,
    auth: &Authenticated,
    from: Option<std::net::IpAddr>,
) -> Result<(), Refusal> {
    let account = auth.account;
    match inner.gateway.release_session(&auth.session, from).await {
        Ok(()) => {
            inner.two_factor.open(auth.session.as_str());
            tracing::info!(account_id = account.0, "2fa code of the login taken");
            Ok(())
        }
        // Ended meanwhile (its lifetime, its account's end, a GM's from elsewhere): the player logs in again.
        Err(GatewayError::SessionRejected) => {
            inner.two_factor.open(auth.session.as_str());
            tracing::info!(
                account_id = account.0,
                "2fa code taken, but the held session had ended"
            );
            Err(Refusal::NOT_LOGGED_IN)
        }
        Err(error) => {
            tracing::error!(account_id = account.0, %error, "held session of a taken 2fa code not opened");
            Err(Refusal::SERVER_ERROR)
        }
    }
}

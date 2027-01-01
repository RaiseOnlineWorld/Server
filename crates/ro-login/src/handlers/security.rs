//! `POST /security`: the second step of a login whose account has 2FA on (K414 (4), [`crate::two_factor`]). The
//! body is `{code}`, the `Authorization` header the `/login` token; the code is judged by the game's desk, and a
//! right one opens the session the client already holds. Every refusal is the shared envelope with our text,
//! which the client shows (`On Response Security`).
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

use super::{Authenticated, Peer, authenticate_session, peer_ip, request_body, success};
use crate::error::Refusal;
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
    let answer = match authenticate_session(inner, &headers, peer_ip(&peer)).await {
        Ok(auth) => taken(inner, &auth, &code).await,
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

/// Opens the session of `auth` if `code` is its account's current code.
async fn taken(inner: &Inner, auth: &Authenticated, code: &str) -> Result<(), Refusal> {
    let session = auth.session.as_str();
    let account = match inner.two_factor.waits(session, inner.clock.now()) {
        Waits::No => return Err(NOT_ASKED),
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
        CodeVerdict::Correct | CodeVerdict::NotOn => {
            inner.two_factor.open(session);
            tracing::info!(account_id = account.0, "2fa code of the login taken");
            Ok(())
        }
        CodeVerdict::Wrong(_) => Err(WRONG),
        CodeVerdict::Wait(_) => Err(WAIT),
        CodeVerdict::Unavailable => Err(Refusal::SERVER_ERROR),
    }
}

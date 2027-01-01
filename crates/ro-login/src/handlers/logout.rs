//! `POST /logout`: ends the session of the request's token, if it has a live one. The endpoint has
//! no refusal object (catalog), so it always answers with its success body.

use axum::body::Bytes;
use axum::extract::State;
use axum::extract::rejection::BytesRejection;
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use ro_protocol::facts;
use ro_protocol::http::{Endpoint, HttpBody, LogoutResponse};

use super::{Peer, authenticate_session, peer_ip, request_body, success};
use crate::error::Refusal;
use crate::state::LoginState;

pub(crate) async fn handle(
    State(state): State<LoginState>,
    headers: HeaderMap,
    peer: Peer,
    body: Result<Bytes, BytesRejection>,
) -> Response {
    let inner = state.inner();
    match request_body(inner, Endpoint::Logout, body) {
        Ok(None | Some(HttpBody::LogoutRequest(_))) => {}
        Ok(Some(_)) => return Refusal::BAD_REQUEST.into_response(),
        Err(refusal) => return refusal.into_response(),
    }
    // A login that waits for its 2FA code may end too (K414 (4)).
    if let Ok(auth) = authenticate_session(inner, &headers, peer_ip(&peer)).await {
        match inner.gateway.logout(&auth.session).await {
            Ok(()) => {
                // Forgotten only once the session is gone: never opened by a failed logout.
                inner.two_factor.open(auth.session.as_str());
                tracing::info!(account_id = auth.account.0, "logout");
            }
            Err(error) => tracing::warn!(account_id = auth.account.0, %error, "logout failed"),
        }
    }
    success(&LogoutResponse {
        outcome: facts::HTTP_OUTCOME_SUCCESS.to_owned(),
        message: facts::HTTP_LOGOUT_MESSAGE.to_owned(),
    })
}

//! The routes of the login API (catalog `[[endpoint]]`). Every answer is JSON; a path or method no
//! endpoint has gets the envelope.

use axum::Router;
use axum::extract::{DefaultBodyLimit, Request};
use axum::http::{HeaderValue, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use ro_protocol::http::Endpoint;

use crate::config::{BODY_LIMIT_BYTES, REQUEST_TIMEOUT};
use crate::error::Refusal;
use crate::handlers::{
    characters, check, create_character, login, logout, pre_login, security, select_character,
    servers,
};
use crate::state::LoginState;

/// The router of the login API. Bodies over [`BODY_LIMIT_BYTES`] are refused with 413 before they
/// are parsed; a request not answered within [`REQUEST_TIMEOUT`] (a stalled body) gets 408. The handlers that need the peer address read the `ConnectInfo<SocketAddr>`
/// extension the listener adds to every request.
pub fn router(state: LoginState) -> Router {
    Router::new()
        .route(Endpoint::Check.path(), get(check::handle))
        .route(Endpoint::PreLogin.path(), post(pre_login::handle))
        .route(Endpoint::Login.path(), post(login::handle))
        .route(
            Endpoint::Servers.path(),
            get(servers::handle).post(servers::handle),
        )
        .route(
            Endpoint::Characters.path(),
            get(characters::handle).post(characters::handle),
        )
        .route(
            Endpoint::CreateCharacter.path(),
            post(create_character::handle),
        )
        .route(
            Endpoint::SelectCharacter.path(),
            post(select_character::handle),
        )
        .route(Endpoint::Security.path(), post(security::handle))
        .route(Endpoint::Logout.path(), post(logout::handle))
        .fallback(not_found)
        .method_not_allowed_fallback(method_not_allowed)
        .layer(DefaultBodyLimit::max(BODY_LIMIT_BYTES))
        .layer(middleware::from_fn(request_timeout))
        .with_state(state)
}

/// Bounds the whole request, body read included; on expiry the handler is dropped and the
/// connection closed after the 408 answer.
pub(crate) async fn request_timeout(request: Request, next: Next) -> Response {
    match tokio::time::timeout(REQUEST_TIMEOUT, next.run(request)).await {
        Ok(response) => response,
        Err(_) => {
            // A client can cause it at will: no line above `debug`.
            tracing::debug!("request not complete in time, connection closed");
            let mut response = Refusal::TIMED_OUT.into_response();
            response
                .headers_mut()
                .insert(header::CONNECTION, HeaderValue::from_static("close"));
            response
        }
    }
}

async fn not_found() -> Response {
    Refusal::NOT_FOUND.into_response()
}

async fn method_not_allowed() -> Response {
    Refusal::METHOD_NOT_ALLOWED.into_response()
}

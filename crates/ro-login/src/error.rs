//! Errors of the login API: [`LoginError`] for starting the listeners, [`Refusal`] for the answer to
//! one request. Every refusal is an `ErrorEnvelope` `{type: "error", message}` (catalog
//! `ErrorEnvelope`) with a cataloged message.

use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use ro_protocol::facts;
use ro_protocol::http::ErrorEnvelope;
use serde::Serialize;
use std::net::SocketAddr;

use crate::tls::TlsError;

/// Why the login API could not start or stopped.
#[derive(Debug, thiserror::Error)]
pub enum LoginError {
    /// The TLS configuration is unusable.
    #[error(transparent)]
    Tls(#[from] TlsError),
    /// `dev_bind` is not a loopback address: the development listener is plain HTTP and would
    /// carry passwords in clear text.
    #[error("login dev_bind {addr} is not a loopback address (plain HTTP carries passwords)")]
    DevBindNotLoopback {
        /// The configured address.
        addr: SocketAddr,
    },
    /// The account web panel's listener is outside loopback and has no certificate.
    #[error("the panel's listener {addr} is not a loopback address and has no certificate")]
    PanelWithoutTls {
        /// The configured address.
        addr: SocketAddr,
    },
    /// A listener could not be bound (for example the port is taken by another server, K38).
    #[error("login API cannot listen on {addr}: {source}")]
    Bind {
        /// The configured address.
        addr: SocketAddr,
        /// The operating system's error.
        source: std::io::Error,
    },
    /// The token signing keys could not be derived from the drawn secret (K123).
    #[error("login token keys: {0}")]
    TokenKeys(crate::jwt::JwtError),
}

/// A refusal: the HTTP status and the cataloged message of the envelope.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Refusal {
    /// The HTTP status. Protocol refusals are 200 like the official ones (prototype
    /// `logs/server_fullproxy.log:146`: `REAL status=200`); malformed requests are 4xx.
    pub status: StatusCode,
    /// One of the `http.refusal.*` facts.
    pub message: &'static str,
}

impl Refusal {
    /// Wrong name or password, unknown name without auto-register, closed account (200).
    pub const CREDENTIALS: Self = Self::ok(facts::HTTP_REFUSAL_CREDENTIALS);
    /// A banned account at `/login`, a banned account or character at `/select-character` (200).
    pub const PUNISHED: Self = Self::ok(facts::HTTP_REFUSAL_PUNISHED);
    /// Empty, forged or expired pre-login ticket (200).
    pub const TICKET_INVALID: Self = Self::ok(facts::HTTP_REFUSAL_TICKET_INVALID);
    /// No valid login session (200).
    pub const NOT_LOGGED_IN: Self = Self::ok(facts::HTTP_REFUSAL_NOT_LOGGED_IN);
    /// A character name against the name rule (200, `/create-character`).
    pub const CHARACTER_NAME_INVALID: Self = Self::ok(facts::HTTP_REFUSAL_CHARACTER_NAME_INVALID);
    /// A character name a living character has (200, `/create-character`).
    pub const CHARACTER_NAME_TAKEN: Self = Self::ok(facts::HTTP_REFUSAL_CHARACTER_NAME_TAKEN);
    /// No free character slot (200, `/create-character`).
    pub const CHARACTER_SLOTS_FULL: Self = Self::ok(facts::HTTP_REFUSAL_CHARACTER_SLOTS_FULL);
    /// The account belongs to the other nation (200, `/create-character`).
    pub const CHARACTER_NATION_MISMATCH: Self =
        Self::ok(facts::HTTP_REFUSAL_CHARACTER_NATION_MISMATCH);
    /// Race, nation, class or appearance cannot be created (200, `/create-character`).
    pub const CHARACTER_NOT_CREATABLE: Self = Self::ok(facts::HTTP_REFUSAL_CHARACTER_NOT_CREATABLE);
    /// The character is not one of the session's account (200, `/select-character`).
    pub const CHARACTER_NOT_FOUND: Self = Self::ok(facts::HTTP_REFUSAL_CHARACTER_NOT_FOUND);
    /// No instance runs the character's zone (200, `/select-character`).
    pub const ZONE_UNAVAILABLE: Self = Self::ok(facts::HTTP_REFUSAL_ZONE_UNAVAILABLE);
    /// Every channel of the character's zone is full (200, `/select-character`).
    pub const ZONE_FULL: Self = Self::ok(facts::HTTP_REFUSAL_ZONE_FULL);
    /// A second selection within the selection interval (200, `/select-character`).
    pub const SELECT_TOO_SOON: Self = Self::ok(facts::HTTP_REFUSAL_SELECT_TOO_SOON);
    /// Too many failed logins or new accounts: a wait runs (200, `/login`).
    pub const LOGIN_WAIT: Self = Self::ok(facts::HTTP_REFUSAL_LOGIN_WAIT);
    /// A clan nation change pauses the account's logins for 10 minutes (200, `/login`; K391 (2), K392).
    pub const LOGIN_PAUSED: Self = Self::ok(facts::HTTP_REFUSAL_LOGIN_PAUSED);
    /// A body that is not the endpoint's request object (400).
    pub const BAD_REQUEST: Self = Self {
        status: StatusCode::BAD_REQUEST,
        message: facts::HTTP_REFUSAL_BAD_REQUEST,
    };
    /// A body over the limit (413).
    pub const TOO_LARGE: Self = Self {
        status: StatusCode::PAYLOAD_TOO_LARGE,
        message: facts::HTTP_REFUSAL_BAD_REQUEST,
    };
    /// The request was not complete within `REQUEST_TIMEOUT` (408).
    pub const TIMED_OUT: Self = Self {
        status: StatusCode::REQUEST_TIMEOUT,
        message: facts::HTTP_REFUSAL_BAD_REQUEST,
    };
    /// No endpoint has the path (404).
    pub const NOT_FOUND: Self = Self {
        status: StatusCode::NOT_FOUND,
        message: facts::HTTP_REFUSAL_NOT_FOUND,
    };
    /// The endpoint does not answer the method (405).
    pub const METHOD_NOT_ALLOWED: Self = Self {
        status: StatusCode::METHOD_NOT_ALLOWED,
        message: facts::HTTP_REFUSAL_NOT_FOUND,
    };
    /// The database or World cannot answer (503).
    pub const SERVER_ERROR: Self = Self {
        status: StatusCode::SERVICE_UNAVAILABLE,
        message: facts::HTTP_REFUSAL_SERVER_ERROR,
    };

    pub(crate) const fn ok(message: &'static str) -> Self {
        Self {
            status: StatusCode::OK,
            message,
        }
    }
}

impl IntoResponse for Refusal {
    fn into_response(self) -> Response {
        let envelope = ErrorEnvelope {
            outcome: facts::HTTP_OUTCOME_ERROR.to_owned(),
            message: self.message.to_owned(),
        };
        json(self.status, &envelope)
    }
}

/// A JSON body with the official content type (`http.response.content_type`).
pub(crate) fn json<T: Serialize>(status: StatusCode, body: &T) -> Response {
    match serde_json::to_vec(body) {
        Ok(bytes) => {
            let mut response = (status, bytes).into_response();
            response.headers_mut().insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static(facts::HTTP_RESPONSE_CONTENT_TYPE),
            );
            response
        }
        Err(error) => {
            tracing::error!(%error, "response body could not be serialized");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

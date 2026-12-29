//! Admin HTTP/WebSocket API (spec section 14, R-SEC-2).
//!
//! The API runs on its own OS thread with its own current-thread tokio runtime, so it can never
//! delay the game tick (R-ARCH-1). Binding outside loopback needs a token and a CIDR allow-list;
//! [`spawn_admin`] enforces this itself through [`validate_exposure`].
//!
//! Every request, including `/health`, `/metrics` and the WebSocket upgrade, passes
//! [`guard::check_request`] first.
//!
//! [`spawn_metrics`] starts a second, read-only listener for a monitoring program: `/health` and
//! `/metrics` only, always with a token of its own. The admin API asks every peer for its token, loopback
//! ones too (K397 (4)); only the development setting `loopback_without_token` lets a loopback peer in
//! without one. The monitoring must never be given the admin port.
//!
//! Operator notes:
//! - Plain HTTP only. On a non-loopback bind the bearer token travels in clear text; put the API
//!   behind a VPN. Production refuses such a bind at load; a development server logs a warning at
//!   start ([`plain_http_warning`], P9-608).
//! - Every non-loopback refusal is `401`, whichever part (network or token) was wrong.
//! - A loopback request must name a local `Host` (IP literal or `localhost`) and carry no
//!   `Origin`, which blocks web pages and DNS rebinding.
//! - `GET /logs/tail?n=` (K95) answers loopback peers only, whatever the token and CIDRs.
//!
//! Handler authors: the `Err(String)` of a handler is sent to the caller as the body of a `422`,
//! so it must hold no secrets. Handlers must be genuinely async and yield: the admin runtime is a
//! single thread, so a handler that spins without awaiting stalls the whole admin API, and the
//! command timeout cannot interrupt it.
//!
//! Production wiring (Task 19): the server binary installs the global Prometheus recorder, calls
//! [`mark_up`] once, and passes the recorder's `PrometheusHandle` to [`spawn_admin`]. This crate
//! never installs a global recorder.

mod commands;
mod exposition;
mod guard;
mod logs;
mod server;

pub use commands::{CommandFuture, CommandHandler, CommandRegistry, View};
pub use exposition::INSTANCE_OPEN;
pub use guard::{
    AdminConfig, Denial, MetricsConfig, check_request, plain_http_warning, validate_exposure,
};
pub use logs::{DEFAULT_TAIL_LINES, LogTail, MAX_TAIL_LINES};
pub use server::{AdminHandle, AdminLimits, spawn_admin, spawn_admin_with_limits, spawn_metrics};

use serde::Serialize;
use std::io;
use std::net::SocketAddr;

/// Errors of the admin API.
#[derive(Debug, thiserror::Error)]
pub enum AdminError {
    /// The bind address or CIDR list is unsafe: a non-loopback bind needs a non-empty token and
    /// at least one CIDR, and a CIDR covering every address (`/0`) is never accepted.
    #[error(
        "unsafe admin exposure: a non-loopback bind needs a token and a CIDR allow-list, and no /0 CIDR"
    )]
    UnsafeBind,
    /// No token, and the development setting that lets loopback peers in without one is off (K397 (4)).
    #[error(
        "the admin API needs a token (RO_ADMIN_TOKEN); tokenless loopback use only with the development setting admin.loopback_without_token"
    )]
    NoToken,
    /// The metrics listener was given an address outside loopback, or no token.
    #[error("unsafe metrics exposure: it needs a loopback address and a token")]
    UnsafeMetrics,
    /// The listening socket could not be opened (for example the port is in use).
    #[error("cannot bind admin API to {addr}: {source}")]
    Bind {
        /// Address that was requested.
        addr: SocketAddr,
        /// Underlying error.
        source: io::Error,
    },
    /// The tokio runtime or the admin thread could not be created.
    #[error("cannot start admin runtime: {0}")]
    Runtime(io::Error),
    /// A command with this name is already registered.
    #[error("command `{0}` is already registered")]
    DuplicateCommand(&'static str),
    /// The view with this route already has a source.
    #[error("view `{0}` already has a source")]
    DuplicateView(&'static str),
    /// The admin thread did not stop within the shutdown time limit; it was detached.
    #[error("admin API did not stop within the time limit")]
    ShutdownTimeout,
}

/// An event pushed to `WS /events` subscribers as one JSON text frame:
/// `{"kind":"...","data":...}`. Phase 0 only needs the envelope; later phases define kinds.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AdminEvent {
    /// Event kind, for example `"server.started"`.
    pub kind: String,
    /// Event payload.
    pub data: serde_json::Value,
}

/// Sets the `ro_up` gauge to 1 on the current metrics recorder. Production calls this once after
/// installing the global recorder; tests call it under `metrics::with_local_recorder`.
pub fn mark_up() {
    metrics::gauge!("ro_up").set(1.0);
}

//! The login HTTP API (spec 7.2: login.riseonlineworld.com:443): `/check`, `/pre-login`, `/login`
//! (with `auto_register`, K21), `/servers`, `/characters`, `/create-character`, `/select-character`,
//! `/logout`, over TLS.
//!
//! Bodies are the generated `ro_protocol::http` objects (Task 7); every refusal is the cataloged
//! `ErrorEnvelope`. Sessions belong to World, which the API reaches through [`WorldGateway`]
//! (`ro-login` does not import `ro-game`, R-ARCH-5). Passwords, tokens, tickets and session keys
//! never reach a log line (R-SEC-1); log lines carry the `login` prefix (K95).
//!
//! Beside it, on a listener of its own: the account web panel ([`panel`], Phase 8 Task 12).
//! Beside the web shop: the support ticket window ([`webshop`], [`support`], K308 (6)).

pub mod config;
mod error;
pub mod forwarded;
pub mod gateway;
mod gm_networks;
pub mod gm_two_factor;
mod handlers;
pub mod jwt;
pub mod kicks;
pub mod panel;
mod password_changes;
mod places;
mod pre_login_secret;
mod request_rate;
mod router;
mod serve;
mod state;
pub mod support;
mod throttle;
pub mod tls;
pub mod two_factor;
pub mod webshop;

pub use config::{ListedServer, LoginConfig, LoginLimits, PanelConfig};
pub use error::{LoginError, Refusal};
pub use forwarded::{ForwardedHeader, TrustedProxy};
pub use gateway::{GatewayError, WorldGateway, ZoneTicket};
pub use handlers::select_character::select_character_response;
pub use pre_login_secret::PreLoginSalt;
pub use router::router;
pub use serve::{LoginListeners, PanelListener, serve, serve_listeners, serve_listeners_with};
pub use state::{LoginDeps, LoginState};
pub use tls::{TlsConfig, TlsError};

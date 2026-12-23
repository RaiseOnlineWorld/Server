//! The login HTTP API (spec 7.2: login.riseonlineworld.com:443): `/check`, `/pre-login`, `/login`
//! (with `auto_register`, K21), `/servers`, `/characters`, `/create-character`, `/select-character`,
//! `/logout`, over TLS.
//!
//! Bodies are the generated `ro_protocol::http` objects (Task 7); every refusal is the cataloged
//! `ErrorEnvelope`. Sessions belong to World, which the API reaches through [`WorldGateway`]
//! (`ro-login` does not import `ro-game`, R-ARCH-5). Passwords, tokens, tickets and session keys
//! never reach a log line (R-SEC-1); log lines carry the `login` prefix (K95).

pub mod config;
mod error;
pub mod gateway;
mod handlers;
pub mod jwt;
mod places;
mod router;
mod serve;
mod state;
pub mod tls;
pub mod webshop;

pub use config::{ListedServer, LoginConfig};
pub use error::{LoginError, Refusal};
pub use gateway::{GatewayError, WorldGateway, ZoneTicket};
pub use handlers::select_character::select_character_response;
pub use router::router;
pub use serve::{LoginListeners, serve, serve_listeners, serve_listeners_with};
pub use state::{LoginDeps, LoginState};
pub use tls::{TlsConfig, TlsError};

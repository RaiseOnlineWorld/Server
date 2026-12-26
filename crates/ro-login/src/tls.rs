//! TLS of the login API and the panel: the shared configuration of `ro_util::tls` (G-Q-41; the
//! side services use the same one). The login API names no host its certificate must cover.

use std::sync::Arc;

use rustls::ServerConfig;

pub use ro_util::tls::{TlsConfig, TlsError, certificate_chain};

/// The rustls server configuration of the login API and the panel: the chain of
/// [`certificate_chain`], the key of `key_path`, HTTP/1.1 only.
pub fn server_config(cfg: &TlsConfig) -> Result<Arc<ServerConfig>, TlsError> {
    ro_util::tls::server_config(cfg, &[])
}

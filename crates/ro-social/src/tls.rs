//! TLS of the side services (K31: terminated in the application by rustls with aws-lc-rs).
//!
//! The configuration, its errors and the rustls server configuration are the shared ones of
//! `ro_util::tls` (G-Q-41; the login API uses the same `TlsConfig`). This module names the hosts
//! the leaf certificate must cover: at start it is checked against every host the client reaches
//! over TLS (chat, auction, clan, clan HTTP, subevent); a certificate that misses one would make
//! that client connection fail, so the server refuses to start instead.

use ro_protocol::facts;

pub use ro_util::tls::{TlsConfig, TlsError, server_config};

/// The hosts the client reaches over TLS on the side-service listeners (catalog facts
/// `socketio.*.host`; the clan HTTP API has its own host fact although it runs on the clan
/// listeners). Game events is plaintext (K94 P11) and has no certificate.
pub const TLS_HOSTS: [&str; 5] = [
    facts::SOCKETIO_CHAT_HOST,
    facts::SOCKETIO_AUCTION_HOST,
    facts::SOCKETIO_CLAN_HOST,
    facts::SOCKETIO_CLAN_HTTP_HOST,
    facts::SOCKETIO_SUBEVENT_HOST,
];

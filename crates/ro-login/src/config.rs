//! Configuration of the login API and the limits it applies to every request.

use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use crate::tls::TlsConfig;

/// An entry of the `/servers` list: an open row of `game.game_server` (K116).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedServer {
    /// `ID`: `game_server_id`, also the `serverId` the client sends to `/characters`.
    pub id: i32,
    /// `Name`: the row's name.
    pub name: String,
}

/// What the login API runs with. The server wiring builds it from the `[login]` section of the
/// configuration (TLS files, session lifetime) and the game-server rows (K116: listeners, server
/// id and list); no part of it is read from a config file directly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginConfig {
    /// The TLS listener (login.riseonlineworld.com:443 in production; a `login_tls` row, K116).
    pub bind: SocketAddr,
    /// An optional plain-HTTP listener for development (the prototype's 127.0.0.1:9200,
    /// `server/index.js:315`; a `login_dev` row); the same routes as `bind`. Loopback only: `serve`
    /// refuses another address.
    pub dev_bind: Option<SocketAddr>,
    /// Certificate and key of the TLS listener (K91 item 11: `certs/`).
    pub tls: TlsConfig,
    /// The `game_server_id` this process runs: the `serverId` `/characters` and
    /// `/create-character` accept (K91 (8) id 1 is the development row's id, guessed).
    pub server_id: i32,
    /// The `/servers` entries in order: the open rows of `game.game_server` (K116).
    pub servers: Vec<ListedServer>,
    /// Lifetime of a login session in seconds: the `exp - iat` of the session token, and the value
    /// passed to World (`WorldConfig::session_ttl_s`), which owns the session (7200, guessed).
    pub session_ttl_s: u64,
    /// The public address of the LAN the server runs in. When a `/pre-login` comes from a private,
    /// loopback or link-local address, the ticket's `ip` claim names this address (with the peer's
    /// port) instead, like the official server would see a client behind the LAN's NAT. A guessed
    /// workaround for LAN tests (Task 42, docs/phase-1/guessed-values.md): the server row's
    /// `game.game_server.lan_public_ip` (K116), NULL by default.
    pub lan_public_ip: Option<IpAddr>,
}

/// Largest request body. Larger bodies are refused with 413 before any JSON is parsed
/// (`decode_http_json` parses the whole body). 16 KiB, guessed: the largest c2s body of the catalog
/// (`CreateCharacterRequest` with every string at its bound) is under 1 KiB.
pub const BODY_LIMIT_BYTES: usize = 16 * 1024;

/// Largest `Authorization` header that is checked. The official session token has 559 characters and
/// a character ticket about 780 (catalog ranges); 4 KiB, guessed.
pub const AUTHORIZATION_LIMIT_BYTES: usize = 4 * 1024;

/// Lifetime of a `/pre-login` ticket (`exp - iat`): a `/login` must follow within it. 50 s, the
/// lifetime of every official pre-login ticket (prototype `logs/server_fullproxy2.log:128,141,145`,
/// `server_fullproxy3.log:128,141,145`) (observed).
pub const PRE_LOGIN_TICKET_TTL_S: u64 = 50;

/// Shortest interval between two character selections of one account. Each selection may send a
/// `PlayerLeave` into an instance queue, so a client cannot fill that queue. 1 s, guessed.
pub const SELECT_MIN_INTERVAL: Duration = Duration::from_secs(1);

/// Accounts whose last selection is remembered; above it, the entries older than
/// [`SELECT_MIN_INTERVAL`] are dropped. Bounds the memory a flood of logins can take.
pub const SELECT_TRACKED_ACCOUNTS: usize = 65_536;

/// Concurrent connections of one listener; one more is closed right after accept. 1024, guessed.
pub const MAX_CONNECTIONS: usize = 1024;

/// A TLS handshake that does not finish within this time is dropped. 10 s, guessed.
pub const TLS_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);

/// A request whose headers do not arrive within this time is dropped; also bounds an idle
/// keep-alive connection. 10 s, guessed.
pub const HEADER_READ_TIMEOUT: Duration = Duration::from_secs(10);

/// A request that has not been answered within this time, its body read included, gets 408 and its
/// connection is closed: a client that announces a body and never sends it cannot hold a
/// connection slot (header-read timeout alone covers only the headers). 10 s, guessed.
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

/// Connections that may serve the web shop's host at once, of all listeners together. A connection
/// whose first request names the shop leaves its place in [`MAX_CONNECTIONS`] and takes one of these;
/// without a free one it gets 503 and is closed, so the shop never holds the login's places. A
/// browser opens about six connections and each lives up to [`HEADER_READ_TIMEOUT`] after its last
/// answer, so 200 players who open the shop within those ten seconds need 1200. 1536, guessed: that
/// and a quarter to spare. A place costs memory only while its client is slow to read: about 200 KiB
/// for a file, about 0.5 MB for the Home page, which is one buffer until it is sent. So all places may
/// hold about 750 MB (estimated, not load-tested; G-P4-99), which takes six addresses
/// ([`MAX_CONNECTIONS_PER_ADDRESS`]).
pub const SHOP_MAX_CONNECTIONS: usize = 1536;

/// Connections one client address may hold at once, of all listeners and hosts together; one more is
/// closed right after accept. Loopback is exempt; an IPv6 address counts with its /64 network. 256,
/// guessed: forty players behind one address may all open the shop within ten seconds (six
/// connections each), and one address never holds more than a quarter of [`MAX_CONNECTIONS`].
pub const MAX_CONNECTIONS_PER_ADDRESS: usize = 256;

/// How many connections the listeners take; the default is the constants above.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConnectionLimits {
    /// [`MAX_CONNECTIONS`]: of each listener, without the shop's.
    pub login: usize,
    /// [`SHOP_MAX_CONNECTIONS`]: of the web shop, on all listeners.
    pub shop: usize,
    /// [`MAX_CONNECTIONS_PER_ADDRESS`].
    pub per_address: usize,
}

impl Default for ConnectionLimits {
    fn default() -> Self {
        Self {
            login: MAX_CONNECTIONS,
            shop: SHOP_MAX_CONNECTIONS,
            per_address: MAX_CONNECTIONS_PER_ADDRESS,
        }
    }
}

/// A connection whose client takes nothing of an answer for this long is dropped, with the answer. 10 s,
/// guessed.
pub const WRITE_TIMEOUT: Duration = Duration::from_secs(10);

/// The bytes a connection buffers in each direction at most: with [`SHOP_MAX_CONNECTIONS`] the bound
/// on what slow readers cost. 64 KiB, guessed; far above the largest request head
/// ([`AUTHORIZATION_LIMIT_BYTES`]).
pub const CONNECTION_BUFFER_BYTES: usize = 64 * 1024;

/// How long the open connections get to finish their request once the listeners stop; what is still
/// open then is closed. Below the server's own limit for the login task (5 s). 3 s, guessed.
pub const CONNECTION_STOP_LIMIT: Duration = Duration::from_secs(3);

/// The `game.server_settings` key of K21: whether a `/login` with an unknown name creates the
/// account.
pub const AUTO_REGISTER_SETTING: &str = "auto_register";

/// The value used when `auto_register` is missing or unreadable: off, so a broken setting never
/// opens account creation. Logged at `warn` when it is used.
pub const AUTO_REGISTER_DEFAULT: bool = false;

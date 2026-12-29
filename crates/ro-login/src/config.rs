//! Configuration of the login API and the limits it applies to every request.

use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use ro_util::source_limit::{AllowedNetworks, Sources};
use tokio::sync::Semaphore;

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
    /// The limits of its connections and logins (the configuration section `[limits]`).
    pub limits: LoginLimits,
    /// From where a GM may log in, here and at the account web panel (K234 (4), `gm_networks.rs`).
    pub gm_networks: AllowedNetworks,
    /// What the client adds to the name in the `secret` of `/pre-login`; without it nothing is checked.
    pub pre_login_salt: Option<crate::PreLoginSalt>,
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

/// The players that may share one address (an internet cafe, the shared address of a mobile carrier):
/// the one assumption every limit per address is made from ([`LoginLimits::for_players`]). 100, guessed.
pub const PLAYERS_PER_ADDRESS: u32 = 100;

/// Concurrent connections of one listener; one more is refused. 2048, guessed: at
/// [`PLAYERS_PER_ADDRESS`] one address never holds more than a fifth.
pub const MAX_CONNECTIONS: usize = 2048;

/// Connections above a limit that are still answered, with one 503 that says nothing was done, so that
/// the shop's page can tell a refusal from a lost answer (G-P4-98); of all listeners together. The next
/// one is closed right after accept. 64, guessed.
pub const REFUSAL_CONNECTIONS: usize = 64;

/// The [`REFUSAL_CONNECTIONS`] one address may hold. 8, guessed.
pub const REFUSAL_CONNECTIONS_PER_SOURCE: usize = 8;

/// How often the log repeats that an address, or a whole listener, is over its limit. 60 s, guessed.
pub const REFUSED_LOG_INTERVAL: Duration = ro_util::source_places::REPEATED_LINE_INTERVAL;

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
/// that names the shop, in its TLS handshake or its first request, leaves its place in
/// [`MAX_CONNECTIONS`] and takes one of these; without a free one it gets 503 and is closed, so the shop
/// never holds the login's places. A browser opens about six connections and each lives up to
/// [`HEADER_READ_TIMEOUT`] after its last answer, so 200 players who open the shop within those ten
/// seconds need 1200. 1536, guessed: that and a quarter to spare. A place costs memory only while its
/// client is slow to read: a page without its styles (they are one shared copy, `/shop.css`), or one
/// chunk of a file, and the buffers of [`CONNECTION_BUFFER_BYTES`]. Not measured yet (Phase 8 Task 31).
pub const SHOP_MAX_CONNECTIONS: usize = 1536;

/// How many connections the listeners take. The login's and the shop's are counted apart, in all and
/// per address (G-P4-99): the neighbours of a hundred shop visitors can still log in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConnectionLimits {
    /// [`MAX_CONNECTIONS`]: of each listener, without the shop's.
    pub login: usize,
    /// [`SHOP_MAX_CONNECTIONS`]: of the web shop, on all listeners.
    pub shop: usize,
    /// [`REFUSAL_CONNECTIONS`].
    pub refusals: usize,
    /// Login connections of one address, on all listeners.
    pub login_per_source: usize,
    /// The same while three quarters of a listener's login places are taken: the last quarter is for
    /// addresses that hold few, so a handful of addresses cannot fill the login.
    pub login_per_source_crowded: usize,
    /// Shop connections of one address, on all listeners.
    pub shop_per_source: usize,
}

impl Default for ConnectionLimits {
    fn default() -> Self {
        LoginLimits::default().connections
    }
}

/// Every limit of the login API: the section `[limits]` of the server's configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginLimits {
    /// The connections.
    pub connections: ConnectionLimits,
    /// Failed logins of one address within ten minutes before it is held back (`throttle.rs`).
    pub failed_logins: u32,
    /// New accounts (`auto_register`) of one address within an hour.
    pub new_accounts: u32,
    /// Logins of one address that run at once.
    pub running_logins: u32,
    /// The same while [`LoginLimits::crowded_from`] logins run.
    pub running_logins_crowded: u32,
    /// From how many running logins on an address has the smaller share.
    pub crowded_from: u32,
    /// Requests of one address to the login API within ten seconds (`request_rate.rs`).
    pub requests: u32,
    /// Shop pages of one address within ten seconds that name no live session (`webshop`).
    pub forged_sessions: u32,
    /// Which addresses are counted.
    pub sources: Sources,
}

impl Default for LoginLimits {
    fn default() -> Self {
        Self::for_players(PLAYERS_PER_ADDRESS)
    }
}

/// Half the password hashes that may wait (`ro_db`'s `MAX_WAITING_HASHES`, 256). Guessed.
const CROWDED_FROM: u32 = 128;

impl LoginLimits {
    /// The limits when `players` may share one address, every factor guessed: a login may open four
    /// connections and a shop window six; a player fails once in ten minutes; half the players make an
    /// account within one hour (forty in an internet cafe on the first day); while the login is crowded
    /// an address keeps half a connection, and half a running login, for each player. A login takes about
    /// eight requests, so ten for each player let them all log in within ten seconds.
    pub fn for_players(players: u32) -> Self {
        let players = players.max(1);
        let half = players.div_ceil(2);
        let connections = |per_player: u32| {
            usize::try_from(players.saturating_mul(per_player)).unwrap_or(usize::MAX)
        };
        Self {
            connections: ConnectionLimits {
                login: MAX_CONNECTIONS,
                shop: SHOP_MAX_CONNECTIONS,
                refusals: REFUSAL_CONNECTIONS,
                login_per_source: connections(4),
                login_per_source_crowded: usize::try_from(half).unwrap_or(usize::MAX),
                shop_per_source: connections(6),
            },
            failed_logins: players,
            new_accounts: half,
            running_logins: players,
            running_logins_crowded: half,
            crowded_from: CROWDED_FROM,
            requests: players.saturating_mul(10),
            forged_sessions: players,
            sources: Sources::default(),
        }
    }

    /// Whether the places are enough for the addresses that fill them: one address may hold at most a
    /// quarter of the login's and half of the shop's.
    ///
    /// # Errors
    /// Which places are too few, and how many there must be.
    pub fn check(&self) -> Result<(), String> {
        let c = &self.connections;
        for (places, share, per_source, what) in [
            (c.login, 4, c.login_per_source, "login"),
            (c.shop, 2, c.shop_per_source, "shop"),
        ] {
            let least = per_source.saturating_mul(share);
            if !(least..=Semaphore::MAX_PERMITS).contains(&places) {
                return Err(format!(
                    "{places} {what} connections, but one address may hold {per_source}: at least {least} are needed"
                ));
            }
        }
        if c.refusals > Semaphore::MAX_PERMITS {
            return Err(format!("{} refusal connections are too many", c.refusals));
        }
        Ok(())
    }
}

/// Open connections of the account web panel's listener, apart from the login's and the shop's. A
/// browser needs one or two for a page and its styles. 1024, guessed.
pub const PANEL_MAX_CONNECTIONS: usize = 1024;

/// What the account web panel's listener runs with (Phase 8 Task 12): its game-server row (K116) and
/// the section `[panel]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanelConfig {
    /// The listener.
    pub bind: SocketAddr,
    /// Its certificate, one that ordinary browsers accept: not the login's, which is the game's own.
    /// `None`: plain HTTP, on a loopback address only.
    pub tls: Option<TlsConfig>,
    /// Its places ([`LoginLimits::for_panel`]).
    pub limits: LoginLimits,
    /// The reverse proxy whose header names the visitor (P9-618); `None`, the default: every limit counts
    /// the address of the connection.
    pub trusted_proxy: Option<crate::forwarded::TrustedProxy>,
}

impl LoginLimits {
    /// The places of the panel's listener, `places` in all, from the login's limits: an address holds
    /// half of what it holds at the login.
    #[must_use]
    pub fn for_panel(&self, places: usize) -> Self {
        let login = self.connections;
        Self {
            connections: ConnectionLimits {
                login: places,
                shop: 0,
                refusals: login.refusals,
                login_per_source: login.login_per_source.div_ceil(2),
                login_per_source_crowded: login.login_per_source_crowded.div_ceil(2),
                shop_per_source: 0,
            },
            ..self.clone()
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

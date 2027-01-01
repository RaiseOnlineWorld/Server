//! Configuration of the side services: the address of every listener (R-ARCH-9 as amended by
//! K116: the addresses and ports come from the game-server tables; the server wiring builds this
//! value from them).

use std::net::{IpAddr, SocketAddr};

use ro_protocol::facts;
use ro_util::source_limit::{SourceRate, Sources};
use ro_util::source_places::PlaceLimits;

use crate::SocialError;
use crate::auction::ChatSalt;
use crate::chat::limit::ChatLimits;

/// Where the side services listen. Every service may have several listeners; each address gets its
/// own listener serving the whole service. Port 0 asks the OS for a free port (tests).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SocialConfig {
    /// Chat and auction, one TLS listener per address, told apart by the `Host` header.
    pub chat_auction: Vec<SocketAddr>,
    /// The clan socket and the clan HTTP API, one TLS listener per address.
    pub clan: Vec<SocketAddr>,
    /// The subevent (lucky draw) socket, TLS.
    pub subevent: Vec<SocketAddr>,
    /// The game events socket, plain WebSocket without TLS (K94 P11).
    pub game_events: Vec<SocketAddr>,
    /// Name of the shard in the clan `get-server` reply. Our choice (K22), guessed: register row
    /// "Clan `get-server` reply `server`" in docs/phase-1/guessed-values.md.
    pub shard_name: String,
    /// Open connections one listener holds at most (TLS handshakes and upgraded sockets
    /// included); a connection over the cap is closed at accept. The side services share the
    /// process with the zone and login endpoints, so one peer must not exhaust its descriptors.
    pub max_connections: usize,
    /// The players that may share one client address. An address holds at most
    /// [`CONNECTIONS_PER_PLAYER`] connections of one listener for each, and never more than a quarter of
    /// `max_connections` (Phase 8 Task 4).
    pub players_per_address: usize,
    /// Which client addresses are limited: every one but loopback and those of a load test.
    pub sources: Sources,
    /// The chat limits of every chat socket (Phase 2 Task 18; guessed, `ChatLimits::DEVELOPMENT`).
    pub chat_limits: ChatLimits,
    /// The client's salt of the auction socket's registration hash, the operator's `RO_CHAT_SALT` (K417);
    /// `None`: the hash is not looked at.
    pub chat_salt: Option<ChatSalt>,
}

/// The development connection cap per listener. Ours (no source gives a figure), guessed: register
/// row "Side-service connection cap".
pub const DEVELOPMENT_MAX_CONNECTIONS: usize = 1024;

/// The connections one client may hold at one listener. 4, the most measured (chat and auction share a
/// listener, and a client that reconnects holds both of its old ones for a moment;
/// docs/phase-8/client-rates.md); guessed.
pub const CONNECTIONS_PER_PLAYER: usize = 4;

/// The players that may share one address unless the server's `limits.players_per_address` says
/// otherwise. Guessed (docs/phase-8/guessed-values.md).
pub const PLAYERS_PER_ADDRESS: usize = 100;

fn fact_port(key: &'static str, value: i64) -> Result<u16, SocialError> {
    u16::try_from(value).map_err(|_| SocialError::FactNotAPort { key })
}

impl SocialConfig {
    /// The development listeners on `bind_ip`, with the ports of the catalog facts
    /// (`catalog/socketio/facts.toml`): chat and auction 8443 and 8444, clan 2096, 2097 and the
    /// clan HTTP API 8084 (K94 P11), subevent 8435, game events 3492.
    pub fn development(bind_ip: IpAddr, shard_name: String) -> Result<Self, SocialError> {
        let at = |key, value| fact_port(key, value).map(|port| SocketAddr::new(bind_ip, port));
        Ok(Self {
            chat_auction: vec![
                at("socketio.chat.port", facts::SOCKETIO_CHAT_PORT)?,
                at("socketio.chat.port_alt", facts::SOCKETIO_CHAT_PORT_ALT)?,
            ],
            clan: vec![
                at("socketio.clan.port", facts::SOCKETIO_CLAN_PORT)?,
                at("socketio.clan.port_alt", facts::SOCKETIO_CLAN_PORT_ALT)?,
                at("socketio.clan_http.port", facts::SOCKETIO_CLAN_HTTP_PORT)?,
            ],
            subevent: vec![at("socketio.subevent.port", facts::SOCKETIO_SUBEVENT_PORT)?],
            game_events: vec![at(
                "socketio.game_events.port",
                facts::SOCKETIO_GAME_EVENTS_PORT,
            )?],
            shard_name,
            max_connections: DEVELOPMENT_MAX_CONNECTIONS,
            players_per_address: PLAYERS_PER_ADDRESS,
            sources: Sources::default(),
            chat_limits: ChatLimits::DEVELOPMENT,
            chat_salt: None,
        })
    }

    /// The places of one listener. While three quarters are taken, an address keeps two connections for
    /// each of its players.
    pub(crate) fn places(&self) -> PlaceLimits {
        let share = |per_player: usize| self.players_per_address.saturating_mul(per_player);
        PlaceLimits::shared(
            self.max_connections,
            share(CONNECTIONS_PER_PLAYER),
            share(CONNECTIONS_PER_PLAYER / 2),
        )
    }

    /// What one address may do within [`crate::listener::RATE_WINDOW`]: twice as many times as its players
    /// may hold connections, so all of them can come back at once after a restart or a zone change, and
    /// try once more.
    pub(crate) fn rate(&self) -> SourceRate {
        let times = self
            .players_per_address
            .saturating_mul(CONNECTIONS_PER_PLAYER * 2);
        SourceRate::new(
            u32::try_from(times).unwrap_or(u32::MAX),
            crate::listener::RATE_WINDOW,
            self.sources.clone(),
            tokio::time::Instant::now().into_std(),
        )
    }

    /// The listener addresses with the name of their service, in bind order.
    pub(crate) fn address_lists(&self) -> [(&'static str, &[SocketAddr]); 4] {
        [
            ("chat+auction", &self.chat_auction),
            ("clan", &self.clan),
            ("subevent", &self.subevent),
            ("game events", &self.game_events),
        ]
    }

    /// Refuses a port that is configured twice, whatever the address (the second bind would fail
    /// with a less clear error; port 0, OS-assigned, may repeat) and a connection cap of 0 or above
    /// [`tokio::sync::Semaphore::MAX_PERMITS`].
    pub fn validate(&self) -> Result<(), SocialError> {
        if !(1..=tokio::sync::Semaphore::MAX_PERMITS).contains(&self.max_connections) {
            return Err(SocialError::ConnectionCap {
                max_connections: self.max_connections,
            });
        }
        let lists = self.address_lists();
        let mut seen: Vec<(u16, &'static str)> = Vec::new();
        for (service, addrs) in lists {
            for port in addrs.iter().map(SocketAddr::port) {
                if port == 0 {
                    continue;
                }
                if let Some((_, first)) = seen.iter().find(|(p, _)| *p == port) {
                    return Err(SocialError::PortTwice {
                        port,
                        first,
                        second: service,
                    });
                }
                seen.push((port, service));
            }
        }
        Ok(())
    }
}

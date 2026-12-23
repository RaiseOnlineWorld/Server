//! The development row set of the game-server tables (decision K116): server 1 "Rizeonline" with
//! every listener and its zone endpoints on loopback, today's ports and loopback advertised
//! addresses, and the Phase 2 zones (K113 Q6, Task 24): Dorion channels 1 and 2, Lunaskar,
//! Protean and Death Valley, one endpoint each ([`DEVELOPMENT_ZONES`]). The official server runs
//! the zones on separate server addresses (official session 2: Lunaskar on another address than
//! Dorion); locally every zone runs in this one process. The plain-HTTP `login_dev` row is written
//! disabled, so the rows also boot in production (which refuses an enabled one); enable it in
//! development with
//! `UPDATE game.game_server_listener SET enabled = true WHERE service = 'login_dev'`.
//! `ro-import import` writes it only while `game.game_server` has no row at all
//! ([`seed_game_server`]); it never changes an existing row. Production has no seed: there the
//! import runs with `--skip-game-server-seed` and the operator inserts the rows
//! (docs/phase-2/two-pc-setup.md).
//!
//! These tables are server-owned (R-DATA-4): the content import never touches them; this seed only
//! creates them once.

use std::net::{IpAddr, Ipv4Addr};

pub use ro_db::DEVELOPMENT_SERVER_ID;
use ro_db::{
    DbError, EndpointZone, GameServerRow, GameServerState, ListenerService, NewGameServer,
    NewListener, PgGameServerRepo, PgPool, ZoneEndpointRow,
};
use ro_protocol::facts;

/// The development row's name and shard name (ours, K91 (8), guessed).
pub const DEVELOPMENT_SERVER_NAME: &str = "Rizeonline";
/// The login API's TLS port: login.riseonlineworld.com:443 (spec 7.2).
pub const LOGIN_TLS_PORT: u16 = 443;
/// The login API's plain-HTTP development port: the prototype's 127.0.0.1:9200
/// (`C:/riseonlinepoc/server/index.js:315`, spec 7.2).
pub const LOGIN_DEV_PORT: u16 = 9200;
/// One zone endpoint of the development rows and the channel it serves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DevelopmentZone {
    /// `game_server_zone_endpoint.endpoint_id`.
    pub endpoint_id: i32,
    /// The ZonePort (UDP); the TCP port is `udp_port + tcp.port_offset`.
    pub udp_port: u16,
    /// The zone (`content.zone_definition.zone_id`, its main number).
    pub zone_id: i32,
    /// The channel of the zone (K113 Q2: channel n is wire zone number `zone_id + n - 1`).
    pub channel: u16,
}

/// The zone endpoints of the development rows (K113 Q6). Rise's ZonePort is the zone number and
/// the TCP port that plus 20000 (`docs/data/tables/zone_definition.md` decision 3, spec 7.2);
/// channel n of zone M has its own port pair, M + n - 1 (K113 Q2, K119 (1)).
pub const DEVELOPMENT_ZONES: [DevelopmentZone; 5] = [
    // Dorion channel 1: UDP 7000 / TCP 27000 (official, spec 7.2).
    DevelopmentZone {
        endpoint_id: 1,
        udp_port: 7000,
        zone_id: 7000,
        channel: 1,
    },
    // Dorion channel 2: wire zone number 7001 on TCP 27001 (official session 2).
    DevelopmentZone {
        endpoint_id: 2,
        udp_port: 7001,
        zone_id: 7000,
        channel: 2,
    },
    // Lunaskar Kingdom: zone 2000 on TCP 22000 (official session 2, "Lunaskar Kingdom 1").
    DevelopmentZone {
        endpoint_id: 3,
        udp_port: 2000,
        zone_id: 2000,
        channel: 1,
    },
    // Protean Kingdom: zone 1000 on TCP 21000 (the ZonePort rule; no official Protean session was
    // recorded: guessed, docs/phase-2/guessed-values.md).
    DevelopmentZone {
        endpoint_id: 4,
        udp_port: 1000,
        zone_id: 1000,
        channel: 1,
    },
    // Death Valley: zone 6000 on TCP 26000 (proxy captures, docs/data/tables/zone_definition.md).
    DevelopmentZone {
        endpoint_id: 5,
        udp_port: 6000,
        zone_id: 6000,
        channel: 1,
    },
];
/// Open TCP connections of the zone endpoint: `ro_game::zone::EndpointLimits::default()`
/// `tcp_max_connections` (guessed, docs/phase-1/guessed-values.md).
pub const ZONE_MAX_CONNECTIONS: u32 = 4096;

/// A port fact as `u16`; out of range fails the build.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "range checked by the assert above the cast"
)]
const fn fact_port(value: i64) -> u16 {
    assert!(
        value > 0 && value <= u16::MAX as i64,
        "port fact out of range"
    );
    value as u16
}

/// The listeners of the development row: service, port (catalog `socketio.*.port` for the side
/// services), bind order within the service.
const LISTENERS: [(ListenerService, u16, i32); 9] = [
    (ListenerService::LoginTls, LOGIN_TLS_PORT, 0),
    (ListenerService::LoginDev, LOGIN_DEV_PORT, 0),
    (
        ListenerService::ChatAuction,
        fact_port(facts::SOCKETIO_CHAT_PORT),
        0,
    ),
    (
        ListenerService::ChatAuction,
        fact_port(facts::SOCKETIO_CHAT_PORT_ALT),
        1,
    ),
    (
        ListenerService::Clan,
        fact_port(facts::SOCKETIO_CLAN_PORT),
        0,
    ),
    (
        ListenerService::Clan,
        fact_port(facts::SOCKETIO_CLAN_PORT_ALT),
        1,
    ),
    (
        ListenerService::ClanHttp,
        fact_port(facts::SOCKETIO_CLAN_HTTP_PORT),
        0,
    ),
    (
        ListenerService::Subevent,
        fact_port(facts::SOCKETIO_SUBEVENT_PORT),
        0,
    ),
    (
        ListenerService::GameEvents,
        fact_port(facts::SOCKETIO_GAME_EVENTS_PORT),
        0,
    ),
];

/// The development row set: every listener and the zone endpoints of [`DEVELOPMENT_ZONES`] on
/// 127.0.0.1, advertised addresses 127.0.0.1 (zones) and the catalog hosts (side services).
pub fn development_game_server() -> NewGameServer {
    let loopback = IpAddr::V4(Ipv4Addr::LOCALHOST);
    NewGameServer {
        server: GameServerRow {
            id: DEVELOPMENT_SERVER_ID,
            name: DEVELOPMENT_SERVER_NAME.to_owned(),
            shard_name: DEVELOPMENT_SERVER_NAME.to_owned(),
            state: GameServerState::Open,
            sort_order: 0,
            lan_public_ip: None,
        },
        listeners: LISTENERS
            .iter()
            .map(|&(service, port, sort_order)| NewListener {
                service,
                listen_ip: loopback,
                port,
                advertised_host: None,
                tls: service.uses_tls(),
                // production refuses an enabled plain-HTTP listener
                enabled: service != ListenerService::LoginDev,
                sort_order,
            })
            .collect(),
        zone_endpoints: DEVELOPMENT_ZONES
            .iter()
            .map(|zone| ZoneEndpointRow {
                endpoint_id: zone.endpoint_id,
                listen_ip: loopback,
                advertised_ip: loopback,
                udp_port: zone.udp_port,
                max_connections: ZONE_MAX_CONNECTIONS,
                enabled: true,
                zones: vec![EndpointZone {
                    zone_id: zone.zone_id,
                    channel: zone.channel,
                }],
            })
            .collect(),
    }
}

/// Writes [`development_game_server`] when `game.game_server` has no row; `Ok(true)` when it did.
/// An existing row set, changed or not, is never touched.
///
/// # Errors
/// A failed statement; nothing is written then.
pub async fn seed_game_server(pool: &PgPool) -> Result<bool, DbError> {
    PgGameServerRepo::new(pool.clone())
        .insert_if_empty(&development_game_server())
        .await
}

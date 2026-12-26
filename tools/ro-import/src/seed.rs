//! The development row set of the game-server tables (decision K116): server 1 "Rizeonline" with
//! every listener and its zone endpoints on loopback, today's ports and loopback advertised
//! addresses, and the Phase 2 zones (K113 Q6, Task 24): Dorion channels 1 and 2, Lunaskar,
//! Protean and Death Valley, and since Phase 5 Haddar, Hagard, Narungard, Arden Valley and Narun Tower (K219),
//! one endpoint each
//! ([`DEVELOPMENT_ZONES`]). The official server runs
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

/// The zone endpoints of the development rows (K113 Q6, K219). Rise's ZonePort is the zone number and
/// the TCP port that plus 20000 (`docs/data/tables/zone_definition.md` decision 3, spec 7.2);
/// channel n of zone M has its own port pair, M + n - 1 (K113 Q2, K119 (1)).
pub const DEVELOPMENT_ZONES: [DevelopmentZone; 27] = [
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
    // Haddar Lighlands: zone 3000 on TCP 23000 (official session of 2026-12-12, K190).
    DevelopmentZone {
        endpoint_id: 6,
        udp_port: 3000,
        zone_id: 3000,
        channel: 1,
    },
    // Hagard Castle: zone 4000 (the client's gate table, verified) on TCP 24000 (the ZonePort rule;
    // never recorded: guessed, docs/phase-3/guessed-values.md).
    DevelopmentZone {
        endpoint_id: 7,
        udp_port: 4000,
        zone_id: 4000,
        channel: 1,
    },
    // Narungard: zone 5000 (the client's gate table and the level, verified) on TCP 25000 (the ZonePort rule; never
    // recorded: guessed). Phase 5 Task 5b, package 1.
    DevelopmentZone {
        endpoint_id: 8,
        udp_port: 5000,
        zone_id: 5000,
        channel: 1,
    },
    // Arden Valley: zone 3500 (the client's gate table and the level, verified) on TCP 23500 (the ZonePort rule;
    // never recorded: guessed). No gate leads there: a GM's way in only. Phase 5 Task 5b, package 2.
    DevelopmentZone {
        endpoint_id: 9,
        udp_port: 3500,
        zone_id: 3500,
        channel: 1,
    },
    // Narun Tower: zone 19000 (the client's gate table, verified) on TCP 39000 (the ZonePort rule; never
    // recorded: guessed).
    DevelopmentZone {
        endpoint_id: 10,
        udp_port: 19000,
        zone_id: 19000,
        channel: 1,
    },
    // The closed zones of Phase 5 Task 5b, packages 0 to 2, with their entry closed (content 0310) like the
    // dungeons and arenas below (K271 (2), development and production): Exile Island 5500 on TCP 25500 (Phase 8
    // Q15) and Sevenfold 7500 on TCP 27500 (Phase 7). Ports by the ZonePort rule, never recorded: guessed.
    DevelopmentZone {
        endpoint_id: 11,
        udp_port: 5500,
        zone_id: 5500,
        channel: 1,
    },
    DevelopmentZone {
        endpoint_id: 12,
        udp_port: 7500,
        zone_id: 7500,
        channel: 1,
    },
    // The zones of Phase 5 Task 5b, packages 3 and 4: the dungeons and the event arenas, with their entry closed
    // (content.zone_entry_closed, content 0310): only a GM goes in until their Phase 7 task. Production serves them
    // too (K271; its SQL in docs/tools/game-servers.md). Ports by the ZonePort rule, never recorded: guessed
    // (docs/phase-3/guessed-values.md).
    // Titan's Arena: zone 2500 on TCP 22500.
    DevelopmentZone {
        endpoint_id: 20,
        udp_port: 2500,
        zone_id: 2500,
        channel: 1,
    },
    // Clan Boss: zone 8000 on TCP 28000.
    DevelopmentZone {
        endpoint_id: 21,
        udp_port: 8000,
        zone_id: 8000,
        channel: 1,
    },
    // Svaland: zone 8500 on TCP 28500.
    DevelopmentZone {
        endpoint_id: 22,
        udp_port: 8500,
        zone_id: 8500,
        channel: 1,
    },
    // Kaleb's Dungeon: zone 9000 on TCP 29000.
    DevelopmentZone {
        endpoint_id: 23,
        udp_port: 9000,
        zone_id: 9000,
        channel: 1,
    },
    // Land of Despair: zone 15000 on TCP 35000, on its guessed level L_SoloDungeon (K316, content 0550; until then the
    // level's own number 16000 on TCP 36000).
    DevelopmentZone {
        endpoint_id: 24,
        udp_port: 15000,
        zone_id: 15000,
        channel: 1,
    },
    // Arachne's Den: zone 16500 on TCP 36500.
    DevelopmentZone {
        endpoint_id: 25,
        udp_port: 16500,
        zone_id: 16500,
        channel: 1,
    },
    // Darkness Cavern: zone 17000 on TCP 37000.
    DevelopmentZone {
        endpoint_id: 26,
        udp_port: 17000,
        zone_id: 17000,
        channel: 1,
    },
    // Abandoners Cave: zone 17500 on TCP 37500.
    DevelopmentZone {
        endpoint_id: 27,
        udp_port: 17500,
        zone_id: 17500,
        channel: 1,
    },
    // Crystal Fortress: zone 10000 on TCP 30000.
    DevelopmentZone {
        endpoint_id: 28,
        udp_port: 10000,
        zone_id: 10000,
        channel: 1,
    },
    // Mount Race: zone 11000 on TCP 31000.
    DevelopmentZone {
        endpoint_id: 29,
        udp_port: 11000,
        zone_id: 11000,
        channel: 1,
    },
    // Inferno Temple: zone 12000 on TCP 32000.
    DevelopmentZone {
        endpoint_id: 30,
        udp_port: 12000,
        zone_id: 12000,
        channel: 1,
    },
    // 8v8 Arena: zone 13000 on TCP 33000.
    DevelopmentZone {
        endpoint_id: 31,
        udp_port: 13000,
        zone_id: 13000,
        channel: 1,
    },
    // Death Match (L_DeathMatch): zone 18000 on TCP 38000.
    DevelopmentZone {
        endpoint_id: 32,
        udp_port: 18000,
        zone_id: 18000,
        channel: 1,
    },
    // Dragon's Lair: zone 15500 on TCP 35500, on its guessed level L_ClanDungeon (K316, content 0550; flagged until the
    // RE peer names the shared group host).
    DevelopmentZone {
        endpoint_id: 33,
        udp_port: 15500,
        zone_id: 15500,
        channel: 1,
    },
    // Snowball War: zone 18501 "SnowWar" on TCP 38501, its row channel 6 as the official recording tells the client
    // (K349, RE 76f35af1e; content 0553, game 0546).
    DevelopmentZone {
        endpoint_id: 34,
        udp_port: 18501,
        zone_id: 18501,
        channel: 6,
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
            // K374: the development server offers the list of its own number.
            crafting_recipe_list: None,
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

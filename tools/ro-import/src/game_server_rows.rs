//! `ro-import game-server-rows`: the game-server rows of a TOML file (decision K116,
//! docs/tools/game-servers.md). Written only into an empty `game.game_server`, or with `replace`
//! over every row of the file's server id (its listeners, zone endpoints and channels). Used for a
//! production server's first rows and by the acceptance scripts, which boot on free ports of a
//! scratch database. The file holds no secret (R-SEC-1).
//!
//! ```toml
//! [server]
//! id = 1
//! name = "Rizeonline"
//! shard_name = "Rizeonline"
//! # state = "open", sort_order = 0, lan_public_ip = "203.0.113.6",
//! # crafting_recipe_list = 4 (optional; absent: the server's own id, K374)
//!
//! [[listener]]
//! service = "login_tls"      # login_tls, login_dev, chat_auction, clan, clan_http, subevent, game_events
//! listen_ip = "0.0.0.0"
//! port = 443
//! # advertised_host = "...", enabled = true, sort_order = 0 (optional); tls follows the service
//!
//! [[zone_endpoint]]
//! endpoint_id = 1
//! listen_ip = "0.0.0.0"
//! advertised_ip = "192.168.1.103"
//! udp_port = 7000
//! channels = [{ zone_id = 7000, channel = 1 }]
//! # max_connections = 4096, enabled = true (optional)
//! ```

use std::net::IpAddr;

use ro_db::{
    DbError, EndpointZone, GameServerRow, GameServerState, ListenerService, NewGameServer,
    NewListener, PgGameServerRepo, PgPool, ReplacedRows, ZoneEndpointRow,
};
use serde::Deserialize;

use crate::seed::ZONE_MAX_CONNECTIONS;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RowsFile {
    server: ServerSection,
    #[serde(default)]
    listener: Vec<ListenerSection>,
    #[serde(default)]
    zone_endpoint: Vec<EndpointSection>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ServerSection {
    id: i32,
    name: String,
    shard_name: String,
    #[serde(default)]
    state: Option<String>,
    #[serde(default)]
    sort_order: i32,
    #[serde(default)]
    lan_public_ip: Option<IpAddr>,
    /// `game.game_server.crafting_recipe_list` (K374); absent: NULL, the server's own id.
    #[serde(default)]
    crafting_recipe_list: Option<i16>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListenerSection {
    service: String,
    listen_ip: IpAddr,
    port: u16,
    #[serde(default)]
    advertised_host: Option<String>,
    #[serde(default)]
    enabled: Option<bool>,
    #[serde(default)]
    sort_order: i32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EndpointSection {
    endpoint_id: i32,
    listen_ip: IpAddr,
    advertised_ip: IpAddr,
    udp_port: u16,
    #[serde(default)]
    max_connections: Option<u32>,
    #[serde(default)]
    enabled: Option<bool>,
    channels: Vec<ChannelSection>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChannelSection {
    zone_id: i32,
    channel: u16,
}

/// The rows of a game-server file. Missing optional keys take the defaults of the module
/// documentation; `tls` always follows the service.
///
/// # Errors
/// Malformed TOML, an unknown key, an unknown service or state; the message names the key.
pub fn parse_rows(text: &str) -> Result<NewGameServer, String> {
    let file: RowsFile = toml::from_str(text).map_err(|e| e.to_string())?;
    let state = match file.server.state.as_deref() {
        None => GameServerState::Open,
        Some(text) => text
            .parse()
            .map_err(|()| format!("server.state {text:?} is not \"open\" or \"closed\""))?,
    };
    let listeners = file
        .listener
        .into_iter()
        .map(|l| {
            let service: ListenerService = l
                .service
                .parse()
                .map_err(|()| format!("listener.service {:?} is not a service", l.service))?;
            Ok(NewListener {
                service,
                listen_ip: l.listen_ip,
                port: l.port,
                advertised_host: l.advertised_host,
                tls: service.uses_tls(),
                enabled: l.enabled.unwrap_or(true),
                sort_order: l.sort_order,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let zone_endpoints = file
        .zone_endpoint
        .into_iter()
        .map(|e| ZoneEndpointRow {
            endpoint_id: e.endpoint_id,
            listen_ip: e.listen_ip,
            advertised_ip: e.advertised_ip,
            udp_port: e.udp_port,
            max_connections: e.max_connections.unwrap_or(ZONE_MAX_CONNECTIONS),
            enabled: e.enabled.unwrap_or(true),
            zones: e
                .channels
                .into_iter()
                .map(|c| EndpointZone {
                    zone_id: c.zone_id,
                    channel: c.channel,
                })
                .collect(),
        })
        .collect();
    Ok(NewGameServer {
        server: GameServerRow {
            id: file.server.id,
            name: file.server.name,
            shard_name: file.server.shard_name,
            state,
            sort_order: file.server.sort_order,
            lan_public_ip: file.server.lan_public_ip,
            crafting_recipe_list: file.server.crafting_recipe_list,
        },
        listeners,
        zone_endpoints,
    })
}

/// What [`write_rows`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Written {
    /// The rows went into an empty `game.game_server`.
    Inserted,
    /// Rows exist and `replace` was not asked for: nothing written.
    RowsExist,
    /// The rows of the server id were replaced; these were deleted first (G-Q-65: the tool
    /// prints them, so an operator sees what a replace overwrote).
    Replaced(ReplacedRows),
}

/// Writes `rows`: with `replace` over the rows of their server id, otherwise only into an empty
/// `game.game_server`.
///
/// # Errors
/// A failed statement (a row the table checks refuse); nothing is written then.
pub async fn write_rows(
    pool: &PgPool,
    rows: &NewGameServer,
    replace: bool,
) -> Result<Written, DbError> {
    let repo = PgGameServerRepo::new(pool.clone());
    if replace {
        Ok(Written::Replaced(repo.replace(rows).await?))
    } else if repo.insert_if_empty(rows).await? {
        Ok(Written::Inserted)
    } else {
        Ok(Written::RowsExist)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "test code")]
    use super::*;

    #[test]
    fn a_rows_file_parses_with_its_defaults() {
        let rows = parse_rows(
            r#"
            [server]
            id = 2
            name = "Second"
            shard_name = "Shard"
            lan_public_ip = "203.0.113.6"
            crafting_recipe_list = 4
            [[listener]]
            service = "game_events"
            listen_ip = "0.0.0.0"
            port = 3492
            [[listener]]
            service = "login_dev"
            listen_ip = "127.0.0.1"
            port = 9200
            enabled = false
            [[zone_endpoint]]
            endpoint_id = 1
            listen_ip = "0.0.0.0"
            advertised_ip = "192.168.1.103"
            udp_port = 7000
            channels = [{ zone_id = 7000, channel = 1 }, { zone_id = 2000, channel = 1 }]
            "#,
        )
        .unwrap();
        assert_eq!(rows.server.id, 2);
        assert_eq!(rows.server.state, GameServerState::Open);
        assert_eq!(
            rows.server.lan_public_ip,
            Some("203.0.113.6".parse().unwrap())
        );
        assert_eq!(rows.server.crafting_recipe_list, Some(4));
        assert_eq!(rows.listeners.len(), 2);
        assert!(!rows.listeners[0].tls, "game events are plain (K94 P11)");
        assert!(rows.listeners[0].enabled);
        assert!(!rows.listeners[1].enabled);
        let endpoint = &rows.zone_endpoints[0];
        assert_eq!(endpoint.max_connections, ZONE_MAX_CONNECTIONS);
        assert_eq!(endpoint.zones.len(), 2);
        assert_eq!(
            endpoint.zones[1],
            EndpointZone {
                zone_id: 2000,
                channel: 1
            }
        );
    }

    #[test]
    fn unknown_keys_services_and_states_are_refused() {
        let base = "[server]\nid = 1\nname = \"n\"\nshard_name = \"s\"\n";
        for (extra, part) in [
            ("tls = true\n", "unknown field"),
            ("state = \"maybe\"\n", "server.state"),
            (
                "[[listener]]\nservice = \"chat\"\nlisten_ip = \"127.0.0.1\"\nport = 1\n",
                "listener.service",
            ),
            (
                "[[listener]]\nservice = \"clan\"\nlisten_ip = \"127.0.0.1\"\nport = 1\ntls = false\n",
                "unknown field",
            ),
        ] {
            let error = parse_rows(&format!("{base}{extra}")).err().unwrap();
            assert!(error.contains(part), "{extra}: {error}");
        }
    }
}

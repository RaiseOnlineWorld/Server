//! The network data of the game server this process runs (decision K116): the rows of
//! `game.game_server` and its listeners, zone endpoints and channels, loaded once at boot before
//! any listener binds, checked here and turned into what the login API, the side services and the
//! zone endpoints bind. The same checks guard the admin commands that change the rows
//! ([`validate_network`]); a change applies at the next start.
//!
//! The rules (moved from the config checks of Phase 1, same messages, now naming the row):
//! - one enabled `login_tls` listener; at most one `login_dev` listener, loopback only and never
//!   enabled in production (plain HTTP carries passwords);
//! - at least one enabled `chat_auction` and `clan` listener (the zone announces both in s2c 0x35)
//!   and at least one enabled zone endpoint;
//! - `tls` matches the service (the client speaks plain HTTP to `login_dev` and plain WebSocket to
//!   `game_events`, TLS to every other service);
//! - at most one `account_panel` listener (Phase 8 Task 12), with TLS unless it listens on loopback:
//!   it carries the players' passwords;
//! - an advertised host only where the client is given one: the first enabled `clan` row (the host
//!   of the s2c 0x35 clan URL); a host name or an address a client can reach. `chat_auction` keeps
//!   the catalog hosts (chat and auction share its listeners and are told apart by the `Host`
//!   header); every other service has its host built into the client;
//! - no TCP port twice over every enabled listener and every zone endpoint's TCP port, and no zone
//!   UDP port twice, whatever the address (the wildcard address covers every specific one; port 0,
//!   system-chosen, may repeat);
//! - zone endpoints: unique ids, at least one channel, UDP port not 0 and its TCP partner
//!   (`udp_port + tcp.port_offset`) not above 65535, and an advertised IPv4 address a client can
//!   reach: never unspecified; in production neither a documentation address nor loopback unless
//!   the endpoint itself only listens on loopback;
//! - channels (K113 Q2): the enabled channels of a zone are 1..=n without a gap, each on one
//!   endpoint, so disabling an endpoint never renumbers the channels of the others (a zone of one row may
//!   name another channel: a room zone's, K349, [`check_lone_channels`]); every channel's
//!   wire zone number (`zone + channel - 1`) fits and is unique: it is neither another channel's nor
//!   the number of another zone the rows serve (K119 (1));
//! - the server's `lan_public_ip` (the pre-login ticket's `ip` claim for a peer inside the LAN,
//!   Task 42) is neither unspecified nor loopback: it names the LAN's address on the internet.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::net::{IpAddr, SocketAddr};
use std::num::NonZeroUsize;

use ro_db::{
    GameServerNetwork, GameServerRow, GameServerState, ListenerRow, ListenerService,
    ZoneEndpointRow,
};
use ro_game::world::{ChannelKey, ChannelNo, EndpointId};
use ro_game::zone::ZoneEndpointConfig;
use ro_login::ListedServer;
use ro_protocol::facts;
use ro_social::SocialConfig;
use ro_util::ZoneId;
use ro_util::source_limit::Sources;

use crate::config::{ChannelCapacity, LimitsSection, Mode, ZoneEndpointLimits};

/// Longest host name (RFC 1035: 253 characters in text form); also the table's check.
const MAX_HOST_LEN: usize = 253;

/// Why a game server's rows cannot run: the message names the server, the row and the rule.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("game server {server_id}: {message}")]
pub struct NetworkError {
    /// The `game_server_id` of the rows.
    pub server_id: i32,
    /// The rule broken, naming the row.
    pub message: String,
}

/// One instance to start: channel `channel` of `zone` on `endpoint`. The zone number the client
/// is sent for it is `zone + channel - 1` (K113 Q2; used from Phase 2 Task 17 on).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlannedChannel {
    pub endpoint: EndpointId,
    pub zone: ZoneId,
    pub channel: u16,
}

/// What this process binds and announces, built from its game-server rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Network {
    /// The `game_server_id` this process runs (the config key `server_id`).
    pub server_id: i32,
    /// The login API's TLS listener.
    pub login_bind: SocketAddr,
    /// The login API's plain-HTTP development listener.
    pub login_dev_bind: Option<SocketAddr>,
    /// The account web panel's listener and whether it speaks TLS; `None`: there is no panel.
    pub panel: Option<(SocketAddr, bool)>,
    /// The side services' listeners, shard name and connection cap.
    pub social: SocialConfig,
    /// The host of the clan URL the zone announces in s2c 0x35: the first clan listener's
    /// advertised host, else the catalog host `socketio.clan.host`.
    pub clan_host: String,
    /// The enabled zone endpoints, in endpoint-id order.
    pub zone_endpoints: Vec<ZoneEndpointConfig>,
    /// The instances to start, ordered by zone, then channel; each keeps its row's channel number.
    pub channels: Vec<PlannedChannel>,
    /// The `/servers` entries: this process's own row while it is open. `/characters` and
    /// `/create-character` serve only this process's `server_id`, so another open row would be a
    /// server the client could pick and never enter.
    pub listed: Vec<ListedServer>,
    /// `ro_login::LoginConfig::lan_public_ip`: the server row's `lan_public_ip` (Task 42, guessed).
    pub lan_public_ip: Option<IpAddr>,
    /// The server row's `crafting_recipe_list` (K374): the number whose crafting recipe list this server
    /// offers; `None`: its own `server_id` (`ro_game::server_number::ServerNumber::recipe_list`).
    pub crafting_recipe_list: Option<i16>,
}

impl Network {
    /// Applies the limits per client address of `[limits]` to the zone endpoints and the side services
    /// (Phase 8 Task 4); the login takes its own from the same section.
    ///
    /// # Errors
    /// A text of `trusted_test_sources` that is no network.
    pub fn limit_addresses(&mut self, limits: &LimitsSection) -> anyhow::Result<()> {
        let sources = limits.sources()?;
        let players = limits.players_per_address;
        self.social.players_per_address = usize::try_from(players.get()).unwrap_or(usize::MAX);
        self.social.sources = sources.clone();
        for endpoint in &mut self.zone_endpoints {
            endpoint.limits.players_per_address = players;
            endpoint.sources = sources.clone();
        }
        Ok(())
    }
}

/// Checks the rows of one game server against every rule of the module documentation.
///
/// # Errors
/// The first rule broken.
pub fn validate_network(rows: &GameServerNetwork, mode: Mode) -> Result<(), NetworkError> {
    let fail = |message: String| NetworkError {
        server_id: rows.server.id,
        message,
    };
    // An IPv4-mapped address is checked as the IPv4 address it maps (G-Q-65).
    if let Some(ip) = rows.server.lan_public_ip
        && (ip.to_canonical().is_unspecified() || ip.to_canonical().is_loopback())
    {
        return Err(fail(format!(
            "lan_public_ip {ip} is unspecified or loopback: it names the LAN's public address (the pre-login ticket's ip claim, Task 42)"
        )));
    }
    let enabled: Vec<&ListenerRow> = rows.listeners.iter().filter(|l| l.enabled).collect();
    let first_clan = enabled
        .iter()
        .find(|l| l.service == ListenerService::Clan)
        .map(|l| l.id);
    for listener in &enabled {
        validate_listener(listener, first_clan, mode).map_err(fail)?;
    }
    for service in [
        ListenerService::LoginTls,
        ListenerService::ChatAuction,
        ListenerService::Clan,
    ] {
        if !enabled.iter().any(|l| l.service == service) {
            return Err(fail(format!(
                "no enabled {} listener ({}); add one (docs/phase-2/two-pc-setup.md)",
                service.as_str(),
                required_because(service)
            )));
        }
    }
    for service in [
        ListenerService::LoginTls,
        ListenerService::LoginDev,
        ListenerService::AccountPanel,
    ] {
        let rows_of: Vec<i64> = enabled
            .iter()
            .filter(|l| l.service == service)
            .map(|l| l.id)
            .collect();
        if rows_of.len() > 1 {
            return Err(fail(format!(
                "{} enabled {} listeners {rows_of:?}: the service takes one",
                rows_of.len(),
                service.as_str()
            )));
        }
    }
    validate_zone_endpoints(rows, mode).map_err(fail)?;
    validate_ports(&enabled, rows).map_err(fail)?;
    validate_channels(rows).map_err(fail)
}

/// Why a service must have a listener.
const fn required_because(service: ListenerService) -> &'static str {
    match service {
        ListenerService::LoginTls => "the login API",
        ListenerService::ChatAuction | ListenerService::Clan => "the zone announces it in s2c 0x35",
        _ => "",
    }
}

/// Whether the client speaks TLS to `service`.
pub const fn service_uses_tls(service: ListenerService) -> bool {
    service.uses_tls()
}

/// Which listener's advertised host reaches the client: only the first enabled `clan` row (the
/// clan URL of s2c 0x35). `None`: the listener may carry one; otherwise the reason it may not.
fn advertised_host_refusal(listener: &ListenerRow, first_clan: Option<i64>) -> Option<String> {
    match listener.service {
        ListenerService::Clan if Some(listener.id) == first_clan => None,
        ListenerService::Clan => Some(format!(
            "only the first enabled clan listener's advertised host reaches the client (listener {}, the s2c 0x35 clan URL)",
            first_clan.unwrap_or_default()
        )),
        ListenerService::ChatAuction => Some(format!(
            "chat and auction share these listeners and are told apart by their catalog hosts ({} / {}); point those names at the server instead (docs/phase-2/two-pc-setup.md)",
            facts::SOCKETIO_CHAT_HOST,
            facts::SOCKETIO_AUCTION_HOST
        )),
        ListenerService::AccountPanel => Some(
            "the panel's address is `[panel] origin` of the configuration".to_owned(),
        ),
        _ => Some(
            "the client has this service's host built in and is never sent one; point the host name at the server instead (docs/phase-2/two-pc-setup.md)"
                .to_owned(),
        ),
    }
}

fn validate_listener(
    listener: &ListenerRow,
    first_clan: Option<i64>,
    mode: Mode,
) -> Result<(), String> {
    let name = || format!("listener {} ({})", listener.id, listener.service.as_str());
    let expected = service_uses_tls(listener.service);
    let may_be_plain = listener.service == ListenerService::AccountPanel
        && listener.listen_ip.to_canonical().is_loopback();
    if listener.tls != expected && !may_be_plain {
        return Err(format!(
            "{}: tls must be {expected}: the client speaks {} to this service",
            name(),
            if expected {
                "TLS"
            } else {
                "plain HTTP/WebSocket"
            }
        ));
    }
    if listener.service == ListenerService::LoginDev {
        let addr = SocketAddr::new(listener.listen_ip, listener.port);
        if mode == Mode::Production {
            return Err(format!(
                "{}: {addr} is enabled in production: the plain-HTTP listener is for development only",
                name()
            ));
        }
        if !listener.listen_ip.to_canonical().is_loopback() {
            return Err(format!(
                "{}: {addr} is not a loopback address (plain HTTP carries passwords)",
                name()
            ));
        }
    }
    if let Some(host) = &listener.advertised_host {
        if let Some(why) = advertised_host_refusal(listener, first_clan) {
            return Err(format!(
                "{}: advertised_host must stay empty: {why}",
                name()
            ));
        }
        validate_host(host).map_err(|why| format!("{}: advertised_host {host:?} {why}", name()))?;
    }
    Ok(())
}

/// A host name (letters, digits, `-` and `.`, labels of 1 to 63 characters) or an address that is
/// not unspecified.
fn validate_host(host: &str) -> Result<(), &'static str> {
    if let Ok(ip) = host.parse::<IpAddr>() {
        // `::ffff:0.0.0.0` is the unspecified IPv4 address too (G-Q-65).
        if ip.to_canonical().is_unspecified() {
            return Err("is unspecified: clients cannot connect to it");
        }
        return Ok(());
    }
    let labels_ok = host.split('.').all(|label| {
        (1..=63).contains(&label.len())
            && label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            && !label.starts_with('-')
            && !label.ends_with('-')
    });
    if host.is_empty() || host.len() > MAX_HOST_LEN || !labels_ok {
        return Err("is neither an IP address nor a host name");
    }
    Ok(())
}

/// No TCP port twice over every enabled listener and every enabled zone endpoint's TCP port, and
/// no zone UDP port twice; whatever the address, since the wildcard address covers every specific
/// one. Port 0 may repeat. Runs after [`validate_zone_endpoints`] (the TCP partners exist).
fn validate_ports(enabled: &[&ListenerRow], rows: &GameServerNetwork) -> Result<(), String> {
    let mut tcp: Vec<(u16, String)> = Vec::new();
    let mut claim = |port: u16, owner: String| -> Result<(), String> {
        if port == 0 {
            return Ok(());
        }
        if let Some((_, first)) = tcp.iter().find(|(p, _)| *p == port) {
            return Err(format!(
                "port {port} is configured for both {first} and {owner}"
            ));
        }
        tcp.push((port, owner));
        Ok(())
    };
    for listener in enabled {
        claim(
            listener.port,
            format!("listener {} ({})", listener.id, listener.service.as_str()),
        )?;
    }
    let mut udp = HashSet::new();
    for endpoint in rows.zone_endpoints.iter().filter(|e| e.enabled) {
        let id = endpoint.endpoint_id;
        if !udp.insert(endpoint.udp_port) {
            return Err(format!(
                "zone endpoint {id}: udp port {} is configured twice",
                endpoint.udp_port
            ));
        }
        if let Some(port) = tcp_port(endpoint.udp_port) {
            claim(port, format!("zone endpoint {id} (tcp)"))?;
        }
    }
    Ok(())
}

fn validate_zone_endpoints(rows: &GameServerNetwork, mode: Mode) -> Result<(), String> {
    let mut ids = HashSet::new();
    let mut any = false;
    for endpoint in rows.zone_endpoints.iter().filter(|e| e.enabled) {
        any = true;
        let id = endpoint.endpoint_id;
        if !ids.insert(id) {
            return Err(format!("zone endpoint {id} is configured twice"));
        }
        if endpoint.zones.is_empty() {
            return Err(format!(
                "zone endpoint {id} serves no zone (game_server_endpoint_zone has no row)"
            ));
        }
        // A provisional (negative) zone number is never served and never sent (Phase 5 Task 5b); the
        // database refuses it and 0 already (game_server_endpoint_zone_zone_id_check), a row file does not.
        if let Some(zone) = endpoint.zones.iter().find(|z| z.zone_id <= 0) {
            return Err(format!(
                "zone endpoint {id}: zone {} is no zone a client can be sent to (a provisional number is never served)",
                zone.zone_id
            ));
        }
        // The TCP port is derived from the UDP port; port 0 (system-chosen) would bind the fixed
        // TCP port `tcp.port_offset` and could not be announced.
        if endpoint.udp_port == 0 {
            return Err(format!("zone endpoint {id}: udp_port must not be 0"));
        }
        if tcp_port(endpoint.udp_port).is_none() {
            return Err(format!(
                "zone endpoint {id}: udp_port {} + tcp.port_offset {} is above 65535",
                endpoint.udp_port,
                facts::TCP_PORT_OFFSET
            ));
        }
        validate_advertised_ip(id, endpoint.advertised_ip, endpoint.listen_ip, mode)?;
    }
    if !any {
        return Err(
            "no enabled zone endpoint: no instance could be started; add one (docs/phase-2/two-pc-setup.md)"
                .to_owned(),
        );
    }
    Ok(())
}

/// The enabled channels of every zone are 1..=n, each on one endpoint (K113 Q2); a zone of one row may name
/// another channel (K349, checked against the room zones by `plan_instances`).
fn validate_channels(rows: &GameServerNetwork) -> Result<(), String> {
    let mut zones: BTreeMap<i32, BTreeMap<u16, i32>> = BTreeMap::new();
    for endpoint in rows.zone_endpoints.iter().filter(|e| e.enabled) {
        for zone in &endpoint.zones {
            let channels = zones.entry(zone.zone_id).or_default();
            if let Some(first) = channels.insert(zone.channel, endpoint.endpoint_id) {
                return Err(format!(
                    "zone {} channel {} is served by both zone endpoint {first} and zone endpoint {}",
                    zone.zone_id, zone.channel, endpoint.endpoint_id
                ));
            }
        }
    }
    // K119 (1): the wire zone number of channel n of zone M is M + n - 1; no two channels may share
    // one (channel 1 of a zone has the zone's own number, so this also refuses a channel numbered
    // like another zone served here).
    let mut wire: BTreeMap<i64, (i32, u16)> = BTreeMap::new();
    for (zone, channels) in &zones {
        for &channel in channels.keys() {
            let number = i64::from(*zone) + i64::from(channel) - 1;
            if i32::try_from(number).is_err() {
                return Err(format!(
                    "zone {zone} channel {channel}: its wire zone number {number} (zone + channel - 1, K113 Q2) does not fit"
                ));
            }
            if let Some((other_zone, other_channel)) = wire.insert(number, (*zone, channel)) {
                return Err(format!(
                    "zone {zone} channel {channel} and zone {other_zone} channel {other_channel} share the wire zone number {number} (zone + channel - 1, K113 Q2): a channel may not be numbered like another channel or another zone (K119 (1))"
                ));
            }
        }
    }
    for (zone, channels) in &zones {
        let numbers: BTreeSet<u16> = channels.keys().copied().collect();
        // A zone of one row may name another channel: the rooms of a room zone tell the client their row's
        // channel (K349: the Snowball War's row is channel 6). `plan_instances` refuses such a row for a zone that
        // is no room zone, which only the content knows.
        if numbers.len() == 1 {
            continue;
        }
        if let Some(missing) = (1..=numbers.len())
            .filter_map(|n| u16::try_from(n).ok())
            .find(|n| !numbers.contains(n))
        {
            let served: Vec<u16> = numbers.iter().copied().collect();
            return Err(format!(
                "zone {zone} serves channels {served:?} but not channel {missing}: the enabled channels of a zone are numbered from 1 without a gap (K113 Q2), so a disabled endpoint never renumbers the others"
            ));
        }
    }
    Ok(())
}

/// The seats of every planned channel: its `[[channel_capacity]]` entry, else `default`
/// (`world.instance_capacity`). An entry that names no enabled channel row of the server is
/// refused, so a typo never leaves a channel at the default unnoticed.
///
/// # Errors
/// The message names the entry and the server.
pub fn channel_capacities(
    network: &Network,
    entries: &[ChannelCapacity],
    default: u32,
) -> Result<BTreeMap<(ZoneId, u16), u32>, String> {
    let mut seats: BTreeMap<(ZoneId, u16), u32> = network
        .channels
        .iter()
        .map(|c| ((c.zone, c.channel), default))
        .collect();
    for entry in entries {
        let key = (ZoneId(entry.zone), entry.channel.get());
        match seats.get_mut(&key) {
            Some(slot) => *slot = entry.capacity.get(),
            None => {
                return Err(format!(
                    "channel_capacity zone {} channel {} names no enabled channel row of game server {}: \
                     add the channel's rows (a database seeded before Phase 2 Task 24: \
                     docs/tools/game-servers.md, \"Phase 2 zones in an existing development \
                     database\", or delete the game-server rows and run `ro-import import` again) \
                     or remove the entry",
                    entry.zone, entry.channel, network.server_id
                ));
            }
        }
    }
    Ok(seats)
}

/// Refuses a channel n ≥ 2 whose wire zone number (`zone + n - 1`) is the number of another zone of
/// the content, served or not (K119 (1), spec §8 "Boot checks"): the client would take the channel
/// for that zone. Channel 1's wire number is its zone's own, and collisions among the rows are
/// `validate_network`'s. `is_content_zone` tells whether the content defines a zone number.
///
/// # Errors
/// The refusal, naming the zone, the channel and the colliding number.
pub fn check_channel_wire_numbers(
    network: &Network,
    is_content_zone: impl Fn(ZoneId) -> bool,
) -> Result<(), String> {
    for planned in &network.channels {
        let zone = planned.zone.0;
        let number = ChannelNo::new(planned.channel)
            .ok_or_else(|| format!("zone {zone} has a channel 0"))?;
        if number == ChannelNo::FIRST {
            continue;
        }
        let wire = ChannelKey::new(planned.zone, number)
            .wire_zone_number()
            .ok_or_else(|| format!("zone {zone} channel {number} has no wire zone number"))?;
        if is_content_zone(wire) {
            return Err(format!(
                "zone {zone} channel {number}: its wire zone number {} is the number of another zone of the content (K119 (1))",
                wire.0
            ));
        }
    }
    Ok(())
}

/// A zone served without a channel 1 (one row of another channel, which `validate_network` lets pass) must be a
/// room zone: its rooms tell the client that channel (K349: the Snowball War's row is channel 6). Any other zone
/// keeps its channels 1..=n (K113 Q2).
///
/// # Errors
/// The message names the zone and its channel.
pub fn check_lone_channels(
    network: &Network,
    is_room_zone: impl Fn(ZoneId) -> bool,
) -> Result<(), String> {
    for planned in &network.channels {
        let has_first = network
            .channels
            .iter()
            .any(|other| other.zone == planned.zone && other.channel == ChannelNo::FIRST.get());
        if !has_first && !is_room_zone(planned.zone) {
            return Err(format!(
                "zone {} is served at channel {} without a channel 1: only the row of a room zone may name another channel (K113 Q2, K349)",
                planned.zone.0, planned.channel
            ));
        }
    }
    Ok(())
}

/// `udp_port + tcp.port_offset`, `None` above 65535.
fn tcp_port(udp_port: u16) -> Option<u16> {
    i64::from(udp_port)
        .checked_add(facts::TCP_PORT_OFFSET)
        .and_then(|port| u16::try_from(port).ok())
}

/// The address the login API hands to clients (`ZoneIP`) must be one they can reach: never
/// unspecified, always IPv4 (the catalog's ZoneIP); in production neither a documentation address
/// nor loopback, unless the endpoint itself only listens on loopback.
fn validate_advertised_ip(
    id: i32,
    ip: IpAddr,
    listen_ip: IpAddr,
    mode: Mode,
) -> Result<(), String> {
    if ip.is_unspecified() {
        return Err(format!(
            "zone endpoint {id}: advertised_ip {ip} is unspecified: clients cannot connect to it"
        ));
    }
    if !ip.is_ipv4() {
        return Err(format!(
            "zone endpoint {id}: advertised_ip {ip} is not IPv4: the login API's ZoneIP is an IPv4 address"
        ));
    }
    if mode == Mode::Production {
        if is_documentation(ip) {
            return Err(format!(
                "zone endpoint {id}: advertised_ip {ip} is a documentation address (a placeholder): set the server's public address"
            ));
        }
        if ip.is_loopback() && !listen_ip.is_loopback() {
            return Err(format!(
                "zone endpoint {id}: advertised_ip {ip} is loopback while the endpoint listens on {listen_ip}: remote clients would be sent to themselves"
            ));
        }
    }
    Ok(())
}

/// Whether `ip` lies in a range reserved for documentation (RFC 5737 TEST-NET-1/2/3, RFC 3849).
fn is_documentation(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => matches!(
            v4.octets(),
            [192, 0, 2, _] | [198, 51, 100, _] | [203, 0, 113, _]
        ),
        IpAddr::V6(v6) => matches!(v6.segments(), [0x2001, 0x0db8, ..]),
    }
}

/// The endpoint configuration of an enabled zone endpoint row.
fn endpoint_config(
    endpoint: &ZoneEndpointRow,
    limits: &ZoneEndpointLimits,
) -> Result<ZoneEndpointConfig, String> {
    let id = endpoint.endpoint_id;
    let endpoint_id =
        u32::try_from(id).map_err(|_| format!("zone endpoint {id} is not positive"))?;
    let tcp_max_connections = usize::try_from(endpoint.max_connections)
        .ok()
        .and_then(NonZeroUsize::new)
        .ok_or_else(|| {
            format!(
                "zone endpoint {id}: max_connections {} is not a positive count",
                endpoint.max_connections
            )
        })?;
    // One entry per zone (an endpoint may serve several channels of one zone), in zone order
    // whatever the order the rows were read in (G-Q-65).
    let mut zone_ids: Vec<ZoneId> = endpoint.zones.iter().map(|z| ZoneId(z.zone_id)).collect();
    zone_ids.sort_unstable();
    zone_ids.dedup();
    Ok(ZoneEndpointConfig {
        endpoint: EndpointId(endpoint_id),
        bind_ip: endpoint.listen_ip,
        public_ip: endpoint.advertised_ip,
        udp_port: endpoint.udp_port,
        zone_ids,
        limits: limits.with_connection_cap(tcp_max_connections),
        sources: Sources::default(),
    })
}

/// Checks the rows ([`validate_network`]) and builds what this process binds. `servers` are every
/// row of `game.game_server`; `social_max_connections` and `limits` come from the config
/// (`social.max_connections`, `[zone_endpoint_limits]`).
///
/// # Errors
/// The first rule broken.
pub fn build_network(
    rows: &GameServerNetwork,
    servers: &[GameServerRow],
    mode: Mode,
    social_max_connections: usize,
    limits: &ZoneEndpointLimits,
) -> Result<Network, NetworkError> {
    validate_network(rows, mode)?;
    let fail = |message: String| NetworkError {
        server_id: rows.server.id,
        message,
    };
    let enabled = |service: ListenerService| {
        rows.listeners
            .iter()
            .filter(move |l| l.enabled && l.service == service)
    };
    let addrs = |service: ListenerService| {
        enabled(service)
            .map(|l| SocketAddr::new(l.listen_ip, l.port))
            .collect::<Vec<_>>()
    };
    let login_bind = addrs(ListenerService::LoginTls)
        .first()
        .copied()
        .ok_or_else(|| fail("no enabled login_tls listener".to_owned()))?;
    let login_dev_bind = addrs(ListenerService::LoginDev).first().copied();
    let panel = enabled(ListenerService::AccountPanel)
        .next()
        .map(|l| (SocketAddr::new(l.listen_ip, l.port), l.tls));
    let mut clan = addrs(ListenerService::Clan);
    clan.extend(addrs(ListenerService::ClanHttp));
    let clan_host = enabled(ListenerService::Clan)
        .next()
        .and_then(|l| l.advertised_host.clone())
        .unwrap_or_else(|| facts::SOCKETIO_CLAN_HOST.to_owned());
    let social = SocialConfig {
        chat_auction: addrs(ListenerService::ChatAuction),
        clan,
        subevent: addrs(ListenerService::Subevent),
        game_events: addrs(ListenerService::GameEvents),
        shard_name: rows.server.shard_name.clone(),
        max_connections: social_max_connections,
        players_per_address: ro_social::PLAYERS_PER_ADDRESS,
        sources: Sources::default(),
        chat_limits: ro_social::ChatLimits::DEVELOPMENT,
        // The operator's `RO_CHAT_SALT` (K417), set by the boot from the configuration.
        chat_salt: None,
    };
    let mut zone_endpoints = Vec::new();
    let mut channels = Vec::new();
    for endpoint in rows.zone_endpoints.iter().filter(|e| e.enabled) {
        let config = endpoint_config(endpoint, limits).map_err(fail)?;
        channels.extend(endpoint.zones.iter().map(|zone| PlannedChannel {
            endpoint: config.endpoint,
            zone: ZoneId(zone.zone_id),
            channel: zone.channel,
        }));
        zone_endpoints.push(config);
    }
    channels.sort_by_key(|c| (c.zone.0, c.channel));
    let listed = servers
        .iter()
        .filter(|s| s.id == rows.server.id && s.state == GameServerState::Open)
        .map(|s| ListedServer {
            id: s.id,
            name: s.name.clone(),
        })
        .collect();
    Ok(Network {
        server_id: rows.server.id,
        login_bind,
        login_dev_bind,
        panel,
        social,
        clan_host,
        zone_endpoints,
        channels,
        listed,
        lan_public_ip: rows.server.lan_public_ip,
        crafting_recipe_list: rows.server.crafting_recipe_list,
    })
}

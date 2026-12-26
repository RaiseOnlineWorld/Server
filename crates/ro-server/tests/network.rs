//! The game-server rows a process runs on (decision K116): the boot's checks (moved from the
//! Phase 1 config checks, same rules, now naming the row) and what is built from the rows, plus the
//! argument parsing of the admin commands. Pure: no database, no socket.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use std::num::{NonZeroU32, NonZeroU64, NonZeroUsize};

use ro_db::{
    EndpointZone, GameServerNetwork, GameServerRow, GameServerState, ListenerRow, ListenerService,
    ZoneEndpointRow,
};
use ro_game::world::EndpointId;
use ro_login::ListedServer;
use ro_protocol::facts;
use ro_server::config::{LimitsSection, Mode, ZoneEndpointLimits};
use ro_server::game_server_admin::{
    ListenerEdit, ZoneEndpointEdit, parse_listener_args, parse_zone_endpoint_args,
};
use ro_server::network::{
    Network, NetworkError, PlannedChannel, build_network, service_uses_tls, validate_network,
};
use ro_util::ZoneId;

const LOOPBACK: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);
const ANY: IpAddr = IpAddr::V4(Ipv4Addr::UNSPECIFIED);
const LAN: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 103));
const MAX_CONNECTIONS: usize = 64;

fn zone(zone_id: i32, channel: u16) -> EndpointZone {
    EndpointZone { zone_id, channel }
}

/// [`build_network`] with the default `[zone_endpoint_limits]`.
fn build(
    rows: &GameServerNetwork,
    servers: &[GameServerRow],
    mode: Mode,
) -> Result<Network, NetworkError> {
    build_network(
        rows,
        servers,
        mode,
        MAX_CONNECTIONS,
        &ZoneEndpointLimits::default(),
    )
}

fn server(id: i32, name: &str, state: GameServerState, sort_order: i32) -> GameServerRow {
    GameServerRow {
        id,
        name: name.to_owned(),
        shard_name: format!("{name} shard"),
        state,
        sort_order,
        lan_public_ip: None,
        crafting_recipe_list: None,
    }
}

/// Today's development rows (the seed of `ro-import`, with the LAN zone setup of 2026-12-10).
fn rows() -> GameServerNetwork {
    let mut next_id = 0;
    let mut listener = |service: ListenerService, port: u16, sort_order: i32| {
        next_id += 1;
        ListenerRow {
            id: next_id,
            service,
            listen_ip: LOOPBACK,
            port,
            advertised_host: None,
            tls: service_uses_tls(service),
            enabled: true,
            sort_order,
        }
    };
    GameServerNetwork {
        server: server(1, "Rizeonline", GameServerState::Open, 0),
        listeners: vec![
            listener(ListenerService::ChatAuction, 8443, 0),
            listener(ListenerService::ChatAuction, 8444, 1),
            listener(ListenerService::Clan, 2096, 0),
            listener(ListenerService::Clan, 2097, 1),
            listener(ListenerService::ClanHttp, 8084, 0),
            listener(ListenerService::GameEvents, 3492, 0),
            listener(ListenerService::LoginDev, 9200, 0),
            listener(ListenerService::LoginTls, 443, 0),
            listener(ListenerService::Subevent, 8435, 0),
        ],
        zone_endpoints: vec![ZoneEndpointRow {
            endpoint_id: 1,
            listen_ip: ANY,
            advertised_ip: LAN,
            udp_port: 7000,
            max_connections: 4096,
            enabled: true,
            zones: vec![zone(7000, 1)],
        }],
    }
}

fn listener_mut(rows: &mut GameServerNetwork, service: ListenerService) -> &mut ListenerRow {
    rows.listeners
        .iter_mut()
        .find(|l| l.service == service)
        .unwrap()
}

/// The error text of `rows` in `mode`.
fn refused(rows: &GameServerNetwork, mode: Mode) -> String {
    let error = validate_network(rows, mode).unwrap_err();
    let text = error.to_string();
    assert!(text.starts_with("game server 1: "), "{text}");
    text
}

// ---------------------------------------------------------------- what is built

#[test]
fn the_development_rows_build_todays_listeners() {
    let built = build(
        &rows(),
        &[server(1, "Rizeonline", GameServerState::Open, 0)],
        Mode::Development,
    )
    .unwrap();
    assert_eq!(built.server_id, 1);
    assert_eq!(built.login_bind, SocketAddr::new(LOOPBACK, 443));
    assert_eq!(built.login_dev_bind, Some(SocketAddr::new(LOOPBACK, 9200)));
    let ports = |addrs: &[SocketAddr]| addrs.iter().map(SocketAddr::port).collect::<Vec<_>>();
    assert_eq!(ports(&built.social.chat_auction), [8443, 8444]);
    // The clan router serves the clan HTTP port too (K94 P11): clan rows first, then clan_http.
    assert_eq!(ports(&built.social.clan), [2096, 2097, 8084]);
    assert_eq!(ports(&built.social.subevent), [8435]);
    assert_eq!(ports(&built.social.game_events), [3492]);
    assert_eq!(built.social.shard_name, "Rizeonline shard");
    assert_eq!(built.social.max_connections, MAX_CONNECTIONS);
    assert_eq!(
        built.clan_host,
        facts::SOCKETIO_CLAN_HOST,
        "the catalog host"
    );
    assert_eq!(built.zone_endpoints.len(), 1);
    let dorion = &built.zone_endpoints[0];
    assert_eq!(dorion.endpoint, EndpointId(1));
    assert_eq!(dorion.bind_ip, ANY);
    assert_eq!(dorion.public_ip, LAN);
    assert_eq!(dorion.udp_port, 7000);
    assert_eq!(
        i64::from(dorion.tcp_port().unwrap()),
        7000 + facts::TCP_PORT_OFFSET,
        "spec 7.2: TCP 27000"
    );
    assert_eq!(dorion.zone_ids, [ZoneId(7000)]);
    assert_eq!(dorion.limits.tcp_max_connections.get(), 4096);
    assert_eq!(
        built.channels,
        [PlannedChannel {
            endpoint: EndpointId(1),
            zone: ZoneId(7000),
            channel: 1
        }]
    );
    assert_eq!(
        built.listed,
        [ListedServer {
            id: 1,
            name: "Rizeonline".to_owned()
        }]
    );
}

#[test]
fn servers_lists_only_the_own_open_row_and_disabled_rows_are_not_bound() {
    let mut rows = rows();
    listener_mut(&mut rows, ListenerService::LoginDev).enabled = false;
    listener_mut(&mut rows, ListenerService::Subevent).enabled = false;
    rows.zone_endpoints.push(ZoneEndpointRow {
        endpoint_id: 2,
        listen_ip: ANY,
        advertised_ip: LAN,
        // a disabled row is not checked either: the same port twice is no clash
        udp_port: 7000,
        max_connections: 1,
        enabled: false,
        zones: vec![],
    });
    let servers = [
        server(3, "Third", GameServerState::Open, -1),
        server(1, "Rizeonline", GameServerState::Closed, 0),
        server(2, "Second", GameServerState::Open, 0),
    ];
    let built = build(&rows, &servers, Mode::Development).unwrap();
    assert_eq!(built.login_dev_bind, None);
    assert!(built.social.subevent.is_empty());
    assert_eq!(built.zone_endpoints.len(), 1);
    // Other open rows are servers this login API cannot serve (/characters takes only the own
    // server_id): not listed; the own row is closed: nothing listed.
    assert!(built.listed.is_empty(), "{:?}", built.listed);
    let open = [
        server(3, "Third", GameServerState::Open, -1),
        server(1, "Rizeonline", GameServerState::Open, 0),
    ];
    let built = build(&rows, &open, Mode::Development).unwrap();
    assert_eq!(
        built.listed,
        [ListedServer {
            id: 1,
            name: "Rizeonline".to_owned()
        }]
    );
}

/// K374 (4), P8-N4-1: the recipe list the boot hands to every instance is the row's `crafting_recipe_list`;
/// NULL leaves it to `server_id`.
#[test]
fn the_crafting_recipe_list_comes_from_the_server_row() {
    let mut rows = rows();
    let built = build(&rows, &[], Mode::Development).unwrap();
    assert_eq!(
        built.crafting_recipe_list, None,
        "vacuum guard: unset by default"
    );
    rows.server.crafting_recipe_list = Some(4);
    let built = build(&rows, &[], Mode::Development).unwrap();
    assert_eq!(built.crafting_recipe_list, Some(4));
    assert_eq!(built.server_id, 1, "the server keeps its own number");
}

#[test]
fn the_lan_public_ip_comes_from_the_server_row() {
    // Task 42 (guessed): the pre-login ticket's `ip` claim of a peer inside the LAN.
    let mut rows = rows();
    let built = build(&rows, &[], Mode::Development).unwrap();
    assert_eq!(built.lan_public_ip, None, "vacuum guard: unset by default");
    rows.server.lan_public_ip = Some("203.0.113.6".parse().unwrap());
    let built = build(&rows, &[], Mode::Development).unwrap();
    assert_eq!(built.lan_public_ip, Some("203.0.113.6".parse().unwrap()));
    // An IPv4-mapped IPv6 address is checked as the IPv4 address it maps (G-Q-65): the unspecified
    // one was let through while the mapped loopback was refused.
    for bad in [
        "0.0.0.0",
        "127.0.0.1",
        "::1",
        "::",
        "::ffff:0.0.0.0",
        "::ffff:127.0.0.1",
    ] {
        rows.server.lan_public_ip = Some(bad.parse().unwrap());
        let text = refused(&rows, Mode::Development);
        assert!(
            text.contains(&format!("lan_public_ip {bad}")),
            "{bad}: {text}"
        );
    }
}

#[test]
fn the_clan_url_takes_the_clan_listeners_advertised_host() {
    let mut rows = rows();
    listener_mut(&mut rows, ListenerService::Clan).advertised_host =
        Some("clan.lan.example".to_owned());
    let built = build(&rows, &[], Mode::Development).unwrap();
    assert_eq!(built.clan_host, "clan.lan.example");
}

#[test]
fn an_unspecified_advertised_host_is_refused_in_every_spelling() {
    // G-Q-65: the IPv4-mapped unspecified address is the unspecified address.
    for bad in ["0.0.0.0", "::", "::ffff:0.0.0.0"] {
        let mut rows = rows();
        listener_mut(&mut rows, ListenerService::Clan).advertised_host = Some(bad.to_owned());
        let text = refused(&rows, Mode::Development);
        assert!(
            text.contains(&format!(
                "advertised_host {bad:?} is unspecified: clients cannot connect to it"
            )),
            "{bad}: {text}"
        );
    }
}

// ---------------------------------------------------------------- required rows

#[test]
fn every_required_service_needs_an_enabled_listener() {
    for (service, why) in [
        (ListenerService::LoginTls, "login_tls"),
        (ListenerService::ChatAuction, "chat_auction"),
        (ListenerService::Clan, "clan"),
    ] {
        let mut rows = rows();
        for listener in rows.listeners.iter_mut().filter(|l| l.service == service) {
            listener.enabled = false;
        }
        let text = refused(&rows, Mode::Development);
        assert!(
            text.contains(&format!("no enabled {why} listener")),
            "{text}"
        );
    }
    let mut rows = rows();
    rows.zone_endpoints[0].enabled = false;
    let text = refused(&rows, Mode::Development);
    assert!(text.contains("no enabled zone endpoint"), "{text}");
    // vacuum guard: the full rows pass
    validate_network(&self::rows(), Mode::Development).unwrap();
}

#[test]
fn the_login_api_takes_one_listener_of_each_kind() {
    let mut rows = rows();
    let mut second = listener_mut(&mut rows, ListenerService::LoginTls).clone();
    second.id = 99;
    second.port = 8443 + 1000;
    rows.listeners.push(second);
    let text = refused(&rows, Mode::Development);
    assert!(text.contains("2 enabled login_tls listeners"), "{text}");
}

#[test]
fn tls_must_match_what_the_client_speaks() {
    let mut rows = rows();
    listener_mut(&mut rows, ListenerService::GameEvents).tls = true;
    let text = refused(&rows, Mode::Development);
    assert!(text.contains("(game_events): tls must be false"), "{text}");
    let mut rows = self::rows();
    listener_mut(&mut rows, ListenerService::Clan).tls = false;
    let text = refused(&rows, Mode::Development);
    assert!(text.contains("(clan): tls must be true"), "{text}");
}

// ---------------------------------------------------------------- the plain-HTTP listener

#[test]
fn the_dev_listener_is_loopback_only_and_never_in_production() {
    let text = refused(&rows(), Mode::Production);
    assert!(text.contains("(login_dev)"), "{text}");
    assert!(text.contains("production"), "{text}");
    let mut rows = rows();
    listener_mut(&mut rows, ListenerService::LoginDev).listen_ip = ANY;
    let text = refused(&rows, Mode::Development);
    assert!(
        text.contains("0.0.0.0:9200 is not a loopback address"),
        "{text}"
    );
    // Production without it passes.
    let mut prod = self::rows();
    listener_mut(&mut prod, ListenerService::LoginDev).enabled = false;
    validate_network(&prod, Mode::Production).unwrap();
}

// ---------------------------------------------------------------- advertised hosts

#[test]
fn chat_and_auction_keep_their_catalog_hosts() {
    let mut rows = rows();
    listener_mut(&mut rows, ListenerService::ChatAuction).advertised_host =
        Some("192.168.1.103".to_owned());
    let text = refused(&rows, Mode::Development);
    assert!(text.contains("advertised_host must stay empty"), "{text}");
    assert!(text.contains(facts::SOCKETIO_AUCTION_HOST), "{text}");
}

#[test]
fn an_advertised_host_is_refused_where_no_client_is_sent_one() {
    for service in [
        ListenerService::LoginTls,
        ListenerService::LoginDev,
        ListenerService::ClanHttp,
        ListenerService::Subevent,
        ListenerService::GameEvents,
    ] {
        let mut rows = rows();
        listener_mut(&mut rows, service).advertised_host = Some("host.example.test".to_owned());
        let text = refused(&rows, Mode::Development);
        assert!(
            text.contains("advertised_host must stay empty"),
            "{service:?}: {text}"
        );
        assert!(text.contains("built in"), "{service:?}: {text}");
    }
    // Only the first enabled clan row's host reaches the client (the s2c 0x35 clan URL).
    let mut rows = rows();
    rows.listeners
        .iter_mut()
        .find(|l| l.service == ListenerService::Clan && l.port == 2097)
        .unwrap()
        .advertised_host = Some("clan.example.test".to_owned());
    let text = refused(&rows, Mode::Development);
    assert!(text.contains("listener 4 (clan): advertised_host must stay empty: only the first enabled clan listener"), "{text}");
}

#[test]
fn an_advertised_host_is_a_host_name_or_a_reachable_address() {
    for good in ["clan.example.test", "192.168.1.103", "localhost"] {
        let mut rows = rows();
        listener_mut(&mut rows, ListenerService::Clan).advertised_host = Some(good.to_owned());
        validate_network(&rows, Mode::Development).unwrap();
    }
    for bad in ["0.0.0.0", "bad host", "-x.example", "a..b", ""] {
        let mut rows = rows();
        listener_mut(&mut rows, ListenerService::Clan).advertised_host = Some(bad.to_owned());
        let text = refused(&rows, Mode::Development);
        assert!(text.contains("advertised_host"), "{bad}: {text}");
    }
}

// ---------------------------------------------------------------- ports

#[test]
fn a_side_service_port_twice_is_refused_naming_both_rows() {
    let mut rows = rows();
    listener_mut(&mut rows, ListenerService::Subevent).port = 2096;
    let text = refused(&rows, Mode::Development);
    assert!(
        text.contains(
            "port 2096 is configured for both listener 3 (clan) and listener 9 (subevent)"
        ),
        "{text}"
    );
    // Port 0 (system-chosen, tests) may repeat.
    let mut zero = self::rows();
    for listener in &mut zero.listeners {
        listener.port = 0;
    }
    validate_network(&zero, Mode::Development).unwrap();
}

#[test]
fn a_tcp_port_is_checked_across_login_side_services_and_zones_whatever_the_address() {
    // A clan row on the login port.
    let mut rows = rows();
    rows.listeners
        .iter_mut()
        .find(|l| l.port == 2097)
        .unwrap()
        .port = 443;
    let text = refused(&rows, Mode::Development);
    assert!(
        text.contains(
            "port 443 is configured for both listener 4 (clan) and listener 8 (login_tls)"
        ),
        "{text}"
    );
    // A side service on the zone endpoint's TCP port (7000 + tcp.port_offset).
    let mut rows = self::rows();
    let zone_tcp = u16::try_from(7000 + facts::TCP_PORT_OFFSET).unwrap();
    listener_mut(&mut rows, ListenerService::Subevent).port = zone_tcp;
    let text = refused(&rows, Mode::Development);
    assert!(
        text.contains(&format!(
            "port {zone_tcp} is configured for both listener 9 (subevent) and zone endpoint 1 (tcp)"
        )),
        "{text}"
    );
    // The wildcard address covers a specific one: 0.0.0.0:7000 and 192.168.1.103:7000 clash.
    let mut rows = self::rows();
    let mut second = rows.zone_endpoints[0].clone();
    second.endpoint_id = 2;
    second.listen_ip = LAN;
    second.zones = vec![zone(7000, 2)];
    rows.zone_endpoints.push(second);
    let text = refused(&rows, Mode::Development);
    assert!(
        text.contains("zone endpoint 2: udp port 7000 is configured twice"),
        "{text}"
    );
}

#[test]
fn zone_endpoint_ports_and_zones_are_checked() {
    let mut rows = rows();
    rows.zone_endpoints[0].udp_port = 0;
    assert!(refused(&rows, Mode::Development).contains("zone endpoint 1: udp_port must not be 0"));

    let mut rows = self::rows();
    rows.zone_endpoints[0].udp_port = 50_000;
    let text = refused(&rows, Mode::Development);
    assert!(
        text.contains("is above 65535"),
        "TCP partner out of range: {text}"
    );

    let mut rows = self::rows();
    rows.zone_endpoints[0].zones.clear();
    assert!(refused(&rows, Mode::Development).contains("zone endpoint 1 serves no zone"));

    let mut twice = self::rows();
    let mut second = twice.zone_endpoints[0].clone();
    second.endpoint_id = 1;
    second.udp_port = 7001;
    twice.zone_endpoints.push(second);
    assert!(refused(&twice, Mode::Development).contains("zone endpoint 1 is configured twice"));

    let mut same_port = self::rows();
    let mut second = same_port.zone_endpoints[0].clone();
    second.endpoint_id = 2;
    second.zones = vec![zone(7000, 2)];
    same_port.zone_endpoints.push(second.clone());
    assert!(
        refused(&same_port, Mode::Development)
            .contains("zone endpoint 2: udp port 7000 is configured twice")
    );
    // Channels (K113): another zone number on its own port pair is fine.
    let mut channels = self::rows();
    second.udp_port = 7001;
    channels.zone_endpoints.push(second);
    let built = build(&channels, &[], Mode::Development).unwrap();
    assert_eq!(built.zone_endpoints.len(), 2);
}

/// Phase 5 Task 5b, package 6: a zone with a provisional (negative) number, as the clan dungeon's -5, is
/// prepared in the content but never served; a row that names one (or 0) is refused at boot, before any
/// number reaches a client. The database refuses both already; a row file does not.
#[test]
fn a_provisional_zone_number_never_reaches_the_wire() {
    for provisional in [-5, -1, 0] {
        let mut rows = rows();
        rows.zone_endpoints[0].zones = vec![zone(provisional, 1)];
        let text = refused(&rows, Mode::Development);
        assert!(
            text.contains(&format!(
                "zone endpoint 1: zone {provisional} is no zone a client can be sent to"
            )),
            "{text}"
        );
    }
    // vacuum guard: the same row with a real number builds
    assert!(build(&rows(), &[], Mode::Development).is_ok());
}

// ---------------------------------------------------------------- channels (K113 Q2)

/// `rows()` with Dorion channels 2 and 3 on endpoints 2 and 3, and Lunaskar channel 1 on
/// endpoint 3 (inserted out of order).
fn channel_rows() -> GameServerNetwork {
    let mut rows = rows();
    let base = rows.zone_endpoints[0].clone();
    for (endpoint_id, udp_port, zones) in [
        (3, 7002, vec![zone(2000, 1), zone(7000, 3)]),
        (2, 7001, vec![zone(7000, 2)]),
    ] {
        rows.zone_endpoints.push(ZoneEndpointRow {
            endpoint_id,
            udp_port,
            zones,
            ..base.clone()
        });
    }
    rows
}

#[test]
fn every_channel_row_becomes_an_instance_with_its_channel_number() {
    let built = build(&channel_rows(), &[], Mode::Development).unwrap();
    let planned: Vec<_> = built
        .channels
        .iter()
        .map(|c| (c.zone.0, c.channel, c.endpoint.0))
        .collect();
    // Ordered by zone, then channel: World numbers a zone's channels in registration order.
    assert_eq!(
        planned,
        [(2000, 1, 3), (7000, 1, 1), (7000, 2, 2), (7000, 3, 3)]
    );
}

#[test]
fn an_endpoint_serving_two_channels_of_a_zone_lists_the_zone_once() {
    // re-review N-1: zone_ids names zones, not channels
    let mut rows = channel_rows();
    rows.zone_endpoints[2].zones = vec![zone(7000, 2), zone(7000, 3)];
    rows.zone_endpoints[1].zones = vec![zone(2000, 1)];
    let built = build(&rows, &[], Mode::Development).unwrap();
    let endpoint = built
        .zone_endpoints
        .iter()
        .find(|e| e.endpoint.0 == 2)
        .unwrap();
    assert_eq!(endpoint.zone_ids, [ZoneId(7000)]);
    assert_eq!(
        built.channels.len(),
        4,
        "vacuum guard: both channels planned"
    );
}

#[test]
fn an_endpoints_zone_ids_are_in_zone_order_whatever_the_row_order() {
    // G-Q-65: the list does not depend on the order the zone rows were read in.
    let mut rows = channel_rows();
    rows.zone_endpoints[1].zones = vec![zone(7000, 3), zone(2000, 1)];
    let built = build(&rows, &[], Mode::Development).unwrap();
    let endpoint = built
        .zone_endpoints
        .iter()
        .find(|e| e.endpoint.0 == 3)
        .unwrap();
    assert_eq!(endpoint.zone_ids, [ZoneId(2000), ZoneId(7000)]);
}

#[test]
fn a_gap_among_the_enabled_channels_is_refused_never_renumbered() {
    // Endpoint 2 (Dorion channel 2) disabled: channel 3 stays channel 3, so the boot refuses.
    let mut rows = channel_rows();
    rows.zone_endpoints
        .iter_mut()
        .find(|e| e.endpoint_id == 2)
        .unwrap()
        .enabled = false;
    let text = refused(&rows, Mode::Development);
    assert!(
        text.contains("zone 7000 serves channels [1, 3] but not channel 2"),
        "{text}"
    );
    // Channels 2 and 3 without channel 1. (A single row of another channel passes here: only a room zone may have
    // one, which `check_lone_channels` checks against the content, K349.)
    let mut rows = self::rows();
    rows.zone_endpoints[0].zones = vec![zone(7000, 2), zone(7000, 3)];
    let text = refused(&rows, Mode::Development);
    assert!(text.contains("but not channel 1"), "{text}");
    // One channel on two endpoints (the table's unique key refuses it too).
    let mut rows = channel_rows();
    rows.zone_endpoints
        .iter_mut()
        .find(|e| e.endpoint_id == 2)
        .unwrap()
        .zones = vec![zone(7000, 3)];
    let text = refused(&rows, Mode::Development);
    assert!(
        text.contains("zone 7000 channel 3 is served by both zone endpoint 3 and zone endpoint 2"),
        "{text}"
    );
}

// ---------------------------------------------------------------- endpoint limits (config)

#[test]
fn the_zone_endpoint_limits_section_applies_to_every_endpoint() {
    let limits = ZoneEndpointLimits {
        tcp_handshake_timeout_ms: NonZeroU64::new(1_500).unwrap(),
        udp_max_pending: NonZeroUsize::new(7).unwrap(),
        ..ZoneEndpointLimits::default()
    };
    let built = build_network(
        &channel_rows(),
        &[],
        Mode::Development,
        MAX_CONNECTIONS,
        &limits,
    )
    .unwrap();
    assert_eq!(built.zone_endpoints.len(), 3);
    for endpoint in &built.zone_endpoints {
        assert_eq!(endpoint.limits.tcp_handshake_timeout_ms.get(), 1_500);
        assert_eq!(endpoint.limits.udp_max_pending.get(), 7);
        // the connection cap stays the row's
        assert_eq!(endpoint.limits.tcp_max_connections.get(), 4096);
        assert_eq!(
            endpoint.limits.udp_idle_timeout_ms,
            ZoneEndpointLimits::default().udp_idle_timeout_ms
        );
    }
}

/// `[limits]` (Phase 8 Task 4): the players of one address and the load test's networks reach every zone
/// endpoint and the side services.
#[test]
fn the_limits_per_address_apply_to_every_endpoint_and_the_side_services() {
    let mut built = build_network(
        &channel_rows(),
        &[],
        Mode::Development,
        MAX_CONNECTIONS,
        &ZoneEndpointLimits::default(),
    )
    .unwrap();
    let limits = LimitsSection {
        players_per_address: NonZeroU32::new(40).unwrap(),
        trusted_test_sources: vec!["192.0.2.0/24".to_owned()],
        ..LimitsSection::default()
    };
    built.limit_addresses(&limits).unwrap();
    let trusted = "192.0.2.7".parse().unwrap();
    let other = "198.51.100.7".parse().unwrap();
    assert_eq!(built.zone_endpoints.len(), 3, "vacuum guard");
    for endpoint in &built.zone_endpoints {
        assert_eq!(endpoint.limits.players_per_address.get(), 40);
        assert_eq!(endpoint.sources.key(trusted), None);
        assert!(endpoint.sources.key(other).is_some());
    }
    assert_eq!(built.social.players_per_address, 40);
    assert_eq!(built.social.sources.key(trusted), None);
}

// ---------------------------------------------------------------- the advertised zone address

#[test]
fn an_unspecified_or_ipv6_advertised_address_is_refused_in_every_mode() {
    for mode in [Mode::Development, Mode::Production] {
        let mut rows = rows();
        listener_mut(&mut rows, ListenerService::LoginDev).enabled = false;
        rows.zone_endpoints[0].advertised_ip = ANY;
        let text = refused(&rows, mode);
        assert!(
            text.contains("zone endpoint 1: advertised_ip 0.0.0.0 is unspecified"),
            "{mode:?}: {text}"
        );
        rows.zone_endpoints[0].advertised_ip = IpAddr::V6(Ipv6Addr::LOCALHOST);
        let text = refused(&rows, mode);
        assert!(text.contains("is not IPv4"), "{mode:?}: {text}");
    }
}

#[test]
fn production_refuses_a_loopback_or_documentation_address_of_a_public_endpoint() {
    let mut prod = rows();
    listener_mut(&mut prod, ListenerService::LoginDev).enabled = false;
    // Loopback announced, loopback bound: a local server, allowed.
    prod.zone_endpoints[0].listen_ip = LOOPBACK;
    prod.zone_endpoints[0].advertised_ip = LOOPBACK;
    validate_network(&prod, Mode::Production).unwrap();
    prod.zone_endpoints[0].listen_ip = ANY;
    let text = refused(&prod, Mode::Production);
    assert!(
        text.contains("advertised_ip 127.0.0.1 is loopback while the endpoint listens on 0.0.0.0"),
        "{text}"
    );
    // A documentation address is refused in production, accepted in development.
    prod.zone_endpoints[0].advertised_ip = IpAddr::V4(Ipv4Addr::new(203, 0, 113, 7));
    let text = refused(&prod, Mode::Production);
    assert!(text.contains("documentation address"), "{text}");
    validate_network(&prod, Mode::Development).unwrap();
}

// ---------------------------------------------------------------- admin command arguments

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|a| (*a).to_owned()).collect()
}

#[test]
fn listener_command_arguments() {
    assert_eq!(
        parse_listener_args(&args(&[
            "7",
            "listen_ip=0.0.0.0",
            "port=9443",
            "advertised_host=-"
        ]))
        .unwrap(),
        (
            7,
            ListenerEdit {
                listen_ip: Some(ANY),
                port: Some(9443),
                advertised_host: Some(None),
            }
        )
    );
    assert_eq!(
        parse_listener_args(&args(&["7", "advertised_host=clan.example.test"]))
            .unwrap()
            .1
            .advertised_host,
        Some(Some("clan.example.test".to_owned()))
    );
    for (bad, part) in [
        (&[][..], "usage"),
        (&["x", "port=1"][..], "listener_id"),
        (&["7"][..], "nothing to change"),
        (&["7", "port"][..], "key=value"),
        (&["7", "tls=false"][..], "unknown key"),
        (&["7", "port=1", "port=2"][..], "twice"),
        (&["7", "port=70000"][..], "port"),
        (&["7", "listen_ip=host"][..], "not an IP address"),
    ] {
        let error = parse_listener_args(&args(bad)).unwrap_err();
        assert!(error.contains(part), "{bad:?}: {error}");
    }
}

#[test]
fn zone_endpoint_command_arguments() {
    assert_eq!(
        parse_zone_endpoint_args(&args(&[
            "1",
            "2",
            "listen_ip=0.0.0.0",
            "advertised_ip=192.168.1.103",
            "udp_port=7001"
        ]))
        .unwrap(),
        (
            1,
            2,
            ZoneEndpointEdit {
                listen_ip: Some(ANY),
                advertised_ip: Some(LAN),
                udp_port: Some(7001),
            }
        )
    );
    for (bad, part) in [
        (&["1"][..], "usage"),
        (&["1", "2"][..], "nothing to change"),
        (&["1", "x", "udp_port=1"][..], "endpoint_id"),
        (&["1", "2", "tcp_port=1"][..], "unknown key"),
        (&["1", "2", "advertised_ip=lan"][..], "not an IP address"),
    ] {
        let error = parse_zone_endpoint_args(&args(bad)).unwrap_err();
        assert!(error.contains(part), "{bad:?}: {error}");
    }
}

// ---------------------------------------------------------------- the account web panel (Phase 8 Task 12)

/// [`rows`] with a panel listener on `ip`.
fn with_panel(ip: IpAddr, tls: bool) -> GameServerNetwork {
    let mut rows = rows();
    rows.listeners.push(ListenerRow {
        id: 90,
        service: ListenerService::AccountPanel,
        listen_ip: ip,
        port: 9250,
        advertised_host: None,
        tls,
        enabled: true,
        sort_order: 0,
    });
    rows
}

#[test]
fn the_panel_has_at_most_one_listener_and_tls_outside_this_machine() {
    let built = |rows: &GameServerNetwork| {
        build_network(
            rows,
            std::slice::from_ref(&rows.server),
            Mode::Development,
            1024,
            &ZoneEndpointLimits::default(),
        )
        .unwrap()
        .panel
    };
    assert_eq!(built(&rows()), None, "no row, no panel");
    let local = SocketAddr::new(LOOPBACK, 9250);
    assert_eq!(built(&with_panel(LOOPBACK, false)), Some((local, false)));
    assert_eq!(built(&with_panel(LOOPBACK, true)), Some((local, true)));
    let open = SocketAddr::new(ANY, 9250);
    assert_eq!(built(&with_panel(ANY, true)), Some((open, true)));

    let text = refused(&with_panel(ANY, false), Mode::Development);
    assert!(text.contains("(account_panel): tls must be true"), "{text}");
    let mut two = with_panel(LOOPBACK, true);
    let mut second = two.listeners[two.listeners.len() - 1].clone();
    (second.id, second.port) = (91, 9251);
    two.listeners.push(second);
    let text = refused(&two, Mode::Development);
    assert!(text.contains("2 enabled account_panel listeners"), "{text}");
    let mut named = with_panel(LOOPBACK, true);
    listener_mut(&mut named, ListenerService::AccountPanel).advertised_host =
        Some("account.example.org".to_owned());
    let text = refused(&named, Mode::Development);
    assert!(text.contains("[panel] origin"), "{text}");
}

//! The firewall rules written from the game-server rows (Phase 8 Task 7). Pure: no database, no
//! socket; whether nftables takes the text is checked on the machine (`nft -c`, scripts/ops/firewall.sh).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use std::collections::BTreeSet;
use std::net::{IpAddr, Ipv4Addr};

use ro_db::{
    EndpointZone, GameServerNetwork, GameServerRow, GameServerState, ListenerRow, ListenerService,
    ZoneEndpointRow,
};
use ro_protocol::facts;
use ro_server::config::{Mode, ZoneEndpointLimits};
use ro_server::firewall::{FirewallError, FirewallOptions, PerSource, ruleset};
use ro_server::network::{build_network, service_uses_tls};
use ro_server::public_sockets::{PublicSocket, public_sockets};

const ANY: IpAddr = IpAddr::V4(Ipv4Addr::UNSPECIFIED);
const LOOPBACK: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);
const LAN: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 103));

fn rows(listen_ip: IpAddr) -> GameServerNetwork {
    let services = [
        (ListenerService::LoginTls, 443),
        (ListenerService::ChatAuction, 8443),
        (ListenerService::ChatAuction, 8444),
        (ListenerService::Clan, 2096),
        (ListenerService::ClanHttp, 8084),
        (ListenerService::Subevent, 8435),
        (ListenerService::GameEvents, 3492),
    ];
    GameServerNetwork {
        server: GameServerRow {
            id: 1,
            name: "Test".to_owned(),
            shard_name: "Test".to_owned(),
            state: GameServerState::Open,
            sort_order: 0,
            lan_public_ip: None,
            crafting_recipe_list: None,
        },
        listeners: services
            .iter()
            .zip(1..)
            .map(|(&(service, port), id)| ListenerRow {
                id,
                service,
                listen_ip,
                port,
                advertised_host: None,
                tls: service_uses_tls(service),
                enabled: true,
                sort_order: 0,
            })
            .collect(),
        zone_endpoints: [(1, 7000, 1), (2, 7001, 2)]
            .map(|(endpoint_id, udp_port, channel)| ZoneEndpointRow {
                endpoint_id,
                listen_ip,
                advertised_ip: if listen_ip == LOOPBACK { LOOPBACK } else { LAN },
                udp_port,
                max_connections: 4096,
                enabled: true,
                zones: vec![EndpointZone {
                    zone_id: 7000,
                    channel,
                }],
            })
            .to_vec(),
    }
}

fn sockets(rows: &GameServerNetwork) -> Vec<PublicSocket> {
    let network = build_network(
        rows,
        std::slice::from_ref(&rows.server),
        Mode::Production,
        64,
        &ZoneEndpointLimits::default(),
    )
    .unwrap();
    public_sockets(&network).unwrap()
}

fn options() -> FirewallOptions {
    FirewallOptions {
        ssh_port: 22,
        ssh_from: Vec::new(),
    }
}

/// The settings of both committed configuration files.
fn per_source() -> PerSource {
    PerSource {
        players: 100,
        datagrams_per_player: 240,
    }
}

/// The elements of the named port set of a rule file.
fn port_set(rules: &str, name: &str) -> BTreeSet<u16> {
    let line = rules
        .lines()
        .find(|line| line.trim_start().starts_with(&format!("set {name} ")))
        .unwrap();
    let elements = line.split("elements = {").nth(1).unwrap();
    let elements = elements.split('}').next().unwrap();
    elements
        .split(',')
        .map(|port| port.trim().parse().unwrap())
        .collect()
}

fn offset() -> u16 {
    u16::try_from(facts::TCP_PORT_OFFSET).unwrap()
}

#[test]
fn the_firewall_opens_exactly_the_rows() {
    let mut rows = rows(ANY);
    let rules = ruleset(&sockets(&rows), &options(), per_source()).unwrap();
    let zone = |udp: u16| udp + offset();
    assert_eq!(
        port_set(&rules, "game_tcp"),
        BTreeSet::from([
            443,
            2096,
            3492,
            8084,
            8435,
            8443,
            8444,
            zone(7000),
            zone(7001)
        ])
    );
    assert_eq!(port_set(&rules, "game_udp"), BTreeSet::from([7000, 7001]));
    // The account web panel is told apart by its own row (Phase 8 Task 12).
    rows.listeners.push(ListenerRow {
        id: 100,
        service: ListenerService::AccountPanel,
        port: 9443,
        tls: true,
        ..rows.listeners[0].clone()
    });
    let rules = ruleset(&sockets(&rows), &options(), per_source()).unwrap();
    assert!(port_set(&rules, "game_tcp").contains(&9443));
    rows.listeners.pop();
    // A row switched off closes its port; one on loopback was never open.
    rows.zone_endpoints[1].enabled = false;
    rows.listeners[6].listen_ip = LOOPBACK;
    let rules = ruleset(&sockets(&rows), &options(), per_source()).unwrap();
    assert_eq!(
        port_set(&rules, "game_tcp"),
        BTreeSet::from([443, 2096, 8084, 8435, 8443, 8444, zone(7000)])
    );
    assert_eq!(port_set(&rules, "game_udp"), BTreeSet::from([7000]));
}

#[test]
fn everything_else_stays_closed() {
    let rules = ruleset(&sockets(&rows(ANY)), &options(), per_source()).unwrap();
    assert!(rules.contains("hook input priority filter; policy drop;"));
    // Every line that lets a new connection in names a port set or the SSH port.
    let open: Vec<&str> = rules
        .lines()
        .map(str::trim)
        .filter(|line| line.ends_with("accept") && line.contains("dport"))
        .collect();
    assert_eq!(
        open,
        [
            "udp dport @game_udp accept",
            "tcp dport 22 ct state new accept",
            "tcp dport @game_tcp ct state new accept",
        ]
    );
    // PostgreSQL and the admin API stand nowhere.
    for port in ["5432", "9130"] {
        assert!(!rules.contains(port), "{port}");
    }
    // Only our own table is replaced.
    assert!(!rules.contains("flush ruleset"));
    let opened = rules.matches('{').count();
    assert_eq!(opened, rules.matches('}').count(), "{rules}");
}

#[test]
fn ssh_can_be_limited_to_named_networks() {
    let options = FirewallOptions {
        ssh_port: 2222,
        ssh_from: vec![
            "198.51.100.0/24".parse().unwrap(),
            "2001:db8::/32".parse().unwrap(),
        ],
    };
    let rules = ruleset(&sockets(&rows(ANY)), &options, per_source()).unwrap();
    let ssh: Vec<&str> = rules
        .lines()
        .map(str::trim)
        .filter(|line| line.contains("2222"))
        .collect();
    assert_eq!(
        ssh,
        [
            "ip saddr { 198.51.100.0/24 } tcp dport 2222 ct state new update @ssh4 { ip saddr limit rate over 10/minute burst 10 packets } counter drop",
            "ip saddr { 198.51.100.0/24 } tcp dport 2222 ct state new accept",
            "ip6 saddr { 2001:db8::/32 } tcp dport 2222 ct state new update @ssh6 { ip6 saddr limit rate over 10/minute burst 10 packets } counter drop",
            "ip6 saddr { 2001:db8::/32 } tcp dport 2222 ct state new accept",
        ]
    );
}

#[test]
fn rows_without_a_public_port_are_refused() {
    let own = |rows: &GameServerNetwork| ruleset(&sockets(rows), &options(), per_source());
    assert_eq!(own(&rows(LOOPBACK)), Err(FirewallError::NothingPublic));
    let mut chosen = rows(ANY);
    chosen.listeners[5].port = 0;
    assert_eq!(
        own(&chosen),
        Err(FirewallError::NoPort("subevent".to_owned()))
    );
    let mut ssh = options();
    ssh.ssh_port = 443;
    assert_eq!(
        ruleset(&sockets(&rows(ANY)), &ssh, per_source()),
        Err(FirewallError::SshPort("login API".to_owned(), 443))
    );
}

/// The firewall drops before the server counts, so it must let through what the server's limits allow.
#[test]
fn the_limits_per_address_follow_the_servers_settings() {
    let rules = ruleset(&sockets(&rows(ANY)), &options(), per_source()).unwrap();
    assert_eq!(rules.matches("limit rate over 24000/second").count(), 2);
    assert_eq!(
        rules
            .matches("limit rate over 50/second burst 1000 ")
            .count(),
        2
    );
    let twice = PerSource {
        players: 200,
        ..per_source()
    };
    let rules = ruleset(&sockets(&rows(ANY)), &options(), twice).unwrap();
    assert_eq!(rules.matches("limit rate over 48000/second").count(), 2);
    assert_eq!(
        rules
            .matches("limit rate over 100/second burst 2000 ")
            .count(),
        2
    );
}

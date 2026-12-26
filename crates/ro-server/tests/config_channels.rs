//! Channels in the game-server rows and their seats in the configuration (Phase 2 Task 17; K116,
//! K119 (1), K113 Q2): the boot refuses colliding wire zone numbers, duplicate ports and channel
//! gaps on the rows (`validate_network`); `[[channel_capacity]]` gives single channels their seats
//! and must name enabled channel rows; the login gateway names the channel World picked
//! (`/select-character` on channel 2). No database, no socket.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

mod common;

use std::net::{IpAddr, Ipv4Addr};
use std::num::{NonZeroU16, NonZeroU32};
use std::path::PathBuf;

use ro_db::{
    EndpointZone, GameServerNetwork, GameServerRow, GameServerState, ListenerRow, ListenerService,
    ZoneEndpointRow,
};
use ro_server::config::{ChannelCapacity, Mode, ZoneEndpointLimits, load_config};
use ro_server::network::{
    Network, build_network, channel_capacities, check_channel_wire_numbers, check_lone_channels,
    service_uses_tls, validate_network,
};
use ro_util::ZoneId;

const LOOPBACK: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

fn zone(zone_id: i32, channel: u16) -> EndpointZone {
    EndpointZone { zone_id, channel }
}

fn endpoint(endpoint_id: i32, udp_port: u16, zones: Vec<EndpointZone>) -> ZoneEndpointRow {
    ZoneEndpointRow {
        endpoint_id,
        listen_ip: LOOPBACK,
        advertised_ip: LOOPBACK,
        udp_port,
        max_connections: 64,
        enabled: true,
        zones,
    }
}

/// The development rows with the zone endpoints `endpoints`.
fn rows(endpoints: Vec<ZoneEndpointRow>) -> GameServerNetwork {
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
        server: GameServerRow {
            id: 1,
            name: "Rizeonline".to_owned(),
            shard_name: "Rizeonline".to_owned(),
            state: GameServerState::Open,
            sort_order: 0,
            lan_public_ip: None,
            crafting_recipe_list: None,
        },
        listeners: vec![
            listener(ListenerService::ChatAuction, 8443, 0),
            listener(ListenerService::Clan, 2096, 0),
            listener(ListenerService::LoginTls, 443, 0),
        ],
        zone_endpoints: endpoints,
    }
}

/// Dorion on two channels with their own port pairs (official session, Task 13).
fn two_channels() -> GameServerNetwork {
    rows(vec![
        endpoint(1, 7000, vec![zone(7000, 1)]),
        endpoint(2, 7001, vec![zone(7000, 2)]),
    ])
}

fn refused(rows: &GameServerNetwork) -> String {
    validate_network(rows, Mode::Development)
        .unwrap_err()
        .to_string()
}

#[test]
fn two_channels_with_their_own_ports_are_accepted() {
    // vacuum guard for the refusals below
    validate_network(&two_channels(), Mode::Development).unwrap();
}

#[test]
fn config_refuses_colliding_wire_numbers() {
    // channel 2 of Dorion is 7001; a zone 7001 served on its own collides with it (K119 (1))
    let mut collide = two_channels();
    collide
        .zone_endpoints
        .push(endpoint(3, 7100, vec![zone(7001, 1)]));
    let text = refused(&collide);
    assert!(text.contains("share the wire zone number 7001"), "{text}");
    assert!(text.contains("K119 (1)"), "{text}");
    // the same through two channels of two zones: 7000 ch 3 = 7002 = 7002 ch 1
    let mut channels = two_channels();
    channels
        .zone_endpoints
        .push(endpoint(3, 7002, vec![zone(7000, 3)]));
    channels
        .zone_endpoints
        .push(endpoint(4, 7100, vec![zone(7002, 1)]));
    let text = refused(&channels);
    assert!(text.contains("share the wire zone number 7002"), "{text}");
    // a wire number beyond i32 is refused, not wrapped
    let top = rows(vec![
        endpoint(1, 7000, vec![zone(i32::MAX, 1)]),
        endpoint(2, 7001, vec![zone(i32::MAX, 2)]),
    ]);
    let text = refused(&top);
    assert!(text.contains("does not fit"), "{text}");
}

#[test]
fn config_refuses_duplicate_ports_and_gaps() {
    // a gap: channels 1 and 3
    let gap = rows(vec![
        endpoint(1, 7000, vec![zone(7000, 1)]),
        endpoint(2, 7002, vec![zone(7000, 3)]),
    ]);
    let text = refused(&gap);
    assert!(text.contains("but not channel 2"), "{text}");
    // a channel on two endpoints
    let twice = rows(vec![
        endpoint(1, 7000, vec![zone(7000, 1)]),
        endpoint(2, 7001, vec![zone(7000, 1)]),
    ]);
    let text = refused(&twice);
    assert!(
        text.contains("zone 7000 channel 1 is served by both"),
        "{text}"
    );
    // two channels on one UDP port
    let port = rows(vec![
        endpoint(1, 7000, vec![zone(7000, 1)]),
        endpoint(2, 7000, vec![zone(7000, 2)]),
    ]);
    let text = refused(&port);
    assert!(text.contains("7000"), "{text}");
    assert!(text.to_lowercase().contains("port"), "{text}");
}

fn capacity(zone: i32, channel: u16, seats: u32) -> ChannelCapacity {
    ChannelCapacity {
        zone,
        channel: NonZeroU16::new(channel).unwrap(),
        capacity: NonZeroU32::new(seats).unwrap(),
    }
}

#[test]
fn channel_capacity_overrides_the_default_and_must_name_a_channel_row() {
    let network = build_network(
        &two_channels(),
        &[two_channels().server],
        Mode::Development,
        64,
        &ZoneEndpointLimits::default(),
    )
    .unwrap();
    let seats = channel_capacities(&network, &[capacity(7000, 2, 2)], 500).unwrap();
    assert_eq!(seats[&(ZoneId(7000), 1)], 500, "the default");
    assert_eq!(seats[&(ZoneId(7000), 2)], 2, "the entry");
    assert_eq!(seats.len(), 2, "vacuum guard: one entry per channel row");
    let text = channel_capacities(&network, &[capacity(7000, 3, 2)], 500).unwrap_err();
    assert!(
        text.contains("zone 7000 channel 3 names no enabled channel row of game server 1"),
        "{text}"
    );
    // the remedy for a database seeded before Task 24 (review I-2)
    assert!(
        text.contains("docs/tools/game-servers.md")
            && text.contains("Phase 2 zones in an existing development database")
            && text.contains("ro-import import"),
        "{text}"
    );
}

/// Loads a config file without the secrets of the environment (as `tests/config.rs`).
fn load(path: &std::path::Path) -> anyhow::Result<ro_server::config::Config> {
    temp_env::with_vars_unset(["RO_DB_URL", "RO_ADMIN_TOKEN", "RO_METRICS_TOKEN"], || {
        load_config(path)
    })
}

fn repo_config(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../config")
        .join(name)
}

#[test]
fn channel_capacity_entries_parse_and_a_duplicate_is_refused() {
    let base = std::fs::read_to_string(repo_config("development.toml")).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let write = |extra: &str| {
        let path = dir.path().join("development.toml");
        std::fs::write(&path, format!("{base}\n{extra}")).unwrap();
        path
    };
    // the committed file seats Dorion's two channels (Task 24); an entry adds to them
    let dorion = [capacity(7000, 1, 2), capacity(7000, 2, 2)];
    assert_eq!(
        load(&write("")).unwrap().channel_capacity.as_deref(),
        Some(&dorion[..])
    );
    let one = "[[channel_capacity]]\nzone = 2000\nchannel = 1\ncapacity = 300\n";
    let config = load(&write(one)).unwrap();
    assert_eq!(
        config.channel_capacity.as_deref(),
        Some(&[dorion[0], dorion[1], capacity(2000, 1, 300)][..])
    );
    let twice = format!("{one}{one}");
    let error = load(&write(&twice)).unwrap_err();
    assert!(
        format!("{error:#}").contains("channel_capacity names zone 2000 channel 1 twice"),
        "{error:#}"
    );
    let zero = "[[channel_capacity]]\nzone = 7000\nchannel = 0\ncapacity = 300\n";
    assert!(load(&write(zero)).is_err(), "channel 0");
}

fn network(rows: &GameServerNetwork) -> Network {
    build_network(
        rows,
        std::slice::from_ref(&rows.server),
        Mode::Development,
        64,
        &ZoneEndpointLimits::default(),
    )
    .unwrap()
}

#[test]
fn boot_refuses_a_channel_numbered_like_another_content_zone() {
    // K119 (1): Dorion channel 2 is 7001; a content zone 7001 (not served here) collides
    let dorion = network(&two_channels());
    let text = check_channel_wire_numbers(&dorion, |z| [7000, 7001].contains(&z.0)).unwrap_err();
    assert!(
        text.contains(
            "zone 7000 channel 2: its wire zone number 7001 is the number of another zone"
        ),
        "{text}"
    );
    // a negative zone never gets that far: the boot refuses a provisional number before any channel (Phase 5
    // Task 5b, package 6)
    let negative = rows(vec![
        endpoint(1, 7000, vec![zone(-5, 1)]),
        endpoint(2, 7001, vec![zone(-5, 2)]),
    ]);
    let refused = build_network(
        &negative,
        std::slice::from_ref(&negative.server),
        Mode::Development,
        64,
        &ZoneEndpointLimits::default(),
    );
    assert!(
        format!("{:?}", refused.err()).contains("a provisional number is never served"),
        "a provisional zone"
    );
    // vacuum guard: channel 1 is its zone's own number, and a free wire number passes
    check_channel_wire_numbers(&dorion, |z| z.0 == 7000).unwrap();
}

/// K349: a zone served by one row of another channel than 1 is a room zone whose rooms tell the client that
/// channel (the Snowball War's row is channel 6); any other zone without a channel 1 is refused at the boot.
#[test]
fn only_a_room_zone_is_served_without_a_channel_one() {
    let rows = rows(vec![
        endpoint(1, 7000, vec![zone(7000, 1)]),
        endpoint(34, 18501, vec![zone(18501, 6)]),
    ]);
    validate_network(&rows, Mode::Development).unwrap();
    let planned = network(&rows);
    check_lone_channels(&planned, |z| z.0 == 18501).unwrap();
    let text = check_lone_channels(&planned, |_| false).unwrap_err();
    assert!(
        text.contains("zone 18501 is served at channel 6 without a channel 1"),
        "{text}"
    );
}

// ------------------------------------------------------------------------------------------------
// The login gateway on channel 2 (Task 17 review N-1)
// ------------------------------------------------------------------------------------------------

#[tokio::test]
async fn select_on_channel_two_names_that_channel_throughout() {
    use ro_db::{AccountRepo, CharacterRepo, MemAccountRepo, MemCharacterRepo, PasswordHash};
    use ro_game::instance::{InstanceHandle, InstanceId};
    use ro_game::world::{
        ChannelKey, ChannelNo, ChannelOpen, EndpointId, WorldConfig, WorldDeps, spawn_world,
    };
    use ro_login::{WorldGateway, ZoneTicket, select_character_response};
    use ro_server::wiring::LoginGateway;
    use ro_util::{Clock, ManualClock};
    use std::collections::HashMap;
    use std::net::SocketAddr;
    use std::sync::Arc;

    let clock = Arc::new(ManualClock::new(1_765_000_000_000));
    let accounts = Arc::new(MemAccountRepo::new(clock.clone()));
    let characters = Arc::new(MemCharacterRepo::new(accounts.clone(), clock.clone()));
    let world = spawn_world(
        WorldConfig {
            credential_ttl_ms: 60_000,
            session_ttl_s: 7_200,
            instance_capacity: 10,
            queue_capacity: std::num::NonZeroUsize::new(16).unwrap(),
        },
        WorldDeps {
            clock: clock.clone() as Arc<dyn Clock>,
            rng: Box::new(<rand::rngs::StdRng as rand::SeedableRng>::seed_from_u64(24)),
            characters: characters.clone(),
        },
    )
    .handle;
    // Dorion is served by its channel 2 only, on endpoint 2, announced on UDP port 7001
    let (tx, _rx) = tokio::sync::mpsc::channel(16);
    let channel_two = ChannelKey::new(ZoneId(7000), ChannelNo::new(2).unwrap());
    let open = ChannelOpen::new(
        channel_two,
        "Dorion",
        EndpointId(2),
        InstanceHandle {
            id: InstanceId(2),
            tx,
        },
    )
    .unwrap();
    world.open_channel(open).await.unwrap();
    let announced = SocketAddr::from((Ipv4Addr::LOCALHOST, 7001));
    let gateway = LoginGateway::new(world, HashMap::from([(EndpointId(2), announced)]));

    // A fixture hash that hashes nothing (not a credential).
    let hash =
        PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
            .unwrap();
    let account = accounts.create("Ali", &hash).await.unwrap();
    let character = characters
        .create(&common::new_character(account.id, "Ali"))
        .await
        .unwrap()
        .id;
    let key = gateway.open_session(&account).await.unwrap();
    let ticket = gateway.select(account.id, &key, character).await.unwrap();
    assert_eq!(
        ticket,
        ZoneTicket {
            zone_ip: IpAddr::V4(Ipv4Addr::LOCALHOST),
            zone_port: 7001,
            zone: ZoneId(7000),
            channel: 2,
            wire_zone: ZoneId(7001),
        }
    );
    // the /select-character body of that ticket names channel 2 throughout (I-2 ruling)
    let body = select_character_response(&common::content(), character, &ticket).unwrap();
    assert_eq!(
        (body.zone_number, body.zone_name.as_str(), body.zone_port),
        (7001, "Dorion 2", 7001)
    );
    // the gateway lists the open channels for /characters (N-4)
    assert_eq!(gateway.open_channels().await.unwrap(), [(ZoneId(7000), 2)]);
}

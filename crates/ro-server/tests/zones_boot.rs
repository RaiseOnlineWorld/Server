//! The Phase 2 zones at boot (Task 24, K113 Q6): the development game-server rows (`ro-import`'s
//! seed, K116) serve Dorion channels 1 and 2, Lunaskar, Protean and Death Valley, each on its own
//! endpoint. The boot plans one instance per channel row with its zone's default level (Task 9,
//! K122) and opens every endpoint; each instance's NMT_Welcome names its level and its 0x35 its zone
//! row and channel; a zone the content cannot open stops the boot. In-memory content (the imported
//! levels are `ro-game::zone_setup_db`'s), no database.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

mod common;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ro_content::{Content, LevelActor, LevelSelection, ValueStatus, ZoneDefinition, ZoneLevel};
use ro_db::{
    CharacterRepo, GameServerNetwork, ListenerRow, MemAccountRepo, MemCharacterRepo, NewGameServer,
    PasswordHash,
};
use ro_game::player::tcp_out::{ServerEvents, SocialPorts};
use ro_game::player::{Player, PlayerEntry, PlayerSession};
use ro_game::unit::ActorId;
use ro_game::zone::world_actors::{ZoneNet, ZoneSetupError};
use ro_game::zone::{TcpEndpoint, UdpEndpoint};
use ro_import::seed::development_game_server;
use ro_server::boot::BootError;
use ro_server::config::{Config, Mode, ZoneEndpointLimits, load_config};
use ro_server::network::{Network, build_network};
use ro_server::wiring::{PlannedInstance, plan_instances};
use ro_util::credential::SessionKey;
use ro_util::{Clock, Gold, ManualClock, ZoneId};

const LUNASKAR: ZoneId = ZoneId(2000);
const PROTEAN: ZoneId = ZoneId(1000);
const DEATH_VALLEY: ZoneId = ZoneId(6000);
/// The level actor every level of the build has (`content.map_replicated_actor`).
const WORLD_SETTINGS: &str = "WorldSettings_1";

/// The zones besides Dorion: number, name, package name, default level (in-memory paths; the
/// imported ones are checked by `ro-game::zone_setup_db`) and the player-kill flag (a value that
/// differs from Dorion's, so the 0x35 check cannot pass on Dorion's row).
const OTHER_ZONES: [(ZoneId, &str, &str, &str, bool); 3] = [
    (
        LUNASKAR,
        "Lunaskar Kingdom",
        "Map_Luferson",
        "/Game/Maps/Lunaskar/L_LunaskarKingdom",
        false,
    ),
    (
        PROTEAN,
        "Protean Kingdom",
        "Map_Elmorad",
        "/Game/Maps/Protean/L_ProteanKingdom",
        false,
    ),
    (
        DEATH_VALLEY,
        "Death Valley",
        "Death_Valley",
        "/Game/Maps/DeathValley/L_IsleOfConquest_Revize",
        true,
    ),
];

fn world_settings() -> LevelActor {
    LevelActor {
        actor_name: WORLD_SETTINGS.to_owned(),
        actor_class: "WorldSettings".to_owned(),
        npc_id: None,
        placement: None,
    }
}

/// Dorion of the common content plus the three other Phase 2 zones; `protean_level` and
/// `protean_actors` say whether Protean has its default level and its level actors.
fn content_with(protean_level: bool, protean_actors: bool) -> Content {
    let mut builder = common::content_builder();
    for (zone, name, packet, level, pk) in OTHER_ZONES {
        builder = builder.zone(ZoneDefinition {
            zone_id: zone,
            zone_name: name.to_owned(),
            zone_packet_name: packet.to_owned(),
            general_chat_id: zone.0,
            trade_chat_id: zone.0,
            is_player_kill_zone: pk,
            ..common::dorion()
        });
        if zone == PROTEAN && !protean_level {
            continue;
        }
        builder = builder.zone_level(ZoneLevel {
            zone_id: zone,
            level_path: level.to_owned(),
            map_name: None,
            level_selection: LevelSelection::Only,
            is_default: true,
            row_status: ValueStatus::Observed,
        });
        if zone == PROTEAN && !protean_actors {
            continue;
        }
        builder = builder.level_actor(level, world_settings());
    }
    builder.build().unwrap()
}

fn content() -> Content {
    content_with(true, true)
}

fn repo_config(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../config")
        .join(name)
}

/// The committed development configuration, without the secrets of the environment.
fn dev_config() -> Config {
    let load = |path: &Path| {
        temp_env::with_vars_unset(["RO_DB_URL", "RO_ADMIN_TOKEN"], || load_config(path))
    };
    load(&repo_config("development.toml")).unwrap()
}

/// The stored form of a row set (the listener ids the database would give).
fn stored(rows: &NewGameServer) -> GameServerNetwork {
    GameServerNetwork {
        server: rows.server.clone(),
        listeners: rows
            .listeners
            .iter()
            .zip(1..)
            .map(|(l, id)| ListenerRow {
                id,
                service: l.service,
                listen_ip: l.listen_ip,
                port: l.port,
                advertised_host: l.advertised_host.clone(),
                tls: l.tls,
                enabled: l.enabled,
                sort_order: l.sort_order,
            })
            .collect(),
        zone_endpoints: rows.zone_endpoints.clone(),
    }
}

fn network_of(rows: &NewGameServer) -> Network {
    build_network(
        &stored(rows),
        std::slice::from_ref(&rows.server),
        Mode::Development,
        64,
        &ZoneEndpointLimits::default(),
    )
    .unwrap()
}

/// The boot's plan of the development rows with `content`.
fn plan(content: &Content) -> Result<Vec<PlannedInstance>, BootError> {
    plan_instances(
        &dev_config(),
        &network_of(&development_game_server()),
        content,
    )
}

/// The plan of the development rows: one instance per Phase 2 channel row (vacuum guard).
fn plans() -> Vec<PlannedInstance> {
    let plans = plan(&content()).unwrap();
    assert_eq!(
        plans.len(),
        5,
        "Dorion 1 and 2, Lunaskar, Protean, Death Valley"
    );
    plans
}

fn default_level(content: &Content, zone: ZoneId) -> String {
    content
        .zones
        .default_level(zone)
        .unwrap()
        .level_path
        .clone()
}

// ------------------------------------------------------------------------------------------------

#[tokio::test]
async fn boot_opens_every_configured_channel_endpoint() {
    // The development rows on free port pairs (the development ports may be in use here); the
    // rows' shape is the seed's.
    let mut rows = development_game_server();
    let mut taken = HashSet::new();
    for endpoint in &mut rows.zone_endpoints {
        endpoint.udp_port = loop {
            let port = common::free_zone_port();
            if taken.insert(port) {
                break port;
            }
        };
    }
    let network = network_of(&rows);
    assert_eq!(network.zone_endpoints.len(), 5);
    // Every endpoint binds its TCP and UDP socket, all at once.
    let mut open = Vec::new();
    for endpoint in &network.zone_endpoints {
        let tcp = TcpEndpoint::bind(endpoint).unwrap();
        let udp = UdpEndpoint::bind(endpoint).unwrap();
        assert_eq!(
            udp.local_addr().unwrap().port(),
            endpoint.udp_bind_addr().port()
        );
        assert_eq!(
            tcp.local_addr().unwrap().port(),
            endpoint.tcp_bind_addr().unwrap().port()
        );
        open.push((endpoint.endpoint, tcp, udp));
    }
    // One instance per channel row, on the endpoint of its row, in zone-then-channel order.
    let plans = plan_instances(&dev_config(), &network, &content()).unwrap();
    let served: Vec<(u32, i32, u16, &str, u32)> = plans
        .iter()
        .map(|p| {
            assert!(open.iter().any(|(e, ..)| *e == p.endpoint), "{:?}", p.def);
            (
                p.endpoint.0,
                p.def.zone.0,
                p.def.channel,
                p.def.name.as_str(),
                p.capacity,
            )
        })
        .collect();
    // Seats: 2 per Dorion channel in development (fill-first check, guessed), the default 500
    // elsewhere (K34).
    assert_eq!(
        served,
        [
            (4, 1000, 1, "Protean Kingdom 1", 500),
            (3, 2000, 1, "Lunaskar Kingdom 1", 500),
            (5, 6000, 1, "Death Valley 1", 500),
            (1, 7000, 1, "Dorion 1", 2),
            (2, 7000, 2, "Dorion 2", 2),
        ]
    );
}

#[test]
fn each_instance_uses_its_zone_default_level() {
    let content = content();
    let mut levels = HashSet::new();
    for plan in plans() {
        let expected = default_level(&content, plan.def.zone);
        assert_eq!(plan.setup.level_path, expected, "{:?}", plan.def);
        assert_eq!(plan.setup.zone, plan.def.zone);
        // the level's own WorldSettings actor (content.map_replicated_actor)
        assert_eq!(plan.setup.world_settings.as_deref(), Some(WORLD_SETTINGS));
        levels.insert(expected);
    }
    // vacuum guard: four zones, four levels (both Dorion channels share L_Dorion)
    assert_eq!(levels.len(), 4);
    assert!(levels.contains(common::LEVEL_PATH));
}

#[test]
fn welcome_names_the_zone_level() {
    let content = content();
    let cfg = dev_config();
    let clock = ManualClock::new(1_765_000_000_000);
    for plan in plans() {
        let zone = plan.def.zone;
        let net = ZoneNet::new(
            plan.setup,
            clock.now(),
            cfg.tick_hz,
            cfg.instance.player_actor_ids,
        )
        .unwrap();
        // NMT_Welcome's LevelName is the world's level (`UdpSession::attach`)
        assert_eq!(
            net.level_path(),
            default_level(&content, zone),
            "zone {}",
            zone.0
        );
        assert_eq!(net.wire_zone(), plan.entry.wire_zone);
    }
}

#[tokio::test]
async fn zone_info_matches_the_zone_row_and_channel() {
    let content = content();
    // a Dorion warrior; 0x35 is written by the player, for the zone and channel of its instance
    let clock = Arc::new(ManualClock::new(1_765_000_000_000));
    let accounts = Arc::new(MemAccountRepo::new(clock.clone()));
    let characters = MemCharacterRepo::new(accounts.clone(), clock);
    // A fixture hash that hashes nothing (not a credential).
    let hash =
        PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
            .unwrap();
    let account = ro_db::AccountRepo::create(accounts.as_ref(), "Ali", &hash)
        .await
        .unwrap();
    let id = characters
        .create(&common::new_character(account.id, "Ali"))
        .await
        .unwrap()
        .id;
    let row = characters.load(id).await.unwrap().unwrap();
    let entry = PlayerEntry {
        authority: 0,
        actor_id: ActorId::new(9000).unwrap(),
        bank_money: Gold(0),
        seal_password: None,
        premiums: ro_game::premium::Premiums::default(),
        session: PlayerSession {
            session_key: SessionKey::new("zones-boot".to_owned()),
            session_idx: 1,
            start_time_s: 0,
            from_previous_level: false,
        },
        items: Vec::new(),
        shortcuts: Vec::new(),
        saved_skills: Vec::new(),
        professions: Vec::new(),
        animals: Vec::new(),
        helper: ro_db::CharacterHelper::default(),
        auto_loot: None,
        unlocked_skills: Vec::new(),
    };
    let player = Player::from_row(&row, entry, &content).unwrap();
    let social = SocialPorts {
        chat_url: "https://chat.example.test:8443/".to_owned(),
        auction_url: "https://auction.example.test:8444/".to_owned(),
        clan_url: "https://clan.example.test:2096/".to_owned(),
    };
    let mut seen = Vec::new();
    for plan in plans() {
        let zone = content.zones.definition(plan.def.zone).unwrap();
        let info = player
            .zone_info(zone, plan.def.channel, &social, ServerEvents::default())
            .unwrap();
        let offset = i32::from(plan.def.channel) - 1;
        assert_eq!(info.zone_number, plan.entry.wire_zone.0, "{:?}", plan.def);
        assert_eq!(info.zone_number, zone.zone_id.0 + offset);
        assert_eq!(info.general_chat_id, zone.general_chat_id + offset);
        assert_eq!(info.trade_chat_id, zone.trade_chat_id + offset);
        assert_eq!(info.zone_name.as_bytes(), plan.entry.name.as_bytes());
        assert_eq!(info.pk_zone, zone.is_player_kill_zone);
        assert_eq!(info.zone_type, zone.zone_type);
        seen.push((info.zone_number, plan.entry.name.clone(), info.pk_zone));
    }
    assert_eq!(
        seen,
        [
            (1000, "Protean Kingdom 1".to_owned(), false),
            (2000, "Lunaskar Kingdom 1".to_owned(), false),
            (6000, "Death Valley 1".to_owned(), true),
            (7000, "Dorion 1".to_owned(), false),
            (7001, "Dorion 2".to_owned(), false),
        ]
    );
}

#[test]
fn boot_refuses_a_zone_without_default_level() {
    // Protean is served by the rows, but the content gives it no default level (K122: a zone
    // without one cannot be opened).
    match plan(&content_with(false, false)) {
        Err(BootError::ZoneSetup(ZoneSetupError::NoLevel(zone))) => assert_eq!(zone, PROTEAN.0),
        other => panic!("expected the refusal of zone 1000, got {other:?}"),
    }
    // vacuum guard: with its level the same rows boot
    assert!(plan(&content()).is_ok());
}

#[test]
fn boot_refuses_a_zone_without_level_actors() {
    // Protean's default level has no placed actor at all (not even its WorldSettings): its
    // level actors were not imported.
    match plan(&content_with(true, false)) {
        Err(BootError::Config(text)) => assert!(
            text.contains(
                "zone 1000 default level /Game/Maps/Protean/L_ProteanKingdom has no WorldSettings or placed actor"
            ),
            "{text}"
        ),
        other => panic!("expected the refusal of zone 1000, got {other:?}"),
    }
}

//! The Phase 2 zones at boot (Task 24, K113 Q6): the development game-server rows (`ro-import`'s
//! seed, K116) serve Dorion channels 1 and 2, Lunaskar, Protean and Death Valley, and since Phase 5
//! Haddar, Hagard, Narungard, Arden Valley and Narun Tower (K219) and the closed zones of Task 5b (Exile Island,
//! Sevenfold, the dungeons and arenas; K271 (2)), each on its own endpoint. The boot plans one instance per channel row with its zone's default level (Task 9,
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

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ro_content::event::EventRows;
use ro_content::event::definition::EventDefinitionRow;
use ro_content::{Content, LevelActor, LevelSelection, ValueStatus, ZoneDefinition, ZoneLevel};
use ro_db::{
    CharacterRepo, GameServerNetwork, ListenerRow, MemAccountRepo, MemCharacterRepo, NewGameServer,
    PasswordHash,
};
use ro_game::player::tcp_out::{ServerEvents, SocialPorts};
use ro_game::player::{Player, PlayerEntry, PlayerSession};
use ro_game::unit::ActorId;
use ro_game::world::EndpointId;
use ro_game::zone::world_actors::{ZoneNet, ZoneSetupError};
use ro_game::zone::{TcpEndpoint, UdpEndpoint};
use ro_import::seed::development_game_server;
use ro_server::boot::BootError;
use ro_server::config::{Config, Mode, ZoneEndpointLimits, load_config};
use ro_server::network::{Network, build_network};
use ro_server::rooms::{ClosedEvent, closed_events, room_endpoints, room_only_zones, room_zones};
use ro_server::wiring::{PlannedInstance, plan_instances};
use ro_util::credential::SessionKey;
use ro_util::{Clock, EventId, Gold, ManualClock, ZoneId};

const LUNASKAR: ZoneId = ZoneId(2000);
const PROTEAN: ZoneId = ZoneId(1000);
const DEATH_VALLEY: ZoneId = ZoneId(6000);
const HADDAR: ZoneId = ZoneId(3000);
const HAGARD: ZoneId = ZoneId(4000);
const NARUN_TOWER: ZoneId = ZoneId(19000);
const NARUNGARD: ZoneId = ZoneId(5000);
const ARDEN_VALLEY: ZoneId = ZoneId(3500);
/// The level actor every level of the build has (`content.map_replicated_actor`).
const WORLD_SETTINGS: &str = "WorldSettings_1";

/// The zones besides Dorion: number, name, package name, default level (in-memory, the levels of client
/// build 2026-12-17, content 0171; the imported ones are checked by `ro-game::zone_setup_db`) and the player-kill flag (a value that
/// differs from Dorion's, so the 0x35 check cannot pass on Dorion's row).
const OTHER_ZONES: [(ZoneId, &str, &str, &str, bool); 24] = [
    (
        LUNASKAR,
        "Lunaskar Kingdom",
        "Map_Luferson",
        "/Game/Maps/REMAKE/LunaskarKingdom/L_LunaskarKingdomNew",
        false,
    ),
    (
        PROTEAN,
        "Protean Kingdom",
        "Map_Elmorad",
        "/Game/Maps/REMAKE/ProteanKingdom/L_ProteanKingdomNew",
        false,
    ),
    (
        DEATH_VALLEY,
        "Death Valley",
        "Death_Valley",
        "/Game/Maps/DeathValley/L_IsleOfConquest_Revize",
        true,
    ),
    (
        HADDAR,
        "Haddar Lighlands",
        "Eslant_Karuss",
        "/Game/Maps/REMAKE/HaddarHagard/L_HaddarLighlandsNew",
        false,
    ),
    (
        HAGARD,
        "Hagard Castle",
        "Eslant_Human",
        "/Game/Maps/REMAKE/HaddarHagard/L_HagardCastleNew",
        false,
    ),
    (
        NARUNGARD,
        "Narungard",
        "Narungard_Map",
        "/Game/Maps/Narungard/L_Narungard",
        true,
    ),
    (
        ARDEN_VALLEY,
        "Arden Valley",
        "L_ArdenValley",
        "/Game/Maps/ArdenValley/L_ArdenValley",
        true,
    ),
    (
        NARUN_TOWER,
        "Narun Tower",
        "AbysAna",
        "/Game/Maps/NarunTower/L_NarunTower",
        false,
    ),
    // Phase 5 Task 5b: Exile Island and Sevenfold, closed (K271 (2); their pk flag as the baseline's row)
    (
        ZoneId(5500),
        "Exile Island",
        "Jail_Island",
        "/Game/Maps/JailIsland/L_JailIsland",
        true,
    ),
    (
        ZoneId(7500),
        "Sevenfold",
        "L_SevenFold",
        "/Game/Maps/SevenFold/L_SevenFold",
        false,
    ),
    // Phase 5 Task 5b: the closed dungeons and arenas (their pk flag as their level's Zone Info)
    (
        ZoneId(2500),
        "Titan's Arena",
        "L_ClanBoss_5v5",
        "/Game/Maps/ClanBoss5v5/L_ClanBoss_5v5",
        true,
    ),
    (
        ZoneId(8000),
        "Clan Boss",
        "clan_boss",
        "/Game/Maps/ClanBoss/L_ClanBoss",
        true,
    ),
    (
        ZoneId(8500),
        "Svaland",
        "Svaland",
        "/Game/Maps/Svaland/L_Svaland",
        true,
    ),
    (
        ZoneId(9000),
        "Kaleb's Dungeon",
        "Kaleb_Dungeon",
        "/Game/Maps/KalebDungeon/L_KalebDungeon",
        true,
    ),
    (
        ZoneId(10_000),
        "Crystal Fortress",
        "Crystal_Fortress",
        "/Game/Maps/CrystalFortress/L_CrystalFortress",
        true,
    ),
    (
        ZoneId(11_000),
        "Mount Race",
        "Mount_Run",
        "/Game/Maps/MountRace/L_MountRace",
        true,
    ),
    (
        ZoneId(12_000),
        "Chateau Of Malignant",
        "Chateau_Of_Malignant",
        "/Game/Maps/Inferno/L_InfernoTemple",
        true,
    ),
    (
        ZoneId(13_000),
        "PartyArena",
        "Pvp_BigArena_Party",
        "/Game/Maps/8v8/L_8v8Arena",
        true,
    ),
    // K316 (content 0550): Land of Despair and Dragon's Lair on their guessed levels.
    (
        ZoneId(15_000),
        "Land of Despair",
        "Bdv_MapV001",
        "/Game/Maps/L_SoloDungeon",
        true,
    ),
    (
        ZoneId(15_500),
        "Dragon's Lair",
        "Dungeon_Final",
        "/Game/Maps/ClanDungeon/L_ClanDungeon",
        true,
    ),
    (
        ZoneId(16_500),
        "Arachne's Den",
        "L_LavaDungeon",
        "/Game/Maps/LavaDungeon/L_LavaDungeon",
        true,
    ),
    (
        ZoneId(17_000),
        "Darkness Cavern",
        "Swamp Dungeon",
        "/Game/Maps/SwampDungeon/L_SwampDungeon",
        true,
    ),
    (
        ZoneId(17_500),
        "Abandoners Cave",
        "L_AbondenersCaveDungeon",
        "/Game/Maps/AbondenersCave/MAP/L_AbondenersCaveDungeon",
        true,
    ),
    (
        ZoneId(18_000),
        "DeathMatch",
        "DeathMatch",
        "/Game/Maps/Deathmatch/MAP/L_DeathMatch",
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

/// The Snowball War's zone (K349): its single endpoint row is channel 6, which only a zone of rooms may have
/// (`check_lone_channels`).
const SNOW_WAR: ZoneId = ZoneId(18_501);

/// An event of `zone` that runs in rooms.
fn room_event(id: i32, zone: ZoneId) -> EventDefinitionRow {
    EventDefinitionRow {
        event: EventId(id),
        code: format!("event_{}", id.unsigned_abs()),
        name: "An event".to_owned(),
        module: "dungeon".to_owned(),
        room_type: Some(101),
        zone: Some(zone),
        run_mode: "instance".to_owned(),
        minimum_level: None,
        maximum_level: None,
        minimum_battle_point: None,
        duration_minutes: None,
        preparation_minutes: None,
        pause_minutes: None,
        winning_score: None,
        priority: 0,
        exclusive_group: None,
        rule_override: "{}".to_owned(),
        configuration: r#"{"entry": {"daily": 1}, "minimum_players": 1}"#.to_owned(),
        configuration_version: 1,
        is_enabled: true,
        row_status: ValueStatus::Guessed,
    }
}

/// Dorion of the common content plus [`OTHER_ZONES`] and the Snowball War's room event; `protean_level` and
/// `protean_actors` say whether Protean has its default level and its level actors.
fn content_with(protean_level: bool, protean_actors: bool) -> Content {
    let mut builder = common::content_builder().events(EventRows {
        definitions: vec![room_event(-12, SNOW_WAR)],
        ..EventRows::default()
    });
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
            landing_level_number: None,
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
        temp_env::with_vars_unset(["RO_DB_URL", "RO_ADMIN_TOKEN", "RO_METRICS_TOKEN"], || {
            load_config(path)
        })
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
        26,
        "Dorion 1 and 2, Lunaskar, Protean, Haddar, Arden Valley, Hagard, Narungard, Death Valley, Narun Tower and \
         the 16 closed zones (K316: Land of Despair and Dragon's Lair); SnowWar (K349) is a zone of rooms"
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
    assert_eq!(network.zone_endpoints.len(), 27);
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
            (20, 2500, 1, "Titan's Arena 1", 500),
            (6, 3000, 1, "Haddar Lighlands 1", 500),
            (9, 3500, 1, "Arden Valley 1", 500),
            (7, 4000, 1, "Hagard Castle 1", 500),
            (8, 5000, 1, "Narungard 1", 500),
            (11, 5500, 1, "Exile Island 1", 500),
            (5, 6000, 1, "Death Valley 1", 500),
            (1, 7000, 1, "Dorion 1", 2),
            (2, 7000, 2, "Dorion 2", 2),
            (12, 7500, 1, "Sevenfold 1", 500),
            (21, 8000, 1, "Clan Boss 1", 500),
            (22, 8500, 1, "Svaland 1", 500),
            (23, 9000, 1, "Kaleb's Dungeon 1", 500),
            (28, 10_000, 1, "Crystal Fortress 1", 500),
            (29, 11_000, 1, "Mount Race 1", 500),
            (30, 12_000, 1, "Chateau Of Malignant 1", 500),
            (31, 13_000, 1, "PartyArena 1", 500),
            (24, 15_000, 1, "Land of Despair 1", 500),
            (33, 15_500, 1, "Dragon's Lair 1", 500),
            (25, 16_500, 1, "Arachne's Den 1", 500),
            (26, 17_000, 1, "Darkness Cavern 1", 500),
            (27, 17_500, 1, "Abandoners Cave 1", 500),
            (32, 18_000, 1, "DeathMatch 1", 500),
            (10, 19_000, 1, "Narun Tower 1", 500),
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
    // vacuum guard: twenty-five zones, twenty-five levels (both Dorion channels share L_Dorion)
    assert_eq!(levels.len(), 25);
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
        quests: Vec::new(),
        sign_ins: Vec::new(),
        bingo: Vec::new(),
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
            (2500, "Titan's Arena 1".to_owned(), true),
            (3000, "Haddar Lighlands 1".to_owned(), false),
            (3500, "Arden Valley 1".to_owned(), true),
            (4000, "Hagard Castle 1".to_owned(), false),
            (5000, "Narungard 1".to_owned(), true),
            (5500, "Exile Island 1".to_owned(), true),
            (6000, "Death Valley 1".to_owned(), true),
            (7000, "Dorion 1".to_owned(), false),
            (7001, "Dorion 2".to_owned(), false),
            (7500, "Sevenfold 1".to_owned(), false),
            (8000, "Clan Boss 1".to_owned(), true),
            (8500, "Svaland 1".to_owned(), true),
            (9000, "Kaleb's Dungeon 1".to_owned(), true),
            (10_000, "Crystal Fortress 1".to_owned(), true),
            (11_000, "Mount Race 1".to_owned(), true),
            (12_000, "Chateau Of Malignant 1".to_owned(), true),
            (13_000, "PartyArena 1".to_owned(), true),
            // K316 (content 0550): Land of Despair and Dragon's Lair on their guessed levels.
            (15_000, "Land of Despair 1".to_owned(), true),
            (15_500, "Dragon's Lair 1".to_owned(), true),
            (16_500, "Arachne's Den 1".to_owned(), true),
            (17_000, "Darkness Cavern 1".to_owned(), true),
            (17_500, "Abandoners Cave 1".to_owned(), true),
            (18_000, "DeathMatch 1".to_owned(), true),
            (19_000, "Narun Tower 1".to_owned(), false),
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
                "zone 1000 default level /Game/Maps/REMAKE/ProteanKingdom/L_ProteanKingdomNew has no WorldSettings or placed actor"
            ),
            "{text}"
        ),
        other => panic!("expected the refusal of zone 1000, got {other:?}"),
    }
}

/// Protean as the zone of an event that runs in rooms, and two more such events: one in a zone no endpoint
/// serves, one in a zone with a provisional number (Phase 7 Task 4a).
fn content_with_rooms() -> Content {
    content_with_rooms_and(Vec::new())
}

/// [`content_with_rooms`] plus `events`, with [`CASTLE_LEVEL`] as an event level of Dorion (7000).
fn content_with_rooms_and(events: Vec<EventDefinitionRow>) -> Content {
    // A zone without an endpoint in the development rows (17000 has one since Phase 5 Task 5b).
    let unserved = ZoneId(14_500);
    let provisional = ZoneId(-1);
    let mut builder = common::content_builder().events(EventRows {
        definitions: vec![
            room_event(-1, PROTEAN),
            room_event(-2, unserved),
            room_event(-3, provisional),
            room_event(-12, SNOW_WAR),
        ]
        .into_iter()
        .chain(events)
        .collect(),
        ..EventRows::default()
    });
    let rooms = [(unserved, "Cavern"), (provisional, "Valley")];
    for (zone, name, level) in OTHER_ZONES
        .iter()
        .map(|&(zone, name, _, level, _)| (zone, name, level))
        .chain(rooms.map(|(zone, name)| (zone, name, "/Game/Maps/Room/L_Room")))
    {
        builder = builder
            .zone(ZoneDefinition {
                zone_id: zone,
                zone_name: name.to_owned(),
                zone_packet_name: name.to_owned(),
                general_chat_id: zone.0,
                trade_chat_id: zone.0,
                ..common::dorion()
            })
            .zone_level(ZoneLevel {
                zone_id: zone,
                level_path: level.to_owned(),
                map_name: None,
                level_selection: LevelSelection::Only,
                is_default: true,
                landing_level_number: None,
                row_status: ValueStatus::Observed,
            })
            .level_actor(level, world_settings());
    }
    builder
        .zone_level(ZoneLevel {
            zone_id: ZoneId(7000),
            level_path: CASTLE_LEVEL.to_owned(),
            map_name: None,
            level_selection: LevelSelection::Event,
            is_default: false,
            landing_level_number: None,
            row_status: ValueStatus::Guessed,
        })
        .level_actor(CASTLE_LEVEL, world_settings())
        .build()
        .unwrap()
}

#[test]
fn a_zone_of_rooms_opens_no_channel_and_names_the_endpoint_of_its_rooms() {
    let content = content_with_rooms();
    let network = network_of(&development_game_server());
    let zones: Vec<i32> = plan(&content)
        .unwrap()
        .iter()
        .map(|plan| plan.def.zone.0)
        .collect();
    // Every other zone of the development rows keeps its channels (Phase 5 added the maps and closed zones);
    // Protean opens none.
    assert!(
        !zones.contains(&PROTEAN.0),
        "Protean is a zone of rooms: {zones:?}"
    );
    assert_eq!(
        zones.iter().filter(|zone| **zone == 7000).count(),
        2,
        "vacuum guard: Dorion's two channels"
    );
    let endpoints = room_endpoints(&network, &room_zones(&content));
    assert_eq!(
        endpoints.into_iter().collect::<Vec<_>>(),
        [(PROTEAN, EndpointId(4)), (SNOW_WAR, EndpointId(34))]
    );
}

/// The castle war's level (K399 (1)): an event level of its zone, whose default level is another one.
const CASTLE_LEVEL: &str = "/Game/Maps/CastleDefenceWar/L_CastleDefenceWar";

/// A castle war `id` in `zone`, run as `run_mode`, on `level` (the zone's default level for `None`).
fn castle_war(id: i32, zone: ZoneId, run_mode: &str, level: Option<&str>) -> EventDefinitionRow {
    let named = level.map_or_else(String::new, |level| format!(r#", "level_path": "{level}""#));
    EventDefinitionRow {
        module: "castle_war".to_owned(),
        room_type: None,
        run_mode: run_mode.to_owned(),
        configuration: format!(
            r#"{{"hold_minutes": 30, "maximum_clans": 15, "clan_seats": 30, "maximum_players": 500, "tax_share_percent": 3{named}}}"#
        ),
        ..room_event(id, zone)
    }
}

#[test]
fn the_boot_names_the_events_that_can_open_no_room() {
    let content = content_with_rooms();
    let network = network_of(&development_game_server());
    let endpoints = room_endpoints(&network, &room_zones(&content));
    let channel_zones: BTreeSet<ZoneId> = plan(&content)
        .unwrap()
        .iter()
        .map(|plan| plan.def.zone)
        .collect();
    let closed: Vec<(i32, ClosedEvent)> = closed_events(&content, &endpoints, &channel_zones)
        .into_iter()
        .map(|(event, why)| (event.id.0, why))
        .collect();
    assert_eq!(
        closed,
        [
            (-3, ClosedEvent::NoWireNumber),
            (-2, ClosedEvent::NoEndpoint)
        ]
    );
}

/// K399 (1): an event attached to the instances of its zone runs nowhere when no channel of this server serves the zone,
/// or the zone has no number the client knows; the boot names it and a start is refused, as for an event with rooms.
/// Vacuum guard: the one in Dorion, whose channels open, is not named.
#[test]
fn the_boot_names_the_attached_events_no_channel_serves() {
    let content = content_with_rooms_and(vec![
        castle_war(-30, ZoneId(-1), "attach", None),
        castle_war(-31, ZoneId(14_500), "attach", None),
        castle_war(-32, ZoneId(7000), "attach", None),
    ]);
    let network = network_of(&development_game_server());
    let rooms = room_zones(&content);
    let endpoints = room_endpoints(&network, &rooms);
    let channel_zones: BTreeSet<ZoneId> = plan(&content)
        .unwrap()
        .iter()
        .map(|plan| plan.def.zone)
        .collect();
    assert!(
        channel_zones.contains(&ZoneId(7000)),
        "vacuum guard: Dorion is served"
    );
    let closed: Vec<(i32, ClosedEvent)> = closed_events(&content, &endpoints, &channel_zones)
        .into_iter()
        .map(|(event, why)| (event.id.0, why))
        .collect();
    assert_eq!(
        closed,
        [
            (-31, ClosedEvent::NoEndpoint),
            (-30, ClosedEvent::NoWireNumber),
            (-3, ClosedEvent::NoWireNumber),
            (-2, ClosedEvent::NoEndpoint)
        ]
    );
}

/// K399 (1): a zone whose rooms load another level of it keeps its channels on its default level, and its rooms are
/// reached at the endpoint of its lowest channel row: the castle war's room on its own level of zone 5000 leaves
/// Narungard's channels open (here Dorion stands in for Narungard). Vacuum guard: Protean, whose rooms load its default
/// level, still opens none.
#[test]
fn a_zone_whose_rooms_load_another_level_keeps_its_channels() {
    let content = content_with_rooms_and(vec![castle_war(
        -33,
        ZoneId(7000),
        "instance",
        Some(CASTLE_LEVEL),
    )]);
    let network = network_of(&development_game_server());
    let zones: Vec<i32> = plan(&content)
        .unwrap()
        .iter()
        .map(|plan| plan.def.zone.0)
        .collect();
    assert_eq!(
        zones.iter().filter(|zone| **zone == 7000).count(),
        2,
        "Dorion's two channels stay"
    );
    assert!(
        !zones.contains(&PROTEAN.0),
        "vacuum guard: Protean is a zone of rooms only"
    );
    let only = room_only_zones(&content);
    assert!(
        !only.contains(&ZoneId(7000)) && only.contains(&PROTEAN),
        "{only:?}"
    );
    let dorion_endpoint = network
        .channels
        .iter()
        .find(|row| row.zone == ZoneId(7000))
        .map(|row| row.endpoint)
        .unwrap();
    let endpoints = room_endpoints(&network, &room_zones(&content));
    assert_eq!(endpoints.get(&ZoneId(7000)), Some(&dorion_endpoint));
}

// ------------------------------------------------------------------ channels by load (Phase 8 Task 25)

/// The monster of the reopened channel's level.
const MONSTER: ro_util::NpcId = ro_util::NpcId(52_021);

/// Dorion of the common content with one field slot of [`MONSTER`] on its default level (the level groups
/// spawn on every channel without a channel rule), and the Snowball War's room event.
fn content_with_monster() -> Content {
    use ro_content::{
        NpcStat, NpcTemplate, Placement, RawBoxLife, Rotation, SpawnEntryDef, SpawnGroupRef,
        SpawnPointDef, SpawnPointId, SpawnerClass, Stat,
    };
    let guessed = |value| {
        Some(Stat {
            value,
            status: ValueStatus::Guessed,
        })
    };
    // The Snowball War's room event, as in [`content_with`]: the development rows serve its zone at channel 6
    // alone, which `check_lone_channels` lets pass for a zone of rooms only (K349).
    common::content_builder()
        .events(EventRows {
            definitions: vec![room_event(-12, SNOW_WAR)],
            ..EventRows::default()
        })
        .npc_stat(NpcStat {
            level: guessed(10),
            maximum_health: guessed(1500),
            maximum_mana: guessed(0),
            damage: guessed(60),
            defense: guessed(15),
            ..NpcStat::empty(MONSTER)
        })
        .npc(NpcTemplate {
            npc_id: MONSTER,
            name: "Testmonster".to_owned(),
            actor_class_path: "/Game/MMO/AI/AIBehaviorToolkit/Blueprints/BP_NPC_Base.BP_NPC_Base_C"
                .to_owned(),
            skeletal_mesh_path: String::new(),
            animation_instance_path: String::new(),
            capsule_height_cm: 90.0,
            capsule_radius_cm: 40.0,
            pawn_capsule_height_cm: 90.0,
            pawn_capsule_radius_cm: 40.0,
            scale_x: 1.0,
            scale_y: 1.0,
            scale_z: 1.0,
            family_type: 0,
            npc_title: 0,
            is_target_select_disabled: false,
            box_life: RawBoxLife(0.0),
        })
        .spawn_point(SpawnPointDef {
            id: SpawnPointId {
                level_path: common::LEVEL_PATH.to_owned(),
                slot_object_name: "Field".to_owned(),
            },
            class: SpawnerClass::FieldSlot,
            group: SpawnGroupRef {
                code: "L_Dorion/level".to_owned(),
                is_enabled: true,
                is_level_group: true,
            },
            placement: Placement {
                location_cm: glam::Vec3::new(-100_000.0, -40_000.0, -1300.0),
                rotation: Rotation {
                    pitch_deg: 0.0,
                    yaw_deg: 0.0,
                    roll_deg: 0.0,
                },
            },
            radius_cm: 0.0,
            is_enabled: true,
            is_map_npc: true,
            is_dungeon: false,
            entries: vec![SpawnEntryDef {
                npc: MONSTER,
                count: 1,
                respawn_min_ms: 20_000,
                respawn_max_ms: 20_000,
                corpse_ms: 5_000,
            }],
            untimed_entries: Vec::new(),
            locations: Vec::new(),
        })
        .build()
        .unwrap()
}

/// What a fake instance start was given, and its queue.
type Started = (
    ro_game::instance::InstanceId,
    ro_game::instance::InstanceDef,
    ro_game::zone::world_actors::ZoneSetup,
    tokio::sync::mpsc::Receiver<ro_game::instance::InstanceInput>,
);

/// Records every start instead of running the instance.
#[derive(Default)]
struct RecordedStarts(std::sync::Mutex<Vec<Started>>);

impl ro_server::channel_starter::InstanceStart for RecordedStarts {
    fn start_instance(
        &self,
        id: ro_game::instance::InstanceId,
        def: ro_game::instance::InstanceDef,
        setup: ro_game::zone::world_actors::ZoneSetup,
    ) -> Result<ro_game::instance::InstanceHandle, BootError> {
        let (tx, rx) = tokio::sync::mpsc::channel(8);
        self.0.lock().unwrap().push((id, def, setup, rx));
        Ok(ro_game::instance::InstanceHandle { id, tx })
    }
}

/// The monsters channel `channel` of Dorion schedules at its start in the world `setup`, as the instance's
/// spawn manager does before its first tick (`Instance::populate_zone_npcs`).
fn monsters(
    content: &Content,
    channel: u16,
    setup: &ro_game::zone::world_actors::ZoneSetup,
) -> usize {
    use rand::SeedableRng;
    let config = ro_game::npc::NpcConfig {
        max_per_instance: std::num::NonZeroU32::new(100).unwrap(),
    };
    let mut spawns =
        ro_game::npc::SpawnManager::new(channel, false, setup.spawned_actor_ids, config);
    let mut rng = rand::rngs::StdRng::seed_from_u64(7);
    let at_once = spawns.populate(
        common::DORION,
        &setup.level_path,
        content,
        &mut rng,
        std::time::Instant::now(),
    );
    assert!(at_once.is_empty(), "a field slot waits its first delay");
    spawns.pending()
}

/// The development rows make Dorion (channels 1 and 2) the one pooled zone; the boot opens its first
/// channel and every channel of the other zones, and leaves Dorion 2 to the load.
#[test]
fn the_boot_opens_only_the_first_channel_of_a_pooled_zone() {
    use ro_game::world::ChannelNo;
    use ro_server::channel_starter::boot_channels;
    use ro_server::wiring::ChannelRows;
    let content = content();
    let rows = ChannelRows::new(
        &dev_config(),
        &network_of(&development_game_server()),
        &content,
    )
    .unwrap();
    let pools = rows.pools();
    let dorion = |channels: &[u16]| -> Vec<ChannelNo> {
        channels
            .iter()
            .map(|n| ChannelNo::new(*n).unwrap())
            .collect()
    };
    assert_eq!(
        pools.into_iter().collect::<Vec<_>>(),
        [(common::DORION, dorion(&[1, 2]))]
    );
    let all = plans();
    let opened: Vec<(i32, u16)> = boot_channels(all, &rows.pools())
        .iter()
        .map(|plan| (plan.def.zone.0, plan.def.channel))
        .collect();
    assert_eq!(
        opened.len(),
        25,
        "every planned channel but one: {opened:?}"
    );
    assert!(opened.contains(&(common::DORION.0, 1)), "{opened:?}");
    assert!(!opened.contains(&(common::DORION.0, 2)), "{opened:?}");
    assert!(opened.contains(&(LUNASKAR.0, 1)), "{opened:?}");
}

/// A channel closed by load and needed again (`ro-game::channels` `load`
/// `a_reopened_channel_is_started_anew`) is planned from its row as at the boot and started as a new
/// instance with a new number, whose level has its monsters: the same as when it opened first.
#[test]
fn a_reopened_channel_has_its_monsters() {
    use ro_game::instance::{ChannelStartError, ChannelStarter, InstanceId};
    use ro_game::world::{ChannelKey, ChannelNo};
    use ro_server::channel_starter::ServerChannels;
    use ro_server::rooms::InstanceNumbers;
    use ro_server::wiring::ChannelRows;
    let content = Arc::new(content_with_monster());
    let network = network_of(&development_game_server());
    let cfg = dev_config();
    let rows = ChannelRows::new(&cfg, &network, &content).unwrap();
    let row = *network
        .channels
        .iter()
        .find(|row| row.zone == common::DORION && row.channel == 2)
        .unwrap();
    let announced: std::net::SocketAddr = "192.0.2.7:7001".parse().unwrap();
    let last = plans().iter().map(|plan| plan.id).max().unwrap();
    assert_eq!(last, InstanceId(26));
    let recorded = Arc::new(RecordedStarts::default());
    let starter = ServerChannels::new(
        Arc::clone(&recorded) as Arc<dyn ro_server::channel_starter::InstanceStart>,
        Arc::clone(&content),
        rows,
        std::collections::HashMap::from([(row.endpoint, announced)]),
        Arc::new(InstanceNumbers::after(last)),
        Arc::new(std::sync::OnceLock::new()),
    );
    let second = ChannelKey::new(common::DORION, ChannelNo::new(2).unwrap());
    // Opened, closed by load (its instance stopped by World), and opened again.
    let first = starter.start(second).unwrap();
    let again = starter.start(second).unwrap();
    for (open, id) in [(&first, 27), (&again, 28)] {
        assert_eq!(open.handle.id, InstanceId(id));
        assert_eq!(open.entry.key, second);
        assert_eq!(open.entry.wire_zone, ZoneId(7001));
        assert_eq!(open.entry.name, "Dorion 2");
        assert_eq!(open.endpoint, row.endpoint);
        assert_eq!(open.address, Some(announced));
        // The development `[[channel_capacity]]` of Dorion 2, not `world.instance_capacity` (500).
        assert_eq!(open.capacity, Some(2));
    }
    let started = recorded.0.lock().unwrap();
    assert_eq!(started.len(), 2);
    for (id, def, setup, _) in started.iter() {
        assert!([InstanceId(27), InstanceId(28)].contains(id));
        assert_eq!(
            (def.zone, def.channel, def.name.as_str()),
            (common::DORION, 2, "Dorion 2")
        );
        assert_eq!(setup.channel, 2);
        assert_eq!(setup.level_path, common::LEVEL_PATH);
        assert_eq!(setup.spawned_actor_ids, cfg.instance.spawned_actor_ids);
        // The level's one field slot: its monster is scheduled in the new instance as in the first.
        assert_eq!(monsters(&content, def.channel, setup), 1);
    }
    // Vacuum guard: a level without a spawn point schedules none.
    let bare = common::content();
    let (_, def, setup, _) = &started[1];
    assert_eq!(monsters(&bare, def.channel, setup), 0);
    drop(started);
    // A channel no row serves is never started: no port is made up (K116).
    let third = ChannelKey::new(common::DORION, ChannelNo::new(3).unwrap());
    assert_eq!(
        starter.start(third).unwrap_err(),
        ChannelStartError::NoRow(third)
    );
    assert_eq!(recorded.0.lock().unwrap().len(), 2);
}

/// K274 (3), G-P8-24: World opens a crashed channel again through the same starter, also in a zone with one
/// row, which never opens or closes by load: the starter plans it from its row as the boot did, as a new
/// instance with a new number.
#[test]
fn a_crashed_channel_of_a_single_channel_zone_is_started_as_at_the_boot() {
    use ro_game::instance::{ChannelStarter, InstanceId};
    use ro_game::world::{ChannelKey, ChannelNo};
    use ro_server::channel_starter::ServerChannels;
    use ro_server::rooms::InstanceNumbers;
    use ro_server::wiring::ChannelRows;
    let content = Arc::new(content());
    let network = network_of(&development_game_server());
    let rows = ChannelRows::new(&dev_config(), &network, &content).unwrap();
    // Vacuum guard: Lunaskar is no pooled zone, the boot opened its one channel.
    assert!(!rows.pools().contains_key(&LUNASKAR));
    let boot = plans()
        .into_iter()
        .find(|plan| plan.def.zone == LUNASKAR && plan.def.channel == 1)
        .unwrap();
    let last = plans().iter().map(|plan| plan.id).max().unwrap();
    let recorded = Arc::new(RecordedStarts::default());
    let starter = ServerChannels::new(
        Arc::clone(&recorded) as Arc<dyn ro_server::channel_starter::InstanceStart>,
        Arc::clone(&content),
        rows,
        std::collections::HashMap::new(),
        Arc::new(InstanceNumbers::after(last)),
        Arc::new(std::sync::OnceLock::new()),
    );
    let key = ChannelKey::new(LUNASKAR, ChannelNo::FIRST);
    let again = starter.start(key).unwrap();
    assert_eq!(again.handle.id, InstanceId(last.0 + 1));
    assert_ne!(again.handle.id, boot.id, "a new instance");
    assert_eq!(
        (again.entry.key, again.endpoint, again.capacity),
        (key, boot.endpoint, Some(boot.capacity))
    );
    let started = recorded.0.lock().unwrap();
    assert_eq!(started.len(), 1);
    let (_, def, setup, _) = &started[0];
    assert_eq!((def.zone, def.channel), (LUNASKAR, 1));
    assert_eq!(setup.level_path, boot.setup.level_path);
}

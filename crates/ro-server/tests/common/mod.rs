//! What the boot and wiring tests share: a full Phase 1 configuration, the game-server rows of
//! K116 on loopback with free ports, test certificates generated at run time (no key material in the repository, R-SEC-1), content
//! built in memory (Dorion with its default level), the database rows a character needs, and the
//! client side of a zone TCP login.

#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::num::{NonZeroU64, NonZeroUsize};
use std::path::{Path, PathBuf};
use std::time::Duration;

use bytes::{Bytes, BytesMut};
use glam::Vec3;
use ro_content::test_support::ContentBuilder;
use ro_content::{
    CashShopItem, CashShopLimits, CashShopProduct, CashShopProductId, CharacterClass,
    ClassCoefficient, ClassStart, Content, Item, ItemBase, LevelActor, LevelSelection, Nation,
    PlayerClass, Race, ValueStatus, ZoneDefinition, ZoneLevel,
};
use ro_db::test_support::TestDb;
use ro_db::{
    AccountRepo, AccountRow, Appearance, ChangeOutcome, CharacterRepo, EndpointZone,
    GameServerChange, GameServerRow, GameServerState, ListenerService, MORPH_ARRAY_LEN,
    NewCharacter, NewGameServer, NewListener, PasswordHash, PgAccountRepo, PgCharacterRepo,
    PgGameServerRepo, StartGrant, ZoneEndpointRow,
};
use ro_game::instance::{ActorIdRange, OpenBudget};
use ro_game::interest::InterestConfig;
use ro_game::movement::SpeedCheckConfig;
use ro_game::persist::PersistConfig;
use ro_game::world::{EndpointId, WorldConfig};
use ro_game::zone::remote_actors::InterestTuning;
use ro_net_tcp::{
    CipherKey, Frame, FrameCodec, FrameType, SessionCipher, TcpLimits, read_nonce_frame,
};
use ro_protocol::enums::{
    CashShopCategory, CashShopCurrency, EDungeonType, RoomType, ZoneAbilityType,
};
use ro_protocol::tcp::{LoginPush, LoginRequest};
use ro_protocol::{CLIENT_BUILD, Dir, TcpMessage, decode_tcp, facts};
use ro_server::config::{
    AdminConfig, ChatConfig, Config, DbConfig, InstanceSection, LogConfig, LogFileFormat,
    LoginSection, MailConfig, MetricsConfig, Mode, PartySection, QuestScriptLimitsSection,
    QuestSection, QuestWheelSection, Secret, SocialSection,
};
use ro_util::{CharacterId, ClientBuild, ItemId, ZoneId};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_util::codec::{Decoder, Encoder};

pub const DORION: ZoneId = ZoneId(7000);
pub const LEVEL_PATH: &str = "/Game/Maps/Dorion/L_Dorion";
pub const ENDPOINT: EndpointId = EndpointId(1);
/// The game server of the tests (the config's default `server_id`).
pub const SERVER_ID: i32 = 1;
const KARUS: i32 = 1;
/// `ClassRace::OrcWarriorMale`, `CharacterClass::Warrior`, `EPlayerClass::Warlord`.
const RACE: i32 = 8;
const FAMILY: i32 = 0;
const CLASS: i32 = 106;
/// The drain deadline of a healthy test server: a healthy drain ends as soon as the queue is
/// empty, so a long deadline costs nothing and leaves room on a busy test database.
pub const HEALTHY_DRAIN_DEADLINE_S: u64 = 20;
/// Upper bound of one network wait in these tests (hang guard).
pub const WAIT: Duration = Duration::from_secs(30);

/// Certificate and key files covering `localhost` and every side-service host, and a script folder.
pub struct Certs {
    _dir: tempfile::TempDir,
    /// An empty folder for the quest scripts: the in-memory content has no quest.
    pub quest_scripts: PathBuf,
    pub cert: PathBuf,
    pub key: PathBuf,
    /// The certificate in DER, for a test client that trusts it (the social sockets of
    /// `e2e_social.rs`).
    pub cert_der: Vec<u8>,
    /// An empty folder for the event scripts: the in-memory content has no event.
    pub event_scripts: PathBuf,
}

pub fn certs() -> Certs {
    let mut names = vec!["localhost".to_owned()];
    names.extend(ro_social::tls::TLS_HOSTS.iter().map(|h| (*h).to_owned()));
    let certified = rcgen::generate_simple_self_signed(names).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let cert = dir.path().join("server-cert.pem");
    let key = dir.path().join("server-key.pem");
    let quest_scripts = dir.path().join("quest_scripts");
    std::fs::create_dir(&quest_scripts).unwrap();
    std::fs::write(&cert, certified.cert.pem()).unwrap();
    std::fs::write(&key, certified.signing_key.serialize_pem()).unwrap();
    let event_scripts = dir.path().join("event_scripts");
    std::fs::create_dir(&event_scripts).unwrap();
    Certs {
        _dir: dir,
        quest_scripts,
        cert,
        key,
        cert_der: certified.cert.der().to_vec(),
        event_scripts,
    }
}

/// A UDP port whose TCP partner (`udp_port + tcp.port_offset`) is free as well. The system's
/// ephemeral ports lie too high for the partner to exist (49152.. on Windows), so the candidates
/// come from below them, starting at a point that differs between test processes.
pub fn free_zone_port() -> u16 {
    const FIRST: u16 = 15_000;
    const SPAN: u16 = 25_000;
    let seed = std::process::id()
        ^ std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .subsec_nanos();
    let start = u16::try_from(seed % u32::from(SPAN)).unwrap();
    for step in 0..SPAN {
        let port = FIRST + (start + step) % SPAN;
        let tcp_port = u16::try_from(i64::from(port) + facts::TCP_PORT_OFFSET).unwrap();
        let Ok(_udp) = std::net::UdpSocket::bind(("127.0.0.1", port)) else {
            continue;
        };
        if std::net::TcpListener::bind(("127.0.0.1", tcp_port)).is_ok() {
            return port;
        }
    }
    panic!("no free zone port pair");
}

/// The game-server rows of the tests (K116): every listener on loopback with port 0 (the system
/// chooses), the plain-HTTP listener only in development (production refuses it), and one zone
/// endpoint serving Dorion on `udp_port`, advertised as loopback.
pub fn network_rows(mode: Mode, udp_port: u16) -> NewGameServer {
    let loopback = IpAddr::V4(Ipv4Addr::LOCALHOST);
    let listener = |service: ListenerService| NewListener {
        service,
        listen_ip: loopback,
        port: 0,
        advertised_host: None,
        tls: ro_server::network::service_uses_tls(service),
        enabled: true,
        sort_order: 0,
    };
    let mut listeners = vec![
        listener(ListenerService::LoginTls),
        listener(ListenerService::ChatAuction),
        listener(ListenerService::Clan),
        listener(ListenerService::Subevent),
        listener(ListenerService::GameEvents),
    ];
    if mode == Mode::Development {
        listeners.push(listener(ListenerService::LoginDev));
    }
    NewGameServer {
        server: GameServerRow {
            id: SERVER_ID,
            name: "Test".to_owned(),
            shard_name: "Test".to_owned(),
            state: GameServerState::Open,
            sort_order: 0,
            lan_public_ip: None,
            crafting_recipe_list: None,
        },
        listeners,
        zone_endpoints: vec![ZoneEndpointRow {
            endpoint_id: i32::try_from(ENDPOINT.0).unwrap(),
            listen_ip: loopback,
            advertised_ip: loopback,
            udp_port,
            max_connections: 4096,
            enabled: true,
            zones: vec![EndpointZone {
                zone_id: DORION.0,
                channel: 1,
            }],
        }],
    }
}

/// Writes [`network_rows`] into the (migrated) test database.
pub async fn seed_network(db: &TestDb, mode: Mode) {
    let written = PgGameServerRepo::new(db.pool().clone())
        .insert_if_empty(&network_rows(mode, free_zone_port()))
        .await
        .unwrap();
    assert!(written, "the test database had game-server rows already");
}

/// Gives the test server's zone endpoint a fresh free port pair, when the rows exist (a test of an
/// early boot failure has none, or no schema at all).
pub async fn refresh_zone_port(db: &TestDb) {
    let repo = PgGameServerRepo::new(db.pool().clone());
    let Ok(Some(network)) = repo.network(SERVER_ID).await else {
        return;
    };
    let Some(mut endpoint) = network.zone_endpoints.first().cloned() else {
        return;
    };
    endpoint.udp_port = free_zone_port();
    change_rows(db, GameServerChange::ZoneEndpoint(endpoint)).await;
}

/// Writes `change` to the test server's rows (no rule check: tests may write rows the boot must
/// refuse).
pub async fn change_rows(db: &TestDb, change: GameServerChange) {
    let outcome = PgGameServerRepo::new(db.pool().clone())
        .change(SERVER_ID, move |_| Ok::<_, String>(change))
        .await
        .unwrap();
    assert!(
        matches!(outcome, ChangeOutcome::Changed { .. }),
        "{outcome:?}"
    );
}

/// The zone endpoint row of the test server.
pub async fn zone_row(db: &TestDb) -> ZoneEndpointRow {
    PgGameServerRepo::new(db.pool().clone())
        .network(SERVER_ID)
        .await
        .unwrap()
        .unwrap()
        .zone_endpoints[0]
        .clone()
}

/// Boots with the in-memory content and the configuration `make` builds. The zone port pair is
/// probed free each time (check, then use), so another test process may take it before the boot
/// binds it: a zone endpoint that cannot bind gets a fresh port in the rows, up to three boots.
pub async fn boot_retrying(
    db: &TestDb,
    make: impl Fn() -> Config,
) -> Result<ro_server::boot::Running, ro_server::boot::BootError> {
    let boot = || {
        ro_server::boot::boot_with(
            make(),
            ro_server::boot::ContentSource::Given(Box::new(content())),
        )
    };
    for _ in 0..2 {
        match boot().await {
            Err(ro_server::boot::BootError::Listen { service, .. })
                if service.starts_with("zone endpoint") =>
            {
                refresh_zone_port(db).await;
            }
            other => return other,
        }
    }
    boot().await
}

/// The full configuration (the addresses are rows, [`network_rows`]).
/// The admin token of a production test server (a fixture, not a credential).
pub const ADMIN_TOKEN: &str = "test-admin-token";

/// The salt of the test server's chat and auction hashes (`RO_CHAT_SALT`): made up, not the client's (K417,
/// R-SEC-1).
pub const CHAT_SALT: &str = "made-up-chat-salt";

/// [`CHAT_SALT`] as the side services take it.
pub fn chat_salt() -> ro_social::ChatSalt {
    ro_social::ChatSalt::new(CHAT_SALT).unwrap()
}

pub fn config(db: &TestDb, mode: Mode, build: &str, log_dir: &Path, certs: &Certs) -> Config {
    let tls = ro_login::TlsConfig {
        cert_path: certs.cert.clone(),
        key_path: certs.key.clone(),
        ca_path: None,
    };
    Config {
        client_build: ClientBuild::new(build).unwrap(),
        mode,
        maintenance: false,
        load_test: false,
        gm_networks: None,
        pre_login_salt: None,
        hardware_key: None,
        totp_key: None,
        server_id: SERVER_ID,
        tick_hz: 30,
        // No ground grids: the tests' working directory has no `data/zones` (the boot warns and the
        // NPCs keep their height; the grids are tested in ro-content and ro-game).
        zones_dir: std::path::PathBuf::from("data/zones"),
        // No navmeshes either: every level accepts every position (Phase 8 Task 18).
        navmesh_dir: std::path::PathBuf::from("data/navmesh"),
        event_scripts_dir: certs.event_scripts.clone(),
        quest_scripts_dir: certs.quest_scripts.clone(),
        market_not_ordered_file: std::path::PathBuf::new(),
        web_shop_dir: std::path::PathBuf::new(),
        web_shop_host: "shop.riseonlineworld.com".to_owned(),
        support_ticket_host: String::new(),
        support_ticket_path: "/support".to_owned(),
        server_utc_offset_hours: 3,
        daily_reset_minute_utc: ro_game::game_day::DAILY_RESET_MINUTE_UTC,
        db: DbConfig {
            url: Secret::new(db.url()),
            economy_log_keep_days: 30,
            quest_log_keep_days: 90,
        },
        admin: AdminConfig {
            bind: "127.0.0.1:0".parse().unwrap(),
            // K397 (4): production needs the token, from loopback too; a development test reaches the API
            // from loopback without one. The token is a fixture, not a credential.
            token: (mode == Mode::Production).then(|| Secret::new(ADMIN_TOKEN.to_owned())),
            allowed_cidrs: vec!["127.0.0.0/8".to_owned()],
            debug_calls: false,
            loopback_without_token: mode == Mode::Development,
        },
        metrics: MetricsConfig {
            bind: "127.0.0.1:0".parse().unwrap(),
            token: None,
        },
        mail: MailConfig {
            smtp_host: None,
            smtp_user: None,
            smtp_password: None,
            from: None,
        },
        chat: ChatConfig {
            identity_key: None,
            salt: Some(Secret::new(CHAT_SALT)),
        },
        log: LogConfig {
            dir: log_dir.to_owned(),
            level: "info".to_owned(),
            file_format: LogFileFormat::Json,
            console: false,
            ring_lines: ro_server::logging::ring::MAX_RING_LINES,
            wire_dump: false,
            wire_dump_lines_per_minute: 20,
            max_files: 7,
            max_mib_per_day: 1024,
        },
        login: LoginSection {
            tls,
            session_ttl_s: 7200,
        },
        limits: None,
        panel: None,
        editor: None,
        social: SocialSection {
            max_connections: 16,
            clan_rename_delay_s: 900,
        },
        social_tls: ro_social::TlsConfig {
            cert_path: certs.cert.clone(),
            key_path: certs.key.clone(),
            ca_path: None,
        },
        world: WorldConfig {
            credential_ttl_ms: 60_000,
            session_ttl_s: 7200,
            instance_capacity: 10,
            queue_capacity: NonZeroUsize::new(64).unwrap(),
        },
        instance: InstanceSection {
            inbound_capacity: NonZeroUsize::new(256).unwrap(),
            npc_actor_ids: ActorIdRange {
                first: 257,
                last: 1023,
            },
            spawned_actor_ids: ActorIdRange {
                first: 1024,
                last: 4095,
            },
            player_actor_ids: ActorIdRange {
                first: 4096,
                last: 1_000_000,
            },
        },
        persistence: PersistConfig {
            drain_deadline_s: NonZeroU64::new(HEALTHY_DRAIN_DEADLINE_S).unwrap(),
            ..PersistConfig::default()
        },
        outage: None,
        net: TcpLimits::default(),
        speed_check: SpeedCheckConfig::K91,
        movement: ro_game::movement::MovementSettings::default(),
        violation: None,
        violation_rule: None,
        interest: interest(),
        npc: ro_game::npc::NpcConfig {
            max_per_instance: std::num::NonZeroU32::new(2000).unwrap(),
        },
        items: ro_game::equipment::ItemsConfig {
            permissive_equip: false,
            test_shop_open: false,
            helper_every_channel: false,
            announce_rare_drops: true,
            upgrade_captcha_every: 50,
            macro_captchas_off: false,
        },
        zone_endpoint_limits: None,
        channel_capacity: None,
        // The committed files' values (P9-294).
        quest: QuestSection::default(),
        quest_wheel: QuestWheelSection::default(),
        party: PartySection::default(),
        quest_script_limits: QuestScriptLimitsSection::default(),
    }
}

/// The `[interest]` section of the repository's configurations (docs/phase-2/guessed-values.md).
pub fn interest() -> InterestTuning {
    InterestTuning {
        grid: InterestConfig {
            cell_size_cm: 8000,
            hysteresis_pct: 10,
            max_visible: 128,
            update_every_ticks: 6,
        },
        budget: OpenBudget {
            per_connection_per_tick: 4,
        },
        relevant_timeout_ms: 5000,
        join_classes: vec!["ChatAreaMaradon_C".to_owned(), "ChatArea_Base_C".to_owned()],
    }
}

/// Dorion's `content.zone_definition` row (the observed values).
pub fn dorion() -> ZoneDefinition {
    ZoneDefinition {
        zone_id: DORION,
        zone_name: "Dorion".to_owned(),
        zone_packet_name: "New_Dorion".to_owned(),
        room_type: RoomType::None,
        event_room_type: None,
        dungeon_type: None::<EDungeonType>,
        zone_type: ZoneAbilityType::ZoneAbilityNeutral,
        zone_flags: 0,
        tariff: 10,
        minimum_level: 1,
        maximum_level: 85,
        general_chat_id: DORION.0,
        trade_chat_id: DORION.0,
        loyalty_source: 50,
        loyalty_target: -50,
        is_pvp_coin_drop: false,
        is_add_loyalty_monthly: false,
        is_trade_other_nation: false,
        is_trade_same_nation: true,
        trade_player_merchant: 1,
        is_talk_other_nation: false,
        is_talk_same_nation: true,
        is_attack_same_nation: false,
        is_attack_other_nation: true,
        is_war_zone: false,
        is_friendly_npc: false,
        is_clan_update: true,
        is_blink_enabled: true,
        is_player_kill_zone: false,
        is_player_kill_event_zone: false,
        is_event_zone: false,
        is_block_pawn: false,
        maximum_users: 1000,
        row_status: ValueStatus::Observed,
    }
}

/// Dorion with its default level and WorldSettings actor, and the warrior class.
pub fn content() -> Content {
    content_builder()
        .cash_shop_product(action_point_product())
        .build()
        .unwrap()
}

/// The product the booted server sells for Action Points: number 510 (the database knows it, content
/// 0054), one [`SHOP_ITEM`].
pub const ACTION_POINT_PRODUCT: i32 = 510;
/// Its price.
pub const ACTION_POINT_PRICE: i64 = 300;
/// The item every web shop product of these tests gives (not the real table's).
pub const SHOP_ITEM: ItemId = ItemId(1_000);

fn action_point_product() -> CashShopProduct {
    CashShopProduct {
        id: CashShopProductId(ACTION_POINT_PRODUCT),
        name: "ap".to_owned(),
        description: String::new(),
        price: ACTION_POINT_PRICE,
        currency: CashShopCurrency::ActionPoint,
        old_price: None,
        stock: None,
        limits: CashShopLimits::default(),
        is_on_sale: true,
        is_giftable: true,
        sort_order: 0,
        categories: vec![(CashShopCategory::GloryShop, 0)],
        images: Vec::new(),
        items: vec![CashShopItem {
            item: SHOP_ITEM,
            count: 1,
            use_count: None,
            duration_hours: None,
            bound_hours: 0,
            is_tradable: true,
            is_sellable: true,
            is_bankable: true,
        }],
        premiums: Vec::new(),
    }
}

fn shop_item() -> Item {
    Item {
        item_id: SHOP_ITEM,
        extension_number: 0,
        name: String::new(),
        kind: 97,
        slot: 0,
        race_code: 0,
        class_code: 0,
        required_level: 0,
        weight: 0,
        defense: 0,
        strength_bonus: 0,
        stamina_bonus: 0,
        dexterity_bonus: 0,
        intelligence_bonus: 0,
        charisma_bonus: 0,
        maximum_health_bonus: 0,
        maximum_mana_bonus: 0,
        duration: 0,
        countable: 1,
    }
}

/// The rows of [`content`], to add more before building.
pub fn content_builder() -> ContentBuilder {
    ContentBuilder::new(ClientBuild::new(CLIENT_BUILD).unwrap())
        .item(shop_item())
        .item_base(ItemBase {
            item_base_id: SHOP_ITEM,
            extension_number: 0,
        })
        .zone(dorion())
        .zone_level(ZoneLevel {
            zone_id: DORION,
            level_path: LEVEL_PATH.to_owned(),
            map_name: None,
            level_selection: LevelSelection::Only,
            is_default: true,
            landing_level_number: None,
            row_status: ValueStatus::Observed,
        })
        .level_actor(
            LEVEL_PATH,
            LevelActor {
                actor_name: "WorldSettings_1".to_owned(),
                actor_class: "WorldSettings".to_owned(),
                npc_id: None,
                placement: None,
            },
        )
        .class_coefficient(ClassCoefficient {
            class_code: CLASS,
            short_sword: 0.0,
            sword: 0.0,
            axe: 0.0,
            club: 0.0,
            spear: 0.0,
            pole: 0.0,
            staff: 0.0,
            bow: 0.0,
            jamadar: 0.0,
            health_factor: 0.0026,
            intelligence_mana_factor: 0.0,
            stamina_mana_factor: 0.003,
            defense_factor: 1.0,
            hit_rate: 0.0,
            evasion_rate: 0.0,
        })
        .class_start(ClassStart {
            race: Race::OrcWarriorMale,
            nation: Nation::Karus,
            character_class: CharacterClass::Warrior,
            class: PlayerClass::Warlord,
            strength: 70,
            stamina: 70,
            dexterity: 60,
            intelligence: 50,
            charisma: 40,
            stat_points: 10,
            stat_status: ValueStatus::Observed,
            maximum_health: 41,
            maximum_mana: 21,
            vital_status: ValueStatus::Observed,
            zone_id: DORION,
            location_cm: Vec3::new(-103_610.45, -2891.39, -56.87),
            rotation_yaw_deg: 0.0,
            random_radius_cm: 1880.0,
        })
}

/// The content rows the character's foreign keys need (as ro-game's persistence tests seed them).
pub async fn seed(db: &TestDb) {
    let pool = db.pool();
    sqlx::query("INSERT INTO content.class_coefficient VALUES ($1, 1,1,1,1,1,1,1,1,1,1,1,1,1,1,1) ON CONFLICT DO NOTHING")
        .bind(CLASS)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO content.class_start VALUES
         ($1, $2, $3, $4, 70, 70, 60, 50, 40, 10, 'guessed', 41, 21, 'guessed', 7000, 0, 0, 0, 0, 0)
         ON CONFLICT DO NOTHING",
    )
    .bind(RACE)
    .bind(KARUS)
    .bind(FAMILY)
    .bind(CLASS)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO content.level_exp VALUES (1, 1000) ON CONFLICT DO NOTHING")
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO content.zone_definition VALUES
         ($1, 'z', 'z', 0, NULL, NULL, 0, 0, 0, 1, 100, 0, 0, 0, 0,
          false, false, false, false, 0, false, false, false, false, false, false, false,
          false, false, false, false, false, NULL, 100, NULL, 0, 0, 'guessed', 'test')
         ON CONFLICT DO NOTHING",
    )
    .bind(DORION.0)
    .execute(pool)
    .await
    .unwrap();
}

fn appearance() -> Appearance {
    Appearance {
        skin_color_index: 0,
        eye_index: 2,
        hair_index: 1,
        hair_color: -16_777_216,
        eye_color: -1,
        lip_edge_color: 0,
        lip_center_color: 0,
        eye_shadow_color: 0,
        eyelash_color: 0,
        head_tattoo_image_index: 255,
        tattoo_color: 0,
        mask_scalar: 10,
        fade_distance: 100,
        morph_array: vec![0; MORPH_ARRAY_LEN],
    }
}

/// A new account `login` with one level-1 warrior in Dorion (after [`seed`]).
pub async fn account_with_character(db: &TestDb, login: &str) -> (AccountRow, CharacterId) {
    // A well-formed Argon2id string that hashes nothing (a fixture, not a credential).
    let hash =
        PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
            .unwrap();
    let account = PgAccountRepo::new(db.pool().clone())
        .create(login, &hash)
        .await
        .unwrap();
    let character = PgCharacterRepo::new(db.pool().clone())
        .create(&new_character(account.id, login))
        .await
        .unwrap();
    (account, character.id)
}

/// The level-1 Dorion warrior `<login>_hero` of `account`.
pub fn new_character(account: ro_util::AccountId, login: &str) -> NewCharacter {
    NewCharacter {
        account,
        name: format!("{login}_hero"),
        nation: KARUS,
        race: RACE,
        class: CLASS,
        level: 1,
        experience: 0,
        health: 41,
        mana: 21,
        strength: 70,
        stamina: 70,
        dexterity: 60,
        intelligence: 50,
        charisma: 40,
        stat_points: 10,
        skill_points: [0; 11],
        zone_id: DORION.0,
        position: Vec3::new(-103_610.0, -2891.0, -56.0),
        rotation_yaw: 90.0,
        appearance: appearance(),
        start: StartGrant::default(),
        guessed_fields: vec![],
    }
}

/// The client side of a zone TCP connection: the 0x79/0x78 handshake, then cipher frames.
pub struct ZoneClient {
    io: TcpStream,
    codec: FrameCodec,
    buf: BytesMut,
    cipher: SessionCipher,
}

impl ZoneClient {
    pub async fn connect(addr: SocketAddr) -> Self {
        let io = tokio::time::timeout(WAIT, TcpStream::connect(addr))
            .await
            .unwrap()
            .unwrap();
        Self::handshake(io).await
    }

    /// [`Self::connect`] from the local address `local` (a loopback address of its own per
    /// client: the chat binds a socket by the address of its player's zone login, K128).
    pub async fn connect_from(addr: SocketAddr, local: IpAddr) -> Self {
        let socket = tokio::net::TcpSocket::new_v4().unwrap();
        socket.bind(SocketAddr::new(local, 0)).unwrap();
        let io = tokio::time::timeout(WAIT, socket.connect(addr))
            .await
            .unwrap()
            .unwrap();
        Self::handshake(io).await
    }

    /// The 0x79/0x78 handshake on the connected `io`.
    async fn handshake(mut io: TcpStream) -> Self {
        let mut codec = FrameCodec::new(u16::MAX);
        let mut push = Vec::new();
        TcpMessage::LoginPush(LoginPush {})
            .encode(&mut push)
            .unwrap();
        let mut wire = BytesMut::new();
        codec
            .encode(
                Frame {
                    frame_type: FrameType::Cipher,
                    payload: Bytes::from(push),
                },
                &mut wire,
            )
            .unwrap();
        io.write_all(&wire).await.unwrap();
        let mut buf = BytesMut::new();
        let nonce_frame = tokio::time::timeout(WAIT, async {
            loop {
                if let Some(frame) = codec.decode(&mut buf).unwrap() {
                    break frame;
                }
                assert_ne!(io.read_buf(&mut buf).await.unwrap(), 0, "nonce frame");
            }
        })
        .await
        .unwrap();
        let nonce = read_nonce_frame(&nonce_frame).expect("the first server frame is the nonce");
        Self {
            io,
            codec,
            buf,
            cipher: SessionCipher::new(&CipherKey::from_facts(), &nonce),
        }
    }

    pub async fn send(&mut self, msg: &TcpMessage) {
        let mut payload = Vec::new();
        msg.encode(&mut payload).unwrap();
        self.cipher.apply(&mut payload);
        let mut wire = BytesMut::new();
        self.codec
            .encode(
                Frame {
                    frame_type: FrameType::Cipher,
                    payload: Bytes::from(payload),
                },
                &mut wire,
            )
            .unwrap();
        self.io.write_all(&wire).await.unwrap();
    }

    /// The next s2c message; `None` once the server closed the connection.
    pub async fn recv(&mut self) -> Option<TcpMessage> {
        let frame = tokio::time::timeout(WAIT, async {
            loop {
                if let Some(frame) = self.codec.decode(&mut self.buf).unwrap() {
                    return Some(frame);
                }
                match self.io.read_buf(&mut self.buf).await {
                    Ok(0) | Err(_) => return None,
                    Ok(_) => {}
                }
            }
        })
        .await
        .expect("the server answers or closes in time")?;
        let mut payload = frame.payload.to_vec();
        if frame.frame_type == FrameType::Cipher {
            self.cipher.apply(&mut payload);
        }
        Some(decode_tcp(Dir::S2C, &payload).unwrap())
    }

    /// Logs in as the client does (c2s 0x01, `LoginType=1`) and waits for the accepted s2c 0x01:
    /// the instance has taken the player.
    pub async fn login(&mut self, account: &AccountRow, character: CharacterId, key: &str) {
        let kv = format!(
            "?{}={}?{}={}?{}={}?{}={}?{}={key}?MyHash=?MySecondaryHash=?MyClanId=0",
            facts::TCP_LOGIN_LOGIN_TYPE_OPTION,
            facts::TCP_LOGIN_FIRST_LOGIN_TYPE,
            facts::TCP_LOGIN_USER_ID_OPTION,
            account.id.0,
            facts::TCP_LOGIN_FIRST_LOGIN_CHARACTER_OPTION,
            character.0,
            facts::TCP_LOGIN_ACCOUNT_NAME_OPTION,
            account.login_name,
            facts::TCP_LOGIN_FIRST_LOGIN_CREDENTIAL_OPTION,
        );
        self.send(&TcpMessage::LoginRequest(LoginRequest {
            login_request_kv: kv.into_bytes(),
            cipher_trailer: [0; 4],
            login_tail: Vec::new(),
        }))
        .await;
        match self.recv().await {
            Some(TcpMessage::LoginResult(result)) => assert_eq!(
                i64::from(result.result_code),
                facts::TCP_LOGIN_RESULT_ACCEPTED,
                "zone login accepted"
            ),
            other => panic!("expected s2c 0x01, got {other:?}"),
        }
    }
}

/// The lines of this process's log ring that contain `part`.
pub fn ring_lines(part: &str) -> Vec<String> {
    let ring =
        ro_server::boot::log_ring().expect("the first boot of the process installs the ring");
    ring.tail(ro_server::logging::ring::MAX_RING_LINES)
        .into_iter()
        .filter(|line| line.contains(part))
        .collect()
}

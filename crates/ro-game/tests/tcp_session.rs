//! The zone TCP session in the instance (plan Task 32): the entry of a zone login as a player with
//! its login burst, the answers to the c2s requests, the unknown-opcode policy (K91 item 3) and the
//! leave of a closed connection.
//!
//! The end-to-end tests run World (in-memory repositories), a real instance task and the zone TCP
//! endpoint over loopback; the client speaks the cipher and the frames. The instance-level tests
//! tick an instance by hand and give it a connection over an in-memory stream. Metrics are read
//! from a local Prometheus recorder the components bind their handles to.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use bytes::{Bytes, BytesMut};
use glam::Vec3;
use metrics_exporter_prometheus::{PrometheusBuilder, PrometheusHandle, PrometheusRecorder};
use rand::SeedableRng;
use rand::rngs::StdRng;
use ro_content::{Nation, PlayerClass, Race};
use ro_db::{
    AccountRepo, AccountRow, CharacterRepo, CharacterRow, MemAccountRepo, MemCharacterRepo,
    NewCharacter, PasswordHash, StartGrant,
};
use ro_game::instance::{
    ActorIdRange, Instance, InstanceConfig, InstanceDef, InstanceDeps, InstanceId, InstanceInput,
    LeaveReason, PlayerJoin, WorldNotifier, spawn_instance,
};
use ro_game::movement::SpeedCheckConfig;
use ro_game::nav::AlwaysWalkable;
use ro_game::persist::{PersistConfig, PersistHandle, spawn_writer};
use ro_game::player::tcp_out::{ServerEvents, SocialPorts};
use ro_game::player::{AbnormalType, SPAWN_PROTECTION};
use ro_game::unit::{AsUnit, UnitRef};
use ro_game::world::{
    ChannelKey, ChannelNo, ChannelOpen, EndpointId, SessionAccount, WorldConfig, WorldDeps,
    WorldHandle, spawn_world,
};
use ro_game::zone::{
    EndpointLimits, TcpEndpoint, TcpEndpointDeps, TcpSessionDeps, ZoneEndpointConfig,
};
use ro_net_tcp::{
    CipherKey, Frame, FrameCodec, FrameType, SessionCipher, TcpConn, TcpLimits, TcpWriter,
    read_nonce_frame,
};
use ro_protocol::tcp::{
    ActorSelfCompactRequest, ActorSelfFullRequest, ActorStateDelta, ChatClanSend, ChatGeneralSend,
    ChatPrivateSend, ChatSaySend, ChatYellSend, ClientCleanStatusReport, LoginPush, LoginRequest,
    PingForegroundProcessWatchdog, PingKeepalive, PingSessionInitSkillTokenSeed, PingWidget, Pong,
    PositionSmoothsyncState, PositionSmoothsyncStateSmoothSyncState,
};
use ro_protocol::text::Utf8String;
use ro_protocol::wire_dump::{Body, Flow, Outcome, Peer, WireDump, format_event};
use ro_protocol::{Dir, TcpMessage, decode_tcp, facts};
use ro_util::credential::SessionKey;
use ro_util::{CharacterId, Clock, ManualClock, ZoneId};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::num::{NonZeroU32, NonZeroUsize};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_util::codec::{Decoder, Encoder};

#[path = "tcp_session/client_side.rs"]
mod client_side;
#[path = "tcp_session/end_to_end.rs"]
mod end_to_end;
#[path = "tcp_session/instance_level.rs"]
mod instance_level;
#[path = "tcp_session/spawn_protection.rs"]
mod spawn_protection;
#[path = "tcp_session/wire_log.rs"]
mod wire_log;

use client_side::{keepalive, login, pong, smoothsync};

const DORION: ZoneId = ZoneId(common::DORION);
const ENDPOINT: EndpointId = EndpointId(1);
const QUEUE: usize = 64;
/// The first actor id of the test instance: the first entry gets it (K94 P5).
const FIRST_ACTOR_ID: u64 = 9000;
/// The bank grant of the account's first character (K101), read back with the character.
const BANK_MONEY: i64 = 777;
/// How long a test waits for something that must happen.
const WAIT: Duration = Duration::from_secs(5);
const LOOPBACK: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);
/// A c2s opcode the catalog has no layout for (G-P1-27: one of the cipher-sync noise opcodes).
const UNKNOWN_OPCODE: u8 = 0x45;

// --- Configuration -------------------------------------------------------------------------------

fn instance_config() -> InstanceConfig {
    InstanceConfig {
        tick_hz: NonZeroU32::new(30).unwrap(),
        inbound_capacity: NonZeroUsize::new(QUEUE).unwrap(),
        player_actor_ids: ActorIdRange {
            first: FIRST_ACTOR_ID,
            last: FIRST_ACTOR_ID + 999,
        },
    }
}

fn instance_def() -> InstanceDef {
    InstanceDef {
        name: "Dorion 1".to_owned(),
        zone: DORION,
        channel: 1,
    }
}

fn session_deps_with(content: ro_content::Content) -> TcpSessionDeps {
    TcpSessionDeps {
        content: Arc::new(content),
        social: SocialPorts {
            chat_url: "https://chat.example.test:9443/".to_owned(),
            auction_url: "https://auction.example.test:9444/".to_owned(),
            clan_url: "https://clan.example.test:9096/".to_owned(),
        },
        events: ServerEvents::default(),
        speed_check: SpeedCheckConfig::K91,
        movement: ro_game::movement::MovementConfig::default(),
        wire: WireDump::off(),
        transfers: std::sync::Arc::new(ro_game::world::NoTransfers),
        server_zone: ro_game::server_zone::ServerZone::default(),
        server: ro_game::server_number::ServerNumber::DEVELOPMENT,
    }
}

/// The instance's dependencies; its saves go to `persist` every `save_interval_s` of the default
/// persistence configuration (60 s, K91 (9), guessed).
fn instance_deps(clock: Arc<dyn Clock>, persist: PersistHandle) -> InstanceDeps {
    instance_deps_with(clock, persist, common::content())
}

/// [`instance_deps`] whose session uses `content` (Task 38b: a zone without blink).
fn instance_deps_with(
    clock: Arc<dyn Clock>,
    persist: PersistHandle,
    content: ro_content::Content,
) -> InstanceDeps {
    let (closed, _) = tokio::sync::mpsc::channel(1);
    InstanceDeps {
        config: instance_config(),
        clock,
        nav: Arc::new(AlwaysWalkable),
        systems: Vec::new(),
        world: WorldNotifier::new(closed),
        session: session_deps_with(content),
        persist,
        save_interval: Duration::from_secs(PersistConfig::default().save_interval_s.get()),
        rng: Box::new(<rand::rngs::StdRng as rand::SeedableRng>::seed_from_u64(25)),
        items: ro_game::instance::ItemDeps::new(ro_util::Gold(2_100_000_000)),
    }
}

/// The persistence writer on the accounts' character repository (Task 29).
fn writer(accounts: &Accounts, clock: &Arc<ManualClock>) -> PersistHandle {
    spawn_writer(
        accounts.characters.clone(),
        accounts.characters.clone(),
        PersistConfig::default(),
        clock.clone() as Arc<dyn Clock>,
    )
    .0
}

/// Waits until the final save of `character` is committed: it is the only save that sets
/// `logged_out_at` (Task 29).
async fn wait_for_final_save(
    characters: &MemCharacterRepo,
    character: CharacterId,
) -> CharacterRow {
    tokio::time::timeout(WAIT, async {
        loop {
            if let Some(row) = characters.load(character).await.unwrap()
                && row.logged_out_at.is_some()
            {
                return row;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the final save was never committed")
}

/// `ro_world_failed_final_saves_total`, 0 while it was never incremented.
fn failed_final_saves(handle: &PrometheusHandle) -> f64 {
    sample_opt(handle, "ro_world_failed_final_saves_total", &[]).unwrap_or(0.0)
}

/// The value of the sample of `name` (with or without labels) whose labels contain every one of
/// `labels`, if rendered.
fn sample_opt(handle: &PrometheusHandle, name: &str, labels: &[&str]) -> Option<f64> {
    handle
        .render()
        .lines()
        .filter(|line| {
            line.strip_prefix(name)
                .is_some_and(|rest| rest.starts_with('{') || rest.starts_with(' '))
        })
        .find(|line| labels.iter().all(|l| line.contains(l)))
        .and_then(|line| line.rsplit(' ').next())
        .and_then(|v| v.parse().ok())
}

/// The value of a sample; 0 when it was never rendered (a counter not yet incremented).
fn sample(handle: &PrometheusHandle, name: &str, labels: &[&str]) -> f64 {
    sample_opt(handle, name, labels).unwrap_or(0.0)
}

async fn wait_for_sample(handle: &PrometheusHandle, name: &str, labels: &[&str], value: f64) {
    tokio::time::timeout(WAIT, async {
        while sample(handle, name, labels) != value {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("{name}{labels:?} reaches {value}: {}", handle.render()));
}

// --- World and the accounts ----------------------------------------------------------------------

struct Accounts {
    world: WorldHandle,
    accounts: Arc<MemAccountRepo>,
    characters: Arc<MemCharacterRepo>,
}

fn spawn_accounts(clock: Arc<ManualClock>) -> Accounts {
    let accounts = Arc::new(MemAccountRepo::new(clock.clone()));
    let characters = Arc::new(MemCharacterRepo::new(accounts.clone(), clock.clone()));
    let spawned = spawn_world(
        WorldConfig {
            credential_ttl_ms: 60_000,
            session_ttl_s: 7_200,
            instance_capacity: 10,
            queue_capacity: NonZeroUsize::new(QUEUE).unwrap(),
        },
        WorldDeps {
            clock: clock as Arc<dyn Clock>,
            rng: Box::new(StdRng::seed_from_u64(32)),
            characters: characters.clone(),
        },
    );
    Accounts {
        world: spawned.handle,
        accounts,
        characters,
    }
}

impl Accounts {
    /// An account with one level-1 warrior in Dorion (the content of `common`), whose start grant
    /// puts [`BANK_MONEY`] into the account's bank, and the session key of a selection of it.
    async fn selected(&self, login: &str) -> (AccountRow, CharacterId, SessionKey) {
        let hash = PasswordHash::new(
            "$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU",
        )
        .unwrap();
        let account = self.accounts.create(login, &hash).await.unwrap();
        let row = common::warrior_row();
        let character = ro_db::CharacterRepo::create(
            self.characters.as_ref(),
            &NewCharacter {
                account: account.id,
                name: format!("{login}_hero"),
                nation: i32::from(u8::from(Nation::Karus)),
                race: i32::from(u8::from(Race::OrcWarriorMale)),
                class: i32::from(u8::from(PlayerClass::Warlord)),
                level: 1,
                experience: 0,
                health: row.health,
                mana: row.mana,
                strength: row.strength,
                stamina: row.stamina,
                dexterity: row.dexterity,
                intelligence: row.intelligence,
                charisma: row.charisma,
                stat_points: row.stat_points,
                skill_points: row.skill_points,
                zone_id: DORION.0,
                position: Vec3::new(100.0, -200.0, 300.0),
                rotation_yaw: 90.0,
                appearance: row.appearance.clone(),
                start: StartGrant {
                    bank_money: BANK_MONEY,
                    ..StartGrant::default()
                },
                guessed_fields: vec![],
            },
        )
        .await
        .unwrap()
        .id;
        let key = self
            .world
            .open_session(SessionAccount::from(&account))
            .await
            .unwrap();
        self.world
            .select(account.id, &key, character)
            .await
            .unwrap();
        (account, character, key)
    }
}

// --- The client side of a zone TCP connection ----------------------------------------------------

struct Client<S> {
    io: S,
    codec: FrameCodec,
    buf: BytesMut,
    cipher: SessionCipher,
}

// --- The end-to-end fixture: World, one instance task, the TCP endpoint --------------------------

struct Zone {
    accounts: Accounts,
    addr: SocketAddr,
    metrics: PrometheusHandle,
    _recorder: Arc<PrometheusRecorder>,
}

/// Binds the TCP endpoint whose port is ZonePort + `tcp.port_offset` on a free port.
fn bind_tcp() -> (TcpEndpoint, SocketAddr) {
    for _ in 0..50 {
        let probe = std::net::TcpListener::bind((LOOPBACK, 0)).unwrap();
        let port = probe.local_addr().unwrap().port();
        drop(probe);
        let Ok(udp_port) = u16::try_from(i64::from(port) - facts::TCP_PORT_OFFSET) else {
            continue;
        };
        let cfg = ZoneEndpointConfig {
            endpoint: ENDPOINT,
            bind_ip: LOOPBACK,
            public_ip: LOOPBACK,
            udp_port,
            zone_ids: vec![DORION],
            limits: EndpointLimits::default(),
            sources: ro_util::source_limit::Sources::default(),
        };
        if let Ok(endpoint) = TcpEndpoint::bind(&cfg) {
            let addr = endpoint.local_addr().unwrap();
            return (endpoint, addr);
        }
    }
    panic!("no free port pair for the TCP endpoint");
}

async fn zone() -> Zone {
    zone_with(WireDump::off()).await
}

/// [`zone`] whose endpoint and instance write the development wire log to `wire` (Task 41).
async fn zone_with(wire: WireDump) -> Zone {
    zone_with_systems(wire, Vec::new()).await
}

/// [`zone_with`] whose instance runs `systems` (Task 41 fix round 1: a system that sends).
async fn zone_with_systems(
    wire: WireDump,
    systems: Vec<Box<dyn ro_game::instance::System>>,
) -> Zone {
    let clock = Arc::new(ManualClock::new(1_765_000_000_000));
    let recorder = Arc::new(PrometheusBuilder::new().build_recorder());
    let metrics = recorder.handle();
    let (accounts, handle, endpoint, addr) =
        metrics::with_local_recorder(recorder.as_ref(), || {
            let accounts = spawn_accounts(clock.clone());
            let persist = writer(&accounts, &clock);
            let mut deps = instance_deps(clock.clone() as Arc<dyn Clock>, persist);
            deps.session.wire = wire.clone();
            deps.systems = systems;
            let handle = spawn_instance(InstanceId(1), instance_def(), deps);
            let (endpoint, addr) = bind_tcp();
            (accounts, handle, endpoint, addr)
        });
    accounts
        .world
        .open_channel(
            ChannelOpen::new(
                ChannelKey::new(DORION, ChannelNo::FIRST),
                "Dorion",
                ENDPOINT,
                handle,
            )
            .unwrap(),
        )
        .await
        .unwrap();
    let deps = TcpEndpointDeps {
        conn: TcpConn::new(CipherKey::from_facts(), TcpLimits::default(), clock.clone()),
        rng: Box::new(StdRng::seed_from_u64(18)),
        clock,
        wire,
    };
    tokio::spawn(endpoint.run(accounts.world.clone(), deps));
    Zone {
        accounts,
        addr,
        metrics,
        _recorder: recorder,
    }
}

impl Zone {
    /// A selected account logged in over TCP; the login burst is not read yet.
    async fn logged_in(&self, login_name: &str) -> (Client<TcpStream>, AccountRow, CharacterId) {
        let (account, character, key) = self.accounts.selected(login_name).await;
        let mut client = Client::handshake(TcpStream::connect(self.addr).await.unwrap()).await;
        client.send(&login(&account, character, &key)).await;
        (client, account, character)
    }

    fn players(&self) -> f64 {
        sample(&self.metrics, "ro_instance_players", &["instance_id=\"1\""])
    }
}

// --- Instance level: a hand-ticked instance, a connection over an in-memory stream -----------------

/// A server-side connection over an in-memory stream: the writer half for the instance and the
/// client of the other end. The reader half is dropped, as the endpoint's reader task would be.
async fn duplex_connection(clock: Arc<dyn Clock>) -> (TcpWriter, Client<tokio::io::DuplexStream>) {
    let (server, client) = tokio::io::duplex(1 << 16);
    let conn = TcpConn::new(CipherKey::from_facts(), TcpLimits::default(), clock);
    let accept = conn.accept(server, &mut StdRng::seed_from_u64(3));
    let (client, accepted) = tokio::join!(Client::handshake(client), accept);
    let (_reader, writer) = accepted.unwrap();
    (writer, client)
}

struct Hand {
    accounts: Accounts,
    clock: Arc<ManualClock>,
    instance: Instance,
    tx: tokio::sync::mpsc::Sender<InstanceInput>,
    metrics: PrometheusHandle,
    _recorder: PrometheusRecorder,
}

/// [`hand_ticked`] on `content`.
async fn hand_ticked_with(content: ro_content::Content) -> Hand {
    hand_ticked_in(content, ro_game::server_zone::ServerZone::default()).await
}

/// [`hand_ticked_with`] on a server whose local time is `zone`.
async fn hand_ticked_in(
    content: ro_content::Content,
    zone: ro_game::server_zone::ServerZone,
) -> Hand {
    hand_ticked_over(content, zone, Arc::new(AlwaysWalkable)).await
}

/// [`hand_ticked_in`] over the navigation `nav` of the instance's level (P9-466).
async fn hand_ticked_over(
    content: ro_content::Content,
    zone: ro_game::server_zone::ServerZone,
    nav: Arc<dyn ro_game::nav::NavValidator>,
) -> Hand {
    let clock = Arc::new(ManualClock::new(1_765_000_000_000));
    let recorder = PrometheusBuilder::new().build_recorder();
    let metrics = recorder.handle();
    let (tx, rx) = tokio::sync::mpsc::channel(QUEUE);
    let (accounts, instance) = metrics::with_local_recorder(&recorder, || {
        let accounts = spawn_accounts(clock.clone());
        let persist = writer(&accounts, &clock);
        let mut deps = instance_deps_with(clock.clone() as Arc<dyn Clock>, persist, content);
        deps.session.server_zone = zone;
        deps.nav = nav;
        let instance = Instance::new(InstanceId(1), instance_def(), deps, rx);
        (accounts, instance)
    });
    // World routes to this instance; the test delivers the inputs itself.
    accounts
        .world
        .open_channel(
            ChannelOpen::new(
                ChannelKey::new(DORION, ChannelNo::FIRST),
                "Dorion",
                ENDPOINT,
                ro_game::instance::InstanceHandle {
                    id: InstanceId(1),
                    tx: tx.clone(),
                },
            )
            .unwrap(),
        )
        .await
        .unwrap();
    Hand {
        accounts,
        clock,
        instance,
        tx,
        metrics,
        _recorder: recorder,
    }
}

impl Hand {
    /// A selected account admitted by World, as the endpoint would deliver it.
    async fn join(
        &self,
        login_name: &str,
    ) -> (PlayerJoin, TcpWriter, Client<tokio::io::DuplexStream>) {
        let (_, character, key) = self.accounts.selected(login_name).await;
        let admission = self
            .accounts
            .world
            .resolve_tcp_login(ENDPOINT, key.as_str(), character)
            .await
            .unwrap();
        let (writer, client) = duplex_connection(self.clock.clone()).await;
        let join = PlayerJoin {
            admission,
            session_key: key,
            tcp_out: writer.sender(),
        };
        (join, writer, client)
    }

    fn tick(&mut self) {
        self.instance.tick(self.clock.now());
    }
}

/// A c2s 0x82 report with the builder's constants and the verdict `text`.
fn clean_status_report(text: &str) -> TcpMessage {
    TcpMessage::ClientCleanStatusReport(ClientCleanStatusReport {
        protected_wrapper_value: 0,
        captured_state_byte: 1,
        builder_const_zero_a: 0,
        builder_const_one_b: 1,
        builder_const_zero_b: 0,
        secondary_text: Utf8String::from(""),
        clean_status_text: Utf8String::from(text),
        builder_const_one_a: 1,
        builder_zero_byte40: 0,
        builder_zero_byte41: 0,
        tertiary_text: Utf8String::from(""),
        builder_zero_byte42: 0,
        builder_zero_byte43: 0,
        builder_zero_byte44: 0,
        builder_const_word48: 0x4527_8546,
        builder_const_word4c: 0x4527_8546,
        builder_const_word50: 0x4527_8546,
    })
}

impl Hand {
    /// Delivers a c2s message of `character` and ticks.
    fn deliver(&mut self, character: CharacterId, msg: TcpMessage) {
        // As the player's current connection reads it.
        let admission = self
            .instance
            .player(self.instance.player_id(character).unwrap())
            .unwrap()
            .admission;
        self.tx
            .try_send(InstanceInput::Tcp {
                character,
                admission,
                msg,
            })
            .unwrap();
        self.tick();
    }
}

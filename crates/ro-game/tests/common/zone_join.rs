//! A hand-ticked instance with a player that entered through the zone TCP login (Task 32's
//! admission path: World with in-memory repositories, a TCP connection over an in-memory stream),
//! for the UDP join tests. After the zone TCP session tests (`tcp_session.rs`).

#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use bytes::{Bytes, BytesMut};
use glam::Vec3;
use rand::SeedableRng;
use rand::rngs::StdRng;
use ro_content::{Nation, PlayerClass, Race};
use ro_db::{
    AccountRepo, AccountRow, MemAccountRepo, MemCharacterRepo, NewCharacter, PasswordHash,
    StartGrant,
};
use ro_game::instance::{
    ActorIdRange, Instance, InstanceConfig, InstanceDef, InstanceDeps, InstanceHandle, InstanceId,
    InstanceInput, PlayerJoin, WorldNotifier,
};
use ro_game::movement::SpeedCheckConfig;
use ro_game::nav::AlwaysWalkable;
use ro_game::persist::{PersistConfig, PersistHandle};
use ro_game::player::tcp_out::{ServerEvents, SocialPorts};
use ro_game::world::{
    AdmissionId, ChannelKey, ChannelNo, ChannelOpen, EndpointId, SessionAccount, WorldConfig,
    WorldDeps, WorldHandle, spawn_world,
};
use ro_game::zone::TcpSessionDeps;
use ro_net_tcp::{
    CipherKey, Frame, FrameCodec, FrameType, Framing, OutboundTcp, SendError, SessionCipher,
    TcpConn, TcpLimits, TcpSender, read_nonce_frame,
};
use ro_protocol::tcp::{LoginPush, Pong};
use ro_protocol::{Dir, TcpMessage, decode_tcp};
use ro_util::credential::SessionKey;
use ro_util::{CharacterId, Clock, ManualClock, ZoneId};
use std::num::{NonZeroU32, NonZeroUsize};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio::sync::mpsc;
use tokio_util::codec::{Decoder, Encoder};

pub const DORION: ZoneId = ZoneId(crate::common::DORION);
/// Hagard Castle, where a purchase from an NPC pays the king's tax of either nation (WP-2.2): a setup of this zone
/// runs as its instance's zone.
pub const HAGARD: ZoneId = ZoneId(4000);
pub const ENDPOINT: EndpointId = EndpointId(1);
pub const QUEUE: usize = 64;
pub const TICK_HZ: u32 = 30;
const WAIT: Duration = Duration::from_secs(5);
/// How long the messages already queued may take to arrive: only a fault or a hung machine needs it.
const DRAIN_LIMIT: Duration = Duration::from_secs(60);
/// What [`TcpClient::drain`] queues behind them; no server answers a ping with these ticks.
const LAST: TcpMessage = TcpMessage::Pong(Pong {
    sub_op: u8::MAX,
    qpc_ticks: u64::MAX,
    widget_ping: true,
});

/// The instance's dependencies. The UDP tests do not persist: the persistence handle has no writer,
/// so a leaving player's final save is refused (writer stopped) and its leave reported `Failed`.
pub fn instance_deps(clock: Arc<dyn Clock>, first_actor_id: u64) -> InstanceDeps {
    instance_deps_with(
        clock,
        first_actor_id,
        ro_protocol::wire_dump::WireDump::off(),
    )
}

/// [`instance_deps`] whose sessions write the development wire log to `wire` (Task 41).
pub fn instance_deps_with(
    clock: Arc<dyn Clock>,
    first_actor_id: u64,
    wire: ro_protocol::wire_dump::WireDump,
) -> InstanceDeps {
    let (closed, _) = mpsc::channel(1);
    InstanceDeps {
        config: InstanceConfig {
            tick_hz: NonZeroU32::new(TICK_HZ).unwrap(),
            inbound_capacity: NonZeroUsize::new(QUEUE).unwrap(),
            player_actor_ids: ActorIdRange {
                first: first_actor_id,
                last: first_actor_id + 999,
            },
        },
        clock,
        nav: Arc::new(AlwaysWalkable),
        systems: Vec::new(),
        world: WorldNotifier::new(closed),
        session: TcpSessionDeps {
            content: Arc::new(crate::common::content()),
            social: SocialPorts {
                chat_url: "https://chat.example.test:9443/".to_owned(),
                auction_url: "https://auction.example.test:9444/".to_owned(),
                clan_url: "https://clan.example.test:9096/".to_owned(),
            },
            events: ServerEvents::default(),
            speed_check: SpeedCheckConfig::K91,
            movement: ro_game::movement::MovementConfig::default(),
            wire,
            transfers: std::sync::Arc::new(ro_game::world::NoTransfers),
            server_zone: ro_game::server_zone::ServerZone::default(),
            server: ro_game::server_number::ServerNumber::DEVELOPMENT,
        },
        persist: PersistHandle::unattached(NonZeroUsize::new(1).unwrap()).0,
        save_interval: Duration::from_secs(PersistConfig::default().save_interval_s.get()),
        rng: Box::new(<rand::rngs::StdRng as rand::SeedableRng>::seed_from_u64(25)),
        items: ro_game::instance::ItemDeps::new(ro_util::Gold(2_100_000_000)),
    }
}

/// The turns [`TcpClient::drain`] gives the other tasks: a message passes two of them (the connection's
/// queue and its writer) on its way into the in-memory stream.
const DRAIN_TURNS: usize = 64;

/// The client side of a zone TCP connection over an in-memory stream.
pub struct TcpClient {
    io: DuplexStream,
    codec: FrameCodec,
    buf: BytesMut,
    cipher: SessionCipher,
    /// The server's end of the outbound queue, once the connection is accepted.
    sender: Option<TcpSender>,
}

impl TcpClient {
    async fn handshake(mut io: DuplexStream) -> Self {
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
        let nonce_frame = loop {
            if let Some(frame) = codec.decode(&mut buf).unwrap() {
                break frame;
            }
            assert_ne!(io.read_buf(&mut buf).await.unwrap(), 0, "nonce frame");
        };
        let nonce = read_nonce_frame(&nonce_frame).expect("the first server frame is the nonce");
        Self {
            io,
            codec,
            buf,
            cipher: SessionCipher::new(&CipherKey::from_facts(), &nonce),
            sender: None,
        }
    }

    /// Whether the server closes the connection within `wait` (messages before the close are read
    /// and dropped).
    pub async fn closed_within(&mut self, wait: Duration) -> bool {
        // The server may close by dropping its sender: this one must not hold the queue open.
        self.sender = None;
        let closed = tokio::time::timeout(wait, async {
            loop {
                match self.io.read_buf(&mut self.buf).await {
                    Ok(0) | Err(_) => return,
                    Ok(_) => self.buf.clear(),
                }
            }
        })
        .await;
        closed.is_ok()
    }

    /// The next s2c message; `None` once the server closed the connection or nothing came within
    /// `wait`.
    pub async fn recv_within(&mut self, wait: Duration) -> Option<TcpMessage> {
        let frame = tokio::time::timeout(wait, async {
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
        .ok()??;
        let mut payload = frame.payload.to_vec();
        if frame.frame_type == FrameType::Cipher {
            self.cipher.apply(&mut payload);
        }
        Some(decode_tcp(Dir::S2C, &payload).unwrap())
    }

    /// Every message the server has queued so far, however long the writer takes ([`Self::queued`]), and
    /// what the other tasks of the runtime (World, the writer) queue in the turns they get after it
    /// ([`DRAIN_TURNS`]): it ends when such a round brought nothing. On a closed connection, what came
    /// before the close.
    pub async fn drain(&mut self) -> Vec<TcpMessage> {
        let mut out = self.queued().await;
        loop {
            for _ in 0..DRAIN_TURNS {
                tokio::task::yield_now().await;
            }
            let more = self.queued().await;
            if more.is_empty() {
                return out;
            }
            out.extend(more);
        }
    }

    /// The messages queued up to now: a last one is queued behind them and read up to.
    async fn queued(&mut self) -> Vec<TcpMessage> {
        if let Some(sender) = &self.sender {
            let last = OutboundTcp::Message {
                msg: LAST,
                framing: Framing::Cipher,
            };
            match sender.try_send(last) {
                Ok(()) | Err(SendError::Closed) => {}
                Err(error) => panic!("no place behind the queued messages: {error}"),
            }
        }
        let mut out = Vec::new();
        let read = tokio::time::timeout(DRAIN_LIMIT, async {
            // The outer limit is the shorter one, so `None` is the end of the stream.
            while let Some(msg) = self.recv_within(DRAIN_LIMIT * 2).await {
                if msg == LAST {
                    break;
                }
                out.push(msg);
            }
        })
        .await;
        assert!(
            read.is_ok(),
            "the queued messages did not arrive within {DRAIN_LIMIT:?}: {out:?}"
        );
        out
    }

    /// The next message, which must come.
    pub async fn recv(&mut self) -> TcpMessage {
        self.recv_within(WAIT).await.expect("a message")
    }
}

/// World, an instance ticked by hand, and the player of one zone TCP login in it.
pub struct Zone {
    pub world: WorldHandle,
    pub clock: Arc<ManualClock>,
    pub instance: Instance,
    pub inbound: mpsc::Sender<InstanceInput>,
    pub character: CharacterId,
    pub admission: AdmissionId,
    pub tcp: TcpClient,
    pub accounts: Arc<MemAccountRepo>,
    pub characters: Arc<MemCharacterRepo>,
}

/// One more player of a zone TCP login ([`Zone::login`]).
pub struct Login {
    pub character: CharacterId,
    pub admission: AdmissionId,
    pub tcp: TcpClient,
}

impl Zone {
    /// Logs one more level-1 warrior named `name` into the instance at `position` over the zone TCP
    /// login (its own account), as the first player was; the login burst has been read.
    pub async fn login(&mut self, name: &str, position: Vec3) -> Login {
        login(
            &self.world,
            &self.accounts,
            &self.characters,
            &self.clock,
            &mut self.instance,
            &self.inbound,
            name,
            position,
        )
        .await
    }
}

/// A level-1 warrior of its own account logged in over the zone TCP login (World admission, a TCP
/// connection over an in-memory stream); the login burst has been read.
#[allow(clippy::too_many_arguments)]
pub async fn login(
    world: &WorldHandle,
    accounts: &Arc<MemAccountRepo>,
    characters: &Arc<MemCharacterRepo>,
    clock: &Arc<ManualClock>,
    instance: &mut Instance,
    inbound: &mpsc::Sender<InstanceInput>,
    name: &str,
    position: Vec3,
) -> Login {
    login_with_health(
        world, accounts, characters, clock, instance, inbound, name, position, None,
    )
    .await
}

/// [`login`] of a character stored with `health` (the warrior's when `None`; Phase 3 Task 26: a
/// character saved dead has 0).
#[allow(clippy::too_many_arguments, reason = "test helper: the login's parts")]
pub async fn login_with_health(
    world: &WorldHandle,
    accounts: &Arc<MemAccountRepo>,
    characters: &Arc<MemCharacterRepo>,
    clock: &Arc<ManualClock>,
    instance: &mut Instance,
    inbound: &mpsc::Sender<InstanceInput>,
    name: &str,
    position: Vec3,
    health: Option<i32>,
) -> Login {
    login_after(
        world,
        accounts,
        characters,
        clock,
        instance,
        inbound,
        name,
        position,
        health,
        StartGrant::default(),
        Duration::ZERO,
    )
    .await
}

/// One more player of `zone` named `name`, created with `start` and away for `offline` before it logs
/// in (Phase 4 Task 12: gear that expires meanwhile).
pub async fn login_stored(
    zone: &mut Zone,
    name: &str,
    start: StartGrant,
    offline: Duration,
) -> Login {
    login_after(
        &zone.world,
        &zone.accounts,
        &zone.characters,
        &zone.clock,
        &mut zone.instance,
        &zone.inbound,
        name,
        Vec3::ZERO,
        None,
        start,
        offline,
    )
    .await
}

/// [`login_with_health`] of a character created with `start`, `offline` after its creation.
#[allow(clippy::too_many_arguments, reason = "test helper: the login's parts")]
async fn login_after(
    world: &WorldHandle,
    accounts: &Arc<MemAccountRepo>,
    characters: &Arc<MemCharacterRepo>,
    clock: &Arc<ManualClock>,
    instance: &mut Instance,
    inbound: &mpsc::Sender<InstanceInput>,
    name: &str,
    position: Vec3,
    health: Option<i32>,
    start: StartGrant,
    offline: Duration,
) -> Login {
    let hash =
        PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
            .unwrap();
    let account: AccountRow = accounts.create(name, &hash).await.unwrap();
    let row = crate::common::warrior_row();
    let character = ro_db::CharacterRepo::create(
        characters.as_ref(),
        &NewCharacter {
            account: account.id,
            name: format!("{name}_hero"),
            nation: i32::from(u8::from(Nation::Karus)),
            race: i32::from(u8::from(Race::OrcWarriorMale)),
            class: i32::from(u8::from(PlayerClass::Warlord)),
            level: 1,
            experience: 0,
            health: health.unwrap_or(row.health),
            mana: row.mana,
            strength: row.strength,
            stamina: row.stamina,
            dexterity: row.dexterity,
            intelligence: row.intelligence,
            charisma: row.charisma,
            stat_points: row.stat_points,
            skill_points: row.skill_points,
            // The instance's own zone: Dorion but for Exile Island.
            zone_id: instance.def().zone.0,
            position,
            rotation_yaw: 90.0,
            appearance: row.appearance.clone(),
            start,
            guessed_fields: vec![],
        },
    )
    .await
    .unwrap()
    .id;
    clock.advance(offline);
    let key: SessionKey = world
        .open_session(SessionAccount::from(&account))
        .await
        .unwrap();
    world.select(account.id, &key, character).await.unwrap();
    let admission = world
        .resolve_tcp_login(ENDPOINT, key.as_str(), character)
        .await
        .unwrap();
    let admission_id = admission.admission;

    // The TCP connection over an in-memory stream; the instance writes its writer half.
    let (server, client) = tokio::io::duplex(1 << 16);
    let conn = TcpConn::new(
        CipherKey::from_facts(),
        TcpLimits::default(),
        clock.clone() as Arc<dyn Clock>,
    );
    let accept = conn.accept(server, &mut StdRng::seed_from_u64(3));
    let (mut tcp, accepted) = tokio::join!(TcpClient::handshake(client), accept);
    let (_reader, writer) = accepted.unwrap();
    tcp.sender = Some(writer.sender());
    let join = PlayerJoin {
        admission,
        session_key: key,
        tcp_out: writer.sender(),
    };
    tokio::spawn(writer.run());
    inbound
        .try_send(InstanceInput::PlayerJoin(Box::new(join)))
        .unwrap();
    instance.tick(clock.now());
    assert!(instance.player_id(character).is_some(), "the player is in");
    // The login burst (Task 32).
    for _ in 0..7 {
        tcp.recv().await;
    }
    Login {
        character,
        admission: admission_id,
        tcp,
    }
}

/// An instance whose world replication is set up from `setup`, with one player of the zone TCP
/// login whose entry gets actor id `first_actor_id`. The login burst has been read.
pub async fn zone_with_player(
    setup: ro_game::zone::world_actors::ZoneSetup,
    first_actor_id: u64,
    start_unix_millis: i64,
) -> Zone {
    zone_with_player_wired(
        setup,
        first_actor_id,
        start_unix_millis,
        ro_protocol::wire_dump::WireDump::off(),
    )
    .await
}

/// [`zone_with_player`] whose instance writes the development wire log to `wire` (Task 41).
pub async fn zone_with_player_wired(
    setup: ro_game::zone::world_actors::ZoneSetup,
    first_actor_id: u64,
    start_unix_millis: i64,
    wire: ro_protocol::wire_dump::WireDump,
) -> Zone {
    zone_with_player_in(
        setup,
        first_actor_id,
        start_unix_millis,
        wire,
        None,
        None,
        None,
    )
    .await
}

/// A change of the instance's dependencies before it starts.
type DepsEdit = Box<dyn FnOnce(&mut InstanceDeps)>;

/// [`zone_with_player`] whose instance dependencies `edit` changes before the instance starts (a
/// zone transfer port, Task 27), its metrics registered on `recorder` when given.
pub async fn zone_with_player_using(
    setup: ro_game::zone::world_actors::ZoneSetup,
    first_actor_id: u64,
    start_unix_millis: i64,
    recorder: Option<&metrics_exporter_prometheus::PrometheusRecorder>,
    edit: impl FnOnce(&mut InstanceDeps) + 'static,
) -> Zone {
    zone_with_player_in(
        setup,
        first_actor_id,
        start_unix_millis,
        ro_protocol::wire_dump::WireDump::off(),
        recorder,
        Some(Box::new(edit)),
        None,
    )
    .await
}

/// [`zone_with_player_using`] whose player is stored with `health` (the warrior's when `None`;
/// Phase 3 Task 26: 0 for a character saved dead).
pub async fn zone_with_player_entering(
    setup: ro_game::zone::world_actors::ZoneSetup,
    first_actor_id: u64,
    start_unix_millis: i64,
    recorder: Option<&metrics_exporter_prometheus::PrometheusRecorder>,
    edit: impl FnOnce(&mut InstanceDeps) + 'static,
    health: Option<i32>,
) -> Zone {
    zone_with_player_in(
        setup,
        first_actor_id,
        start_unix_millis,
        ro_protocol::wire_dump::WireDump::off(),
        recorder,
        Some(Box::new(edit)),
        health,
    )
    .await
}

/// [`zone_with_player`] whose instance registers its metrics (violation counters) on `recorder`.
pub async fn zone_with_player_recorded(
    setup: ro_game::zone::world_actors::ZoneSetup,
    first_actor_id: u64,
    start_unix_millis: i64,
    recorder: &metrics_exporter_prometheus::PrometheusRecorder,
) -> Zone {
    zone_with_player_in(
        setup,
        first_actor_id,
        start_unix_millis,
        ro_protocol::wire_dump::WireDump::off(),
        Some(recorder),
        None,
        None,
    )
    .await
}

async fn zone_with_player_in(
    setup: ro_game::zone::world_actors::ZoneSetup,
    first_actor_id: u64,
    start_unix_millis: i64,
    wire: ro_protocol::wire_dump::WireDump,
    recorder: Option<&metrics_exporter_prometheus::PrometheusRecorder>,
    edit: Option<DepsEdit>,
    health: Option<i32>,
) -> Zone {
    let clock = Arc::new(ManualClock::new(start_unix_millis));
    let accounts = Arc::new(MemAccountRepo::new(clock.clone()));
    let characters = Arc::new(MemCharacterRepo::new(accounts.clone(), clock.clone()));
    let world = spawn_world(
        WorldConfig {
            credential_ttl_ms: 60_000,
            session_ttl_s: 7_200,
            instance_capacity: 10,
            queue_capacity: NonZeroUsize::new(QUEUE).unwrap(),
        },
        WorldDeps {
            clock: clock.clone() as Arc<dyn Clock>,
            rng: Box::new(StdRng::seed_from_u64(33)),
            characters: characters.clone(),
        },
    )
    .handle;
    let (inbound, rx) = mpsc::channel(QUEUE);
    let mut deps = instance_deps_with(clock.clone() as Arc<dyn Clock>, first_actor_id, wire);
    if let Some(edit) = edit {
        edit(&mut deps);
    }
    // the instance is the zone's only open channel: the setup's (channel 1 unless a test asks)
    let channel = ChannelNo::new(u16::try_from(setup.channel).unwrap()).unwrap();
    let def = InstanceDef {
        name: format!("Dorion {channel}"),
        // Exile Island and Hagard Castle have rules by their zone (the jail; the kingdom tax of WP-2.2, K412 (7));
        // every other setup is Dorion's.
        zone: if [ro_game::jail::JAIL_ZONE, HAGARD].contains(&setup.zone) {
            setup.zone
        } else {
            DORION
        },
        channel: channel.get(),
    };
    let mut instance = match recorder {
        Some(recorder) => {
            metrics::with_local_recorder(recorder, || Instance::new(InstanceId(1), def, deps, rx))
        }
        None => Instance::new(InstanceId(1), def, deps, rx),
    };
    instance.set_zone(setup).unwrap();
    world
        .open_channel(
            ChannelOpen::new(
                ChannelKey::new(instance.def().zone, channel),
                "Dorion",
                ENDPOINT,
                InstanceHandle {
                    id: InstanceId(1),
                    tx: inbound.clone(),
                },
            )
            .unwrap(),
        )
        .await
        .unwrap();

    // An account with one level-1 warrior in Dorion, selected and logged in.
    let first = login_with_health(
        &world,
        &accounts,
        &characters,
        &clock,
        &mut instance,
        &inbound,
        "Ali",
        Vec3::new(-103_610.0, -2891.0, -56.0),
        health,
    )
    .await;
    Zone {
        world,
        clock,
        instance,
        inbound,
        character: first.character,
        admission: first.admission,
        tcp: first.tcp,
        accounts,
        characters,
    }
}

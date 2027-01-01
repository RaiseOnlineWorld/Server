//! Zone endpoints (Task 31) over loopback sockets: the TCP login with its credential and identity
//! checks (K94 P6), the UDP handshake, NMT login and routing to the instance, the K107 answer to
//! unknown addresses and a client's ICMP reset on the shared UDP socket (Review Focus 2).
//!
//! World is the real one with in-memory repositories; the instance is a fake whose inbound queue
//! the test reads. The UDP side runs the production connection (`UeConnector`, Task 30's
//! `UeConnection`) against a simulated engine client (`common/ue_client.rs`). Violations and drops
//! are read from a local Prometheus recorder that the endpoint binds its metrics to.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "endpoint/hostile.rs"]
mod hostile;
#[path = "endpoint/kick_login.rs"]
mod kick_login;
#[path = "endpoint/limits.rs"]
mod limits;
#[path = "endpoint/refusals.rs"]
mod refusals;
#[path = "common/ue_client.rs"]
mod ue_client;

use bytes::{Bytes, BytesMut};
use glam::Vec3;
use metrics_exporter_prometheus::{PrometheusBuilder, PrometheusHandle};
use rand::SeedableRng;
use rand::rngs::StdRng;
use ro_db::{
    AccountRepo, AccountRow, Appearance, CharacterRepo, MORPH_ARRAY_LEN, MemAccountRepo,
    MemCharacterRepo, NewCharacter, PasswordHash,
};
use ro_game::instance::{InstanceHandle, InstanceId, InstanceInput, LeaveReason, UdpAttach};
use ro_game::world::{
    ChannelKey, ChannelNo, ChannelOpen, EndpointId, SessionAccount, TcpAdmission, WorldConfig,
    WorldDeps, WorldHandle, spawn_world,
};
use ro_game::zone::{
    EndpointLimits, OutboundDatagram, TcpEndpoint, TcpEndpointDeps, UdpEndpoint, UdpEndpointDeps,
    UdpLinkId, UeConnector, ZoneEndpointConfig,
};
use ro_net_tcp::{
    CipherKey, Frame, FrameCodec, FrameType, Framing, OutboundTcp, SessionCipher, TcpConn,
    TcpLimits, read_nonce_frame,
};
use ro_net_ue::packet::write_handshake_datagram;
use ro_net_ue::{Datagram, initial_sequences, read_datagram};
use ro_protocol::enums::EHandshakePacketType;
use ro_protocol::nmt::{Hello, Login, Netspeed, NmtMessage};
use ro_protocol::packet::{
    HANDSHAKE_CURRENT_VERSION, HANDSHAKE_MIN_VERSION, HandshakePacket, NETWORK_FEATURES,
    NETWORK_VERSION, StatelessHeader,
};
use ro_protocol::tcp::{LoginPush, LoginRequest, LoginResult, PingKeepalive};
use ro_protocol::text::AnsiString;
use ro_protocol::ue::UniqueNetId;
use ro_protocol::{Dir, FString, TcpMessage, constants, decode_tcp, facts};
use ro_util::credential::SessionKey;
use ro_util::source_limit::Sources;
use ro_util::{AccountId, CharacterId, Clock, ManualClock, ZoneId};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::num::{NonZeroU64, NonZeroUsize};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpStream, UdpSocket};
use tokio::sync::mpsc;
use tokio_util::codec::{Decoder, Encoder};

const DORION: ZoneId = ZoneId(7000);
const ENDPOINT: EndpointId = EndpointId(1);
const QUEUE: usize = 64;
/// How long a test waits for something that must happen.
const WAIT: Duration = Duration::from_secs(5);
const LOOPBACK: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);
const CLIENT_ID: u8 = 4;

// --- World and the fake instance -----------------------------------------------------------------

struct Fixture {
    world: WorldHandle,
    clock: Arc<ManualClock>,
    accounts: Arc<MemAccountRepo>,
    characters: Arc<MemCharacterRepo>,
    instance: mpsc::Receiver<InstanceInput>,
    /// A sender of the fake instance's queue, to fill it.
    instance_tx: mpsc::Sender<InstanceInput>,
}

async fn fixture() -> Fixture {
    fixture_with_queue(QUEUE).await
}

/// A fixture whose fake instance has an inbound queue of `capacity`.
async fn fixture_with_queue(capacity: usize) -> Fixture {
    let clock = Arc::new(ManualClock::new(1_765_000_000_000));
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
            clock: clock.clone() as Arc<dyn Clock>,
            rng: Box::new(StdRng::seed_from_u64(31)),
            characters: characters.clone(),
        },
    );
    let (tx, instance) = mpsc::channel(capacity);
    let instance_tx = tx.clone();
    spawned
        .handle
        .open_channel(
            ChannelOpen::new(
                ChannelKey::new(DORION, ChannelNo::FIRST),
                "Dorion",
                ENDPOINT,
                InstanceHandle {
                    id: InstanceId(1),
                    tx,
                },
            )
            .unwrap(),
        )
        .await
        .unwrap();
    Fixture {
        world: spawned.handle,
        clock,
        accounts,
        characters,
        instance,
        instance_tx,
    }
}

impl Fixture {
    /// An account with one character in Dorion, its session key and a selection of the character.
    async fn selected(&self, login: &str) -> (AccountRow, CharacterId, SessionKey) {
        let hash = PasswordHash::new(
            "$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU",
        )
        .unwrap();
        let account = self.accounts.create(login, &hash).await.unwrap();
        let character = self
            .characters
            .create(&NewCharacter {
                account: account.id,
                name: format!("{login}_hero"),
                nation: 1,
                race: 12,
                class: 101,
                level: 1,
                experience: 0,
                health: 41,
                mana: 21,
                strength: 100,
                stamina: 60,
                dexterity: 60,
                intelligence: 40,
                charisma: 40,
                stat_points: 0,
                skill_points: [0; 11],
                zone_id: DORION.0,
                position: Vec3::new(100.0, -200.0, 300.0),
                rotation_yaw: 90.0,
                appearance: Appearance {
                    skin_color_index: 1,
                    eye_index: 2,
                    hair_index: 3,
                    hair_color: -4,
                    eye_color: 5,
                    lip_edge_color: 6,
                    lip_center_color: 7,
                    eye_shadow_color: 8,
                    eyelash_color: 9,
                    head_tattoo_image_index: 255,
                    tattoo_color: 10,
                    mask_scalar: 11,
                    fade_distance: 12,
                    morph_array: vec![0; MORPH_ARRAY_LEN],
                },
                start: ro_db::StartGrant::default(),
                guessed_fields: vec![],
            })
            .await
            .unwrap()
            .id;
        let key = self
            .world
            .open_session(SessionAccount::from(&account))
            .await
            .unwrap();
        self.reselect(&account, character, &key).await;
        (account, character, key)
    }

    async fn reselect(&self, account: &AccountRow, character: CharacterId, key: &SessionKey) {
        self.world.select(account.id, key, character).await.unwrap();
    }

    /// The next input of the fake instance, latency marks (`a_latency_mark_...` reads them) and reported
    /// violations (`a_flood_is_reported_...`) left out.
    async fn next_input(&mut self) -> InstanceInput {
        loop {
            let input = self.next_raw_input().await;
            if !matches!(
                input,
                InstanceInput::LatencyProbe(_) | InstanceInput::Violation { .. }
            ) {
                return input;
            }
        }
    }

    async fn next_raw_input(&mut self) -> InstanceInput {
        tokio::time::timeout(WAIT, self.instance.recv())
            .await
            .expect("the instance gets an input in time")
            .expect("the instance queue is open")
    }

    fn assert_no_input(&mut self) {
        while let Ok(input) = self.instance.try_recv() {
            assert!(
                matches!(input, InstanceInput::LatencyProbe(_)),
                "the instance got an unexpected input: {input:?}"
            );
        }
    }
}

fn config_with(udp_port: u16, limits: EndpointLimits, sources: Sources) -> ZoneEndpointConfig {
    ZoneEndpointConfig {
        endpoint: ENDPOINT,
        bind_ip: LOOPBACK,
        public_ip: LOOPBACK,
        udp_port,
        zone_ids: vec![DORION],
        limits,
        sources,
    }
}

// --- Metrics -------------------------------------------------------------------------------------

/// The value of the sample of `name` whose labels contain every one of `labels`, if rendered.
fn sample_opt(handle: &PrometheusHandle, name: &str, labels: &[&str]) -> Option<f64> {
    handle
        .render()
        .lines()
        .filter(|line| line.starts_with(&format!("{name}{{")))
        .find(|line| labels.iter().all(|l| line.contains(l)))
        .and_then(|line| line.rsplit(' ').next())
        .and_then(|v| v.parse().ok())
}

/// The value of the sample of `name` whose labels contain every one of `labels`.
fn sample(handle: &PrometheusHandle, name: &str, labels: &[&str]) -> f64 {
    sample_opt(handle, name, labels)
        .unwrap_or_else(|| panic!("no sample {name} {labels:?} in\n{}", handle.render()))
}

/// Waits until the sample equals `value` (the link gauges are published on the poll timer).
async fn wait_for_sample(handle: &PrometheusHandle, name: &str, labels: &[&str], value: f64) {
    let deadline = tokio::time::Instant::now() + WAIT;
    while sample_opt(handle, name, labels) != Some(value) {
        assert!(
            tokio::time::Instant::now() < deadline,
            "{name} {labels:?} never became {value}"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// The attached-links gauge of the UDP endpoint.
async fn wait_for_attached_links(handle: &PrometheusHandle, value: f64) {
    wait_for_sample(handle, "ro_zone_udp_links", &["stage=\"attached\""], value).await;
}

fn unexpected_messages(handle: &PrometheusHandle) -> f64 {
    sample(
        handle,
        "ro_violations_total",
        &["kind=\"unexpected_message\""],
    )
}

// --- TCP -----------------------------------------------------------------------------------------

/// Binds a TCP endpoint whose port is ZonePort + `tcp.port_offset` with a free port, inside the
/// recorder so its metrics land there.
fn bind_tcp(
    handle: &metrics_exporter_prometheus::PrometheusRecorder,
    limits: EndpointLimits,
    sources: &Sources,
) -> (TcpEndpoint, SocketAddr) {
    for _ in 0..50 {
        let probe = std::net::TcpListener::bind((LOOPBACK, 0)).unwrap();
        let port = probe.local_addr().unwrap().port();
        drop(probe);
        let Ok(udp_port) = u16::try_from(i64::from(port) - facts::TCP_PORT_OFFSET) else {
            continue;
        };
        let bound = metrics::with_local_recorder(handle, || {
            TcpEndpoint::bind(&config_with(udp_port, limits, sources.clone()))
        });
        if let Ok(endpoint) = bound {
            let addr = endpoint.local_addr().unwrap();
            assert_eq!(addr.port(), port, "TCP port = ZonePort + tcp.port_offset");
            return (endpoint, addr);
        }
    }
    panic!("no free port pair for the TCP endpoint");
}

fn tcp_deps(clock: Arc<dyn Clock>) -> TcpEndpointDeps {
    TcpEndpointDeps {
        conn: TcpConn::new(CipherKey::from_facts(), TcpLimits::default(), clock.clone()),
        rng: Box::new(StdRng::seed_from_u64(18)),
        clock,
        wire: ro_protocol::wire_dump::WireDump::off(),
    }
}

/// Starts a TCP endpoint; returns its address and the recorder handle.
fn start_tcp(f: &Fixture) -> (SocketAddr, PrometheusHandle) {
    start_tcp_with(f, EndpointLimits::default())
}

fn start_tcp_with(f: &Fixture, limits: EndpointLimits) -> (SocketAddr, PrometheusHandle) {
    start_tcp_from(f, limits, &Sources::default())
}

/// [`start_tcp_with`], limiting the client addresses `sources` names.
fn start_tcp_from(
    f: &Fixture,
    limits: EndpointLimits,
    sources: &Sources,
) -> (SocketAddr, PrometheusHandle) {
    let recorder = PrometheusBuilder::new().build_recorder();
    let handle = recorder.handle();
    let (endpoint, addr) = bind_tcp(&recorder, limits, sources);
    tokio::spawn(endpoint.run(f.world.clone(), tcp_deps(f.clock.clone())));
    (addr, handle)
}

/// The client side of a zone TCP connection.
struct TcpClient {
    io: TcpStream,
    codec: FrameCodec,
    buf: BytesMut,
    cipher: SessionCipher,
}

impl TcpClient {
    /// Connects and runs the handshake: c2s 0x79 (plain type 0), the s2c nonce frame.
    async fn connect(addr: SocketAddr) -> Self {
        let mut io = TcpStream::connect(addr).await.unwrap();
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
        }
    }

    async fn send(&mut self, msg: &TcpMessage) {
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
    async fn recv(&mut self) -> Option<TcpMessage> {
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
}

/// A c2s 0x01 with `LoginType=1`, the options in the client's order.
fn login(user_id: i64, character: CharacterId, account_name: &str, key: &str) -> TcpMessage {
    let kv = format!(
        "?{}={}?{}={user_id}?{}={}?{}={account_name}?{}={key}?MyHash=?MySecondaryHash=?MyClanId=0",
        facts::TCP_LOGIN_LOGIN_TYPE_OPTION,
        facts::TCP_LOGIN_FIRST_LOGIN_TYPE,
        facts::TCP_LOGIN_USER_ID_OPTION,
        facts::TCP_LOGIN_FIRST_LOGIN_CHARACTER_OPTION,
        character.0,
        facts::TCP_LOGIN_ACCOUNT_NAME_OPTION,
        facts::TCP_LOGIN_FIRST_LOGIN_CREDENTIAL_OPTION,
    );
    TcpMessage::LoginRequest(LoginRequest {
        login_request_kv: kv.into_bytes(),
        cipher_trailer: [0; 4],
        login_tail: Vec::new(),
    })
}

/// The client gets s2c 0x01 refused with the refusal reason, then the connection closes.
async fn assert_refused_and_closed(client: &mut TcpClient) {
    match client.recv().await {
        Some(TcpMessage::LoginResult(result)) => {
            assert_eq!(
                i64::from(result.result_code),
                facts::TCP_LOGIN_RESULT_REFUSED
            );
            assert_eq!(
                result.session_guid.as_bytes(),
                facts::TCP_LOGIN_REFUSAL_REJECTED.as_bytes()
            );
        }
        other => panic!("expected s2c 0x01 refused, got {other:?}"),
    }
    assert!(client.recv().await.is_none(), "the connection is closed");
}

/// A c2s 0x01 with `LoginType=2` (after a zone transfer, Phase 2 Task 27), the options in the
/// client's order (format string 0x149F1B2A0).
fn teleport_login(user_id: i64, character: CharacterId, key: &str, hash: &str) -> TcpMessage {
    let kv = format!(
        "?{}={}?{}={user_id}?{}={}?{}={key}?{}={hash}?MyHash=?MySecondaryHash=?MyClanId=0",
        facts::TCP_LOGIN_LOGIN_TYPE_OPTION,
        facts::TCP_TELEPORT_TOKEN_LOGIN_TYPE,
        facts::TCP_LOGIN_USER_ID_OPTION,
        facts::TCP_LOGIN_FIRST_LOGIN_CHARACTER_OPTION,
        character.0,
        facts::TCP_LOGIN_FIRST_LOGIN_CREDENTIAL_OPTION,
        facts::TCP_TELEPORT_TOKEN_LOGIN_OPTION,
    );
    TcpMessage::LoginRequest(LoginRequest {
        login_request_kv: kv.into_bytes(),
        cipher_trailer: [0; 4],
        login_tail: Vec::new(),
    })
}

/// The client gets s2c 0x01 refused with `reason`, then the connection closes.
async fn assert_refused_with(client: &mut TcpClient, reason: &str) {
    match client.recv().await {
        Some(TcpMessage::LoginResult(result)) => {
            assert_eq!(
                i64::from(result.result_code),
                facts::TCP_LOGIN_RESULT_REFUSED
            );
            assert_eq!(result.session_guid.as_bytes(), reason.as_bytes());
        }
        other => panic!("expected s2c 0x01 refused, got {other:?}"),
    }
    assert!(client.recv().await.is_none(), "the connection is closed");
}

fn expect_join(input: InstanceInput) -> Box<ro_game::instance::PlayerJoin> {
    match input {
        InstanceInput::PlayerJoin(join) => join,
        other => panic!("expected PlayerJoin, got {other:?}"),
    }
}

#[tokio::test]
async fn tcp_login_with_unknown_session_key_is_refused_and_closed() {
    let mut f = fixture().await;
    let (account, character, _key) = f.selected("Ali").await;
    let (addr, _metrics) = start_tcp(&f);

    let mut client = TcpClient::connect(addr).await;
    client
        .send(&login(
            account.id.0,
            character,
            &account.login_name,
            "00112233445566778899aabbccddeeff",
        ))
        .await;
    assert_refused_and_closed(&mut client).await;
    f.assert_no_input();
}

#[tokio::test]
async fn first_tcp_message_other_than_login_is_a_violation() {
    let mut f = fixture().await;
    let (addr, metrics) = start_tcp(&f);

    let mut client = TcpClient::connect(addr).await;
    client
        .send(&TcpMessage::PingKeepalive(PingKeepalive { qpc_ticks: 1 }))
        .await;
    assert!(client.recv().await.is_none(), "closed without an answer");
    assert_eq!(unexpected_messages(&metrics), 1.0);
    f.assert_no_input();
}

#[tokio::test]
async fn tcp_login_with_a_foreign_user_id_or_account_name_is_refused() {
    let mut f = fixture().await;
    let (account, character, key) = f.selected("Ali").await;
    let (addr, metrics) = start_tcp(&f);

    // K94 P6: a valid session key with another account's identity.
    let foreign = [
        (account.id.0 + 1, account.login_name.clone()),
        (account.id.0, format!("{}x", account.login_name)),
    ];
    for (round, (user_id, account_name)) in foreign.iter().enumerate() {
        if round > 0 {
            f.reselect(&account, character, &key).await;
        }
        let mut client = TcpClient::connect(addr).await;
        client
            .send(&login(*user_id, character, account_name, key.as_str()))
            .await;
        assert_refused_and_closed(&mut client).await;
    }
    assert_eq!(unexpected_messages(&metrics), 2.0);
    // Nor does the violation, which names the character of somebody else, reach a ledger (Phase 8
    // Task 19): it would come as `InstanceInput::Violation`.
    f.assert_no_input();

    // The refused admissions ended (NotLoaded): the right identity enters at once, without a
    // handover barrier and without a leave for a player that never joined.
    f.reselect(&account, character, &key).await;
    let mut client = TcpClient::connect(addr).await;
    client
        .send(&login(
            account.id.0,
            character,
            &account.login_name,
            key.as_str(),
        ))
        .await;
    let join = expect_join(f.next_input().await);
    assert_eq!(join.admission.character, character);
    assert_eq!(join.admission.account, account.id);
}

#[tokio::test]
async fn tcp_login_joins_the_instance_and_forwards_messages() {
    let mut f = fixture().await;
    let (account, character, key) = f.selected("Ali").await;
    let (addr, _metrics) = start_tcp(&f);

    let mut client = TcpClient::connect(addr).await;
    client
        .send(&login(
            account.id.0,
            character,
            // The account lookup ignores ASCII case; so does the identity check.
            &account.login_name.to_ascii_uppercase(),
            key.as_str(),
        ))
        .await;
    let join = expect_join(f.next_input().await);
    assert_eq!(join.admission.character, character);
    let admission = join.admission.admission;

    // The instance writes through the connection's sender.
    let accepted = TcpMessage::LoginResult(LoginResult {
        result_code: 1,
        session_guid: AnsiString::from_bytes(b"guid".to_vec()),
    });
    join.tcp_out
        .try_send(OutboundTcp::Message {
            msg: accepted.clone(),
            framing: Framing::from_fact(constants::TCP_FRAME_TYPE_LOGIN_RESULT),
        })
        .unwrap();
    assert_eq!(client.recv().await, Some(accepted));

    // Later messages reach the instance decoded.
    let ping = TcpMessage::PingKeepalive(PingKeepalive { qpc_ticks: 7 });
    client.send(&ping).await;
    match f.next_input().await {
        InstanceInput::Tcp {
            character: c,
            admission: a,
            msg,
        } => {
            assert_eq!(c, character);
            // Tagged with the admission of the connection that read it (G-P2-23).
            assert_eq!(a, admission);
            assert_eq!(msg, ping);
        }
        other => panic!("expected a TCP message, got {other:?}"),
    }

    // The end of the connection is the player's leave.
    drop(client);
    match f.next_input().await {
        InstanceInput::PlayerLeave {
            character: c,
            admission: a,
            reason,
        } => {
            assert_eq!(c, character);
            assert_eq!(a, admission);
            assert_eq!(reason, LeaveReason::Disconnected);
        }
        other => panic!("expected PlayerLeave, got {other:?}"),
    }
}

/// P11-006 (A14, `docs/phase-11/re-p11-a14-p11-005-008.md`): a client whose zone TCP link closes after its login but
/// before the s2c 0x78 never finishes the login, and the server drops the half-open session. Ours: the join that
/// already reached the instance is followed by the ordinary leave of a lost connection, with the same admission, so
/// the instance never keeps a player whose link is gone.
#[tokio::test]
async fn a_link_closed_before_the_login_answer_is_left_as_a_lost_connection() {
    let mut f = fixture().await;
    let (account, character, key) = f.selected("Ali").await;
    let (addr, _metrics) = start_tcp(&f);

    let mut client = TcpClient::connect(addr).await;
    client
        .send(&login(
            account.id.0,
            character,
            &account.login_name,
            key.as_str(),
        ))
        .await;
    let join = expect_join(f.next_input().await);
    assert_eq!(join.admission.character, character);
    let admission = join.admission.admission;

    // The link closes before the instance answered the login.
    drop(client);
    match f.next_input().await {
        InstanceInput::PlayerLeave {
            character: c,
            admission: a,
            reason,
        } => {
            assert_eq!(c, character);
            assert_eq!(a, admission);
            assert_eq!(reason, LeaveReason::Disconnected);
        }
        other => panic!("expected PlayerLeave, got {other:?}"),
    }
}

// --- UDP -----------------------------------------------------------------------------------------

/// A connection datagram of a fresh client without bunches (its content does not matter where
/// it is used: routing, or a connection datagram from an address without link).
fn any_datagram(seq: u16) -> Vec<u8> {
    let mut client = ue_client::Client::new(CLIENT_ID, 0, seq);
    client.packet(&[])
}

/// Starts a UDP endpoint on a free port; returns its address and the recorder handle.
fn start_udp(f: &Fixture) -> (SocketAddr, PrometheusHandle) {
    start_udp_with(f, EndpointLimits::default())
}

/// [`start_udp`] with other limits.
fn start_udp_with(f: &Fixture, limits: EndpointLimits) -> (SocketAddr, PrometheusHandle) {
    start_udp_from(f, limits, Sources::default())
}

/// [`start_udp_with`], limiting the client addresses `sources` names.
fn start_udp_from(
    f: &Fixture,
    limits: EndpointLimits,
    sources: Sources,
) -> (SocketAddr, PrometheusHandle) {
    let recorder = PrometheusBuilder::new().build_recorder();
    let handle = recorder.handle();
    let config = config_with(0, limits, sources);
    let endpoint = metrics::with_local_recorder(&recorder, || UdpEndpoint::bind(&config)).unwrap();
    let addr = endpoint.local_addr().unwrap();
    let deps = UdpEndpointDeps {
        connector: UeConnector,
        handshake_rng: Box::new(StdRng::seed_from_u64(25)),
        rng: Box::new(StdRng::seed_from_u64(31)),
        clock: f.clock.clone() as Arc<dyn Clock>,
        wire: ro_protocol::wire_dump::WireDump::off(),
    };
    tokio::spawn(endpoint.run(f.world.clone(), deps));
    (addr, handle)
}

fn client_packet(packet_type: EHandshakePacketType) -> HandshakePacket {
    HandshakePacket {
        restart_handshake: false,
        min_version: HANDSHAKE_MIN_VERSION,
        cur_version: HANDSHAKE_CURRENT_VERSION,
        packet_type,
        sent_count: 0,
        network_version: Some(NETWORK_VERSION),
        network_features: Some(NETWORK_FEATURES),
        secret_id: Some(0),
        timestamp: Some(0.0),
        cookie: Some([0; 20]),
        orig_cookie: None,
        random_padding: vec![0x5a; 12],
    }
}

fn handshake_datagram(packet: &HandshakePacket) -> Vec<u8> {
    handshake_datagram_as(CLIENT_ID, packet)
}

fn handshake_datagram_as(client_id: u8, packet: &HandshakePacket) -> Vec<u8> {
    let header = StatelessHeader {
        session_id: 0,
        client_id,
        is_handshake: true,
    };
    write_handshake_datagram(&header, packet).unwrap()
}

/// The client side of a zone UDP connection: a socket and, after the handshake, the simulated
/// engine client of the connection.
struct UdpClient {
    socket: UdpSocket,
    server: SocketAddr,
    ue: Option<ue_client::Client>,
}

impl UdpClient {
    async fn new(server: SocketAddr) -> Self {
        Self::at(LOOPBACK, server).await
    }

    /// A client whose address is `ip`.
    async fn at(ip: IpAddr, server: SocketAddr) -> Self {
        Self {
            socket: UdpSocket::bind((ip, 0)).await.unwrap(),
            server,
            ue: None,
        }
    }

    async fn send(&self, bytes: &[u8]) {
        self.socket.send_to(bytes, self.server).await.unwrap();
    }

    async fn recv(&self) -> Vec<u8> {
        let mut buf = vec![0; 2048];
        let (len, from) = tokio::time::timeout(WAIT, self.socket.recv_from(&mut buf))
            .await
            .expect("the server answers in time")
            .unwrap();
        assert_eq!(from, self.server);
        buf.truncate(len);
        buf
    }

    /// The next handshake packet of the server; connection packets still on their way (acks and
    /// keep-alives of the connection's login) are skipped.
    async fn recv_handshake(&self) -> HandshakePacket {
        loop {
            let bytes = self.recv().await;
            if let Datagram::Handshake { packet, .. } = read_datagram(&bytes, Dir::S2C).unwrap() {
                return packet;
            }
        }
    }

    /// The next datagram equal to `expected`; others (acks and keep-alives of the connection's
    /// login) are skipped.
    async fn recv_exactly(&self, expected: &[u8]) {
        while self.recv().await != expected {}
    }

    /// InitialPacket → Challenge → Response → Ack; returns the Ack. The connection's packets
    /// start at the sequences of the Ack's cookie.
    async fn handshake(&mut self) -> HandshakePacket {
        self.respond().await;
        let ack = self.recv_handshake().await;
        assert_eq!(ack.packet_type, EHandshakePacketType::Ack);
        let sequences = initial_sequences(&ack.cookie.expect("the Ack carries the cookie"));
        self.ue = Some(ue_client::Client::new(
            CLIENT_ID,
            sequences.server,
            sequences.client,
        ));
        ack
    }

    /// InitialPacket → Challenge → Response; the Ack is not awaited.
    async fn respond(&self) {
        self.send(&handshake_datagram(&client_packet(
            EHandshakePacketType::InitialPacket,
        )))
        .await;
        let challenge = self.recv_handshake().await;
        assert_eq!(challenge.packet_type, EHandshakePacketType::Challenge);
        let response = HandshakePacket {
            secret_id: challenge.secret_id,
            timestamp: challenge.timestamp,
            cookie: challenge.cookie,
            sent_count: 1,
            ..client_packet(EHandshakePacketType::Response)
        };
        self.send(&handshake_datagram(&response)).await;
    }

    async fn send_control(&mut self, msg: &NmtMessage) {
        let ue = self.ue.as_mut().expect("handshake first");
        let bunch = ue.control(std::slice::from_ref(msg));
        let datagram = ue.packet(&[bunch]);
        self.send(&datagram).await;
    }

    /// The next control message of the server; packets without one (acks, keep-alives) are
    /// read and skipped.
    async fn recv_control(&mut self) -> NmtMessage {
        loop {
            let bytes = self.recv().await;
            let ue = self.ue.as_mut().expect("handshake first");
            let before = ue.control_messages().len();
            ue.receive(&bytes);
            if let Some(msg) = ue.control_messages().get(before) {
                return msg.clone();
            }
        }
    }
}

fn hello() -> NmtMessage {
    NmtMessage::Hello(Hello {
        b_is_little_endian: 1,
        local_network_version: NETWORK_VERSION,
        encryption_token: FString::new(""),
        net_features: NETWORK_FEATURES,
    })
}

// covers: nmt:Upgrade
#[tokio::test]
async fn a_client_of_another_network_version_gets_nmt_upgrade() {
    // UControlChannel: a Hello whose network version differs is answered with NMT_Upgrade, which
    // names the server's version, and the connection is closed (no Challenge).
    let f = fixture().await;
    let (server, metrics) = start_udp(&f);
    let mut client = UdpClient::new(server).await;
    client.handshake().await;
    wait_for_sample(&metrics, "ro_zone_udp_links", &["stage=\"login\""], 1.0).await;
    client
        .send_control(&NmtMessage::Hello(Hello {
            b_is_little_endian: 1,
            local_network_version: NETWORK_VERSION.wrapping_add(1),
            encryption_token: FString::new(""),
            net_features: NETWORK_FEATURES,
        }))
        .await;
    match client.recv_control().await {
        NmtMessage::Upgrade(upgrade) => {
            assert_eq!(upgrade.remote_network_version, NETWORK_VERSION);
            assert_eq!(upgrade.net_features, NETWORK_FEATURES);
        }
        other => panic!("expected NMT_Upgrade, got {other:?}"),
    }
    // The link is closed: no link is left in its login, and a correct Hello from the same address
    // is dropped as a datagram of a closed link instead of being answered with a Challenge.
    wait_for_sample(&metrics, "ro_zone_udp_links", &["stage=\"login\""], 0.0).await;
    client.send_control(&hello()).await;
    wait_for_sample(
        &metrics,
        "ro_zone_udp_dropped_total",
        &["reason=\"recently_closed\""],
        1.0,
    )
    .await;
}

fn nmt_login(guid_hash: &str, account: AccountId) -> NmtMessage {
    NmtMessage::Login(Login {
        client_response: FString::new("0"),
        url: FString::new(&format!(
            "/Game/Maps/Dorion/L_Dorion?{}={}?Name=Ali?{}={guid_hash}",
            facts::TCP_LOGIN_USER_ID_OPTION,
            account.0,
            facts::UDP_TOKEN_LOGIN_OPTION
        )),
        unique_id: UniqueNetId::empty(),
        online_platform_name: FString::new(""),
    })
}

// covers: nmt:Hello nmt:Challenge nmt:Login
#[tokio::test]
async fn udp_datagrams_of_an_admitted_address_reach_the_instance() {
    let mut f = fixture().await;
    let (_account, character, key) = f.selected("Ali").await;
    // The TCP login of the same session (the endpoint's TCP side is tested above).
    let tcp = f
        .world
        .resolve_tcp_login(ENDPOINT, key.as_str(), character)
        .await
        .unwrap();
    let (server, _metrics) = start_udp(&f);

    let mut client = UdpClient::new(server).await;
    client.handshake().await;
    client.send_control(&hello()).await;
    match client.recv_control().await {
        NmtMessage::Challenge(challenge) => {
            let text = challenge.challenge.to_text().unwrap();
            assert_eq!(text.len(), 8, "udp.nmt.challenge_format: 8 hex digits");
            assert!(
                text.chars()
                    .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_lowercase())
            );
        }
        other => panic!("expected NMT_Challenge, got {other:?}"),
    }
    client
        .send_control(&nmt_login(tcp.guid_hash.as_str(), tcp.account))
        .await;

    let attach = match f.next_input().await {
        InstanceInput::UdpAttach(attach) => attach,
        other => panic!("expected UdpAttach, got {other:?}"),
    };
    assert_eq!(attach.character, character);
    assert_eq!(attach.admission, tcp.admission);
    assert_eq!(attach.addr, client.socket.local_addr().unwrap());

    // Datagrams of the admitted address now go to the instance, raw.
    let netspeed = {
        let ue = client.ue.as_mut().unwrap();
        let bunch = ue.control(&[NmtMessage::Netspeed(Netspeed { rate: 100_000 })]);
        ue.packet(&[bunch])
    };
    client.send(&netspeed).await;
    match f.next_input().await {
        InstanceInput::Udp {
            character: c,
            link,
            client_id,
            datagram,
        } => {
            assert_eq!(client_id, CLIENT_ID);
            assert_eq!(c, character);
            assert_eq!(link, attach.link);
            assert_eq!(datagram.as_ref(), netspeed.as_slice());
        }
        other => panic!("expected a UDP datagram, got {other:?}"),
    }

    // The instance's datagrams leave through the endpoint's socket to the client.
    attach
        .out
        .send(OutboundDatagram::Send {
            link: attach.link,
            bytes: vec![0x11, 0x22, 0x33],
        })
        .await
        .unwrap();
    client.recv_exactly(&[0x11, 0x22, 0x33]).await;
}

#[tokio::test]
async fn latency_is_measured_from_arrival_to_send() {
    // The endpoint registers an instance's histogram at its first datagram, in its own task: the
    // recorder of this thread takes it (the test runs on one thread).
    let recorder = PrometheusBuilder::new().build_recorder();
    let latency = recorder.handle();
    let _latency = metrics::set_default_local_recorder(&recorder);
    let mut f = fixture().await;
    let (_character, tcp) = admitted(&f, "Ali").await;
    let (server, metrics) = start_udp(&f);
    let mut client = UdpClient::new(server).await;
    let (_, attached) = attach(&mut f, &mut client, &tcp).await;
    wait_for_attached_links(&metrics, 1.0).await;
    while f.instance.try_recv().is_ok() {}

    let netspeed = {
        let ue = client.ue.as_mut().unwrap();
        let bunch = ue.control(&[NmtMessage::Netspeed(Netspeed { rate: 100_000 })]);
        ue.packet(&[bunch])
    };
    client.send(&netspeed).await;
    // The mark follows its datagram through the instance's queue.
    expect_udp(f.next_raw_input().await, attached.link, &netspeed);
    let InstanceInput::LatencyProbe(probe) = f.next_raw_input().await else {
        panic!("no mark behind the datagram");
    };
    // The tick takes 40 ms on the endpoint's clock and answers with a datagram, then the mark.
    f.clock.advance(Duration::from_millis(40));
    attached
        .out
        .send(OutboundDatagram::Send {
            link: attached.link,
            bytes: vec![0x44],
        })
        .await
        .unwrap();
    attached.out.send(probe.into_mark()).await.unwrap();
    client.recv_exactly(&[0x44]).await;

    let id = ["instance_id=\"1\""];
    wait_for_sample(&latency, "ro_server_latency_seconds_count", &id, 1.0).await;
    let sum = sample(&latency, "ro_server_latency_seconds_sum", &id);
    assert!((sum - 0.04).abs() < 1e-9, "{sum}");
    let sent = sample(
        &metrics,
        "ro_net_bytes_total",
        &["carrier=\"udp\"", "direction=\"out\""],
    );
    assert_eq!(sent, 1.0, "the one byte of the answer");
}

#[tokio::test]
async fn datagram_from_unknown_address_gets_a_restart_handshake_not_a_connection() {
    let mut f = fixture().await;
    let (server, metrics) = start_udp(&f);
    let client = UdpClient::new(server).await;

    // A malformed datagram gets no answer and opens nothing...
    client.send(&[0xff, 0x00]).await;
    // ...a well-formed connection datagram gets a RestartHandshake (K107), and nothing else: the
    // first datagram the client receives is that answer.
    client.send(&any_datagram(9)).await;
    let restart = client.recv_handshake().await;
    assert_eq!(restart.packet_type, EHandshakePacketType::RestartHandshake);
    assert!(restart.restart_handshake);

    assert_eq!(
        sample(
            &metrics,
            "ro_zone_udp_dropped_total",
            &["reason=\"unknown_address\""]
        ),
        1.0
    );
    f.assert_no_input();
}

#[tokio::test]
async fn connection_reset_from_one_client_keeps_the_port_serving_others() {
    let f = fixture().await;
    let (server, metrics) = start_udp(&f);

    // Client A starts a handshake and disappears before the answer: the Challenge goes to a closed
    // port. On Windows that comes back as ICMP port unreachable and the shared socket's next
    // receive fails with WSAECONNRESET. The test runs on one thread, so the endpoint handles A's
    // datagram only after A's socket is gone.
    let gone = UdpSocket::bind((LOOPBACK, 0)).await.unwrap();
    gone.send_to(
        &handshake_datagram(&client_packet(EHandshakePacketType::InitialPacket)),
        server,
    )
    .await
    .unwrap();
    drop(gone);

    // Client B is still served: a full handshake.
    let mut client = UdpClient::new(server).await;
    client.handshake().await;

    if cfg!(windows) {
        // Vacuum guard: the reset really happened and was survived.
        let deadline = tokio::time::Instant::now() + WAIT;
        loop {
            let resets = sample(
                &metrics,
                "ro_zone_udp_recv_errors_total",
                &["kind=\"connection_reset\""],
            );
            if resets >= 1.0 {
                break;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "no WSAECONNRESET was reported"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        // And the socket still answers after it.
        let mut again = UdpClient::new(server).await;
        again.handshake().await;
    }
}

// --- Fix round 1: link lifecycle, K107 move, recently closed, timeouts, full queue ---------------

/// A selected character of a new account, admitted over TCP (the World side of the TCP login).
async fn admitted(f: &Fixture, login: &str) -> (CharacterId, TcpAdmission) {
    let (_account, character, key) = f.selected(login).await;
    let tcp = f
        .world
        .resolve_tcp_login(ENDPOINT, key.as_str(), character)
        .await
        .unwrap();
    (character, tcp)
}

/// NMT Hello → Challenge → Login with `guid_hash` (after the handshake).
async fn nmt_login_with(client: &mut UdpClient, guid_hash: &str, account: AccountId) {
    client.send_control(&hello()).await;
    assert!(matches!(
        client.recv_control().await,
        NmtMessage::Challenge(_)
    ));
    client.send_control(&nmt_login(guid_hash, account)).await;
}

fn expect_attach(input: InstanceInput) -> Box<UdpAttach> {
    match input {
        InstanceInput::UdpAttach(attach) => attach,
        other => panic!("expected UdpAttach, got {other:?}"),
    }
}

/// Handshake and NMT login; returns the client's Ack and the attach the instance got.
async fn attach(
    f: &mut Fixture,
    client: &mut UdpClient,
    tcp: &TcpAdmission,
) -> (HandshakePacket, Box<UdpAttach>) {
    let ack = client.handshake().await;
    nmt_login_with(client, tcp.guid_hash.as_str(), tcp.account).await;
    (ack, expect_attach(f.next_input().await))
}

fn expect_detached(input: InstanceInput, character: CharacterId, link: UdpLinkId) {
    match input {
        InstanceInput::UdpDetached {
            character: c,
            link: l,
        } => {
            assert_eq!(c, character);
            assert_eq!(l, link);
        }
        other => panic!("expected UdpDetached, got {other:?}"),
    }
}

/// The player of `tcp` leaves because its connection is lost.
fn expect_leave(input: InstanceInput, character: CharacterId, tcp: &TcpAdmission) {
    match input {
        InstanceInput::PlayerLeave {
            character: c,
            admission,
            reason,
        } => {
            assert_eq!(c, character);
            assert_eq!(admission, tcp.admission);
            assert_eq!(reason, LeaveReason::Disconnected);
        }
        other => panic!("expected PlayerLeave, got {other:?}"),
    }
}

fn expect_udp(input: InstanceInput, link: UdpLinkId, bytes: &[u8]) {
    match input {
        InstanceInput::Udp {
            link: l, datagram, ..
        } => {
            assert_eq!(l, link);
            assert_eq!(datagram.as_ref(), bytes);
        }
        other => panic!("expected a UDP datagram, got {other:?}"),
    }
}

#[tokio::test]
async fn closing_an_attached_link_detaches_it_from_the_instance() {
    // Review I1: only the endpoint knows that a link closed; the owning instance must hear it.
    let mut f = fixture().await;
    let (ali, ali_tcp) = admitted(&f, "Ali").await;
    let (kaan, kaan_tcp) = admitted(&f, "Kaan").await;
    let (server, _metrics) = start_udp(&f);
    let mut ali_client = UdpClient::new(server).await;
    let (_, ali_attach) = attach(&mut f, &mut ali_client, &ali_tcp).await;
    let mut kaan_client = UdpClient::new(server).await;
    let (_, kaan_attach) = attach(&mut f, &mut kaan_client, &kaan_tcp).await;

    // A new handshake from Kaan's address replaces its attached link (a later challenge time
    // gives another cookie).
    f.clock.advance(Duration::from_secs(1));
    kaan_client.handshake().await;
    expect_detached(f.next_input().await, kaan, kaan_attach.link);

    // Ali's link idles out after the engine's InitialConnectTimeout: its PlayerController never
    // asked for the short timeout.
    let idle = u64::try_from(facts::UDP_NET_DRIVER_INITIAL_CONNECT_TIMEOUT_MS).unwrap();
    f.clock.advance(Duration::from_millis(idle));
    expect_detached(f.next_input().await, ali, ali_attach.link);
}

// covers: rpc:MMOPlayerController_C.ServerShortTimeout
#[tokio::test]
async fn an_attached_link_idles_out_after_the_short_timeout_only_once_it_was_asked_for() {
    // UNetConnection::GetTimeoutValue: InitialConnectTimeout until the PlayerController uses the
    // short connect timeout (APlayerController::ServerShortTimeout), then ConnectionTimeout.
    let initial = u64::try_from(facts::UDP_NET_DRIVER_INITIAL_CONNECT_TIMEOUT_MS).unwrap();
    let short = u64::try_from(facts::UDP_NET_DRIVER_CONNECTION_TIMEOUT_MS).unwrap();
    assert!(short < initial, "vacuum guard: the two timeouts differ");
    let limits = EndpointLimits {
        udp_poll_interval_ms: NonZeroU64::new(1).unwrap(),
        ..EndpointLimits::default()
    };
    let mut f = fixture().await;
    let (ali, ali_tcp) = admitted(&f, "Ali").await;
    let (kaan, kaan_tcp) = admitted(&f, "Kaan").await;
    let (server, metrics) = start_udp_with(&f, limits);
    let mut ali_client = UdpClient::new(server).await;
    let (_, ali_attach) = attach(&mut f, &mut ali_client, &ali_tcp).await;
    let mut kaan_client = UdpClient::new(server).await;
    let (_, kaan_attach) = attach(&mut f, &mut kaan_client, &kaan_tcp).await;
    wait_for_attached_links(&metrics, 2.0).await;

    // Kaan's session asks for the short timeout; a datagram queued after it proves the endpoint
    // took the request before the clock moves.
    kaan_attach
        .out
        .send(OutboundDatagram::ShortTimeout {
            link: kaan_attach.link,
        })
        .await
        .unwrap();
    kaan_attach
        .out
        .send(OutboundDatagram::Send {
            link: kaan_attach.link,
            bytes: vec![0x45],
        })
        .await
        .unwrap();
    kaan_client.recv_exactly(&[0x45]).await;

    // After ConnectionTimeout only Kaan's link is gone.
    f.clock.advance(Duration::from_millis(short));
    expect_detached(f.next_input().await, kaan, kaan_attach.link);
    // Its player leaves with it: the GuidHash is used up, so no other link can come (G-P8-11 (c)).
    expect_leave(f.next_input().await, kaan, &kaan_tcp);
    wait_for_attached_links(&metrics, 1.0).await;
    // Many sweeps later Ali's link is still attached.
    tokio::time::sleep(Duration::from_millis(100)).await;
    f.assert_no_input();
    assert_eq!(
        sample(&metrics, "ro_zone_udp_links", &["stage=\"attached\""]),
        1.0
    );
    // It idles out at InitialConnectTimeout.
    f.clock.advance(Duration::from_millis(initial - short));
    expect_detached(f.next_input().await, ali, ali_attach.link);
}

#[tokio::test]
async fn restart_response_moves_the_attached_link_to_the_new_address() {
    // K107: the client's address changes; it redoes the handshake with the cookie of its
    // original connection and keeps its link, so the instance does not notice the move.
    let mut f = fixture().await;
    let (_character, tcp) = admitted(&f, "Ali").await;
    let (server, _metrics) = start_udp(&f);
    let mut old = UdpClient::new(server).await;
    let (old_ack, attached) = attach(&mut f, &mut old, &tcp).await;
    let original_cookie = old_ack
        .cookie
        .expect("the Ack carries the authorised cookie");

    // The old address goes quiet, as at a real change of address (P9-598: 2 s, guessed).
    f.clock.advance(Duration::from_secs(2));
    // From the new address: a connection datagram gets a RestartHandshake...
    let new = UdpClient::new(server).await;
    new.send(&any_datagram(50)).await;
    let restart = new.recv_handshake().await;
    assert_eq!(restart.packet_type, EHandshakePacketType::RestartHandshake);
    // ...the client redoes the handshake with the restart flag and its original cookie...
    new.send(&handshake_datagram(&HandshakePacket {
        restart_handshake: true,
        ..client_packet(EHandshakePacketType::InitialPacket)
    }))
    .await;
    let challenge = new.recv_handshake().await;
    assert_eq!(challenge.packet_type, EHandshakePacketType::Challenge);
    new.send(&handshake_datagram(&HandshakePacket {
        restart_handshake: true,
        packet_type: EHandshakePacketType::RestartResponse,
        secret_id: challenge.secret_id,
        timestamp: challenge.timestamp,
        cookie: challenge.cookie,
        orig_cookie: Some(original_cookie),
        sent_count: 1,
        ..client_packet(EHandshakePacketType::Response)
    }))
    .await;
    let ack = new.recv_handshake().await;
    assert_eq!(ack.packet_type, EHandshakePacketType::Ack);
    assert_eq!(ack.cookie, Some(original_cookie));

    // The old address is no longer routed; the new one is, on the same link.
    old.send(&any_datagram(51)).await;
    let moved = any_datagram(52);
    new.send(&moved).await;
    expect_udp(f.next_input().await, attached.link, &moved);
    attached
        .out
        .send(OutboundDatagram::Send {
            link: attached.link,
            bytes: vec![0x44],
        })
        .await
        .unwrap();
    new.recv_exactly(&[0x44]).await;
}

#[tokio::test]
async fn late_datagram_of_a_closed_link_is_dropped_not_restarted() {
    // The engine's recently-disconnected rule: packets still in flight from a closed connection
    // are not answered with a RestartHandshake.
    let mut f = fixture().await;
    let (_character, tcp) = admitted(&f, "Ali").await;
    let (server, metrics) = start_udp(&f);
    let mut client = UdpClient::new(server).await;
    let (_, attached) = attach(&mut f, &mut client, &tcp).await;
    wait_for_attached_links(&metrics, 1.0).await;

    attached
        .out
        .send(OutboundDatagram::Close {
            link: attached.link,
        })
        .await
        .unwrap();
    wait_for_attached_links(&metrics, 0.0).await;

    // The late datagram gets no answer: the first reply the client sees is the Challenge to its
    // next InitialPacket.
    client.send(&any_datagram(60)).await;
    client
        .send(&handshake_datagram(&client_packet(
            EHandshakePacketType::InitialPacket,
        )))
        .await;
    let reply = client.recv_handshake().await;
    assert_eq!(reply.packet_type, EHandshakePacketType::Challenge);
    assert_eq!(
        sample(
            &metrics,
            "ro_zone_udp_dropped_total",
            &["reason=\"recently_closed\""]
        ),
        1.0
    );
    // The instance closed the link itself: no UdpDetached comes back.
    f.assert_no_input();
}

#[tokio::test]
async fn udp_login_with_an_unknown_guid_hash_closes_the_link() {
    let mut f = fixture().await;
    let (server, metrics) = start_udp(&f);
    let login_links = ["stage=\"login\""];
    let mut client = UdpClient::new(server).await;
    client.handshake().await;
    wait_for_sample(&metrics, "ro_zone_udp_links", &login_links, 1.0).await;

    let unknown = "0A1B2C3D-4E5F6071-8293A4B5-C6D7E8F9";
    nmt_login_with(&mut client, unknown, AccountId(1)).await;
    // World refuses; nothing else can close the link (no further datagram, no timeout).
    wait_for_sample(&metrics, "ro_zone_udp_links", &login_links, 0.0).await;

    // A further datagram of the client is a late one of a closed link: dropped, no answer.
    client.send(&any_datagram(70)).await;
    client
        .send(&handshake_datagram(&client_packet(
            EHandshakePacketType::InitialPacket,
        )))
        .await;
    let reply = client.recv_handshake().await;
    assert_eq!(reply.packet_type, EHandshakePacketType::Challenge);
    assert_eq!(
        sample(
            &metrics,
            "ro_zone_udp_dropped_total",
            &["reason=\"recently_closed\""]
        ),
        1.0
    );
    f.assert_no_input();
}

#[tokio::test]
async fn attach_waits_for_room_in_a_full_instance_queue() {
    // The socket task never waits for an instance: a full queue is filled by a spawned send, and
    // the link routes datagrams once the attach is in.
    let mut f = fixture_with_queue(1).await;
    let (_character, tcp) = admitted(&f, "Ali").await;
    f.instance_tx.try_send(InstanceInput::Shutdown).unwrap();
    let (server, _metrics) = start_udp(&f);
    let mut client = UdpClient::new(server).await;
    client.handshake().await;
    nmt_login_with(&mut client, tcp.guid_hash.as_str(), tcp.account).await;

    assert!(matches!(f.next_input().await, InstanceInput::Shutdown));
    let attached = expect_attach(f.next_input().await);
    // Datagrams sent before the endpoint learned of the delivery are dropped (UDP loss).
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let datagram = any_datagram(80);
        client.send(&datagram).await;
        if let Ok(Some(input)) =
            tokio::time::timeout(Duration::from_millis(100), f.instance.recv()).await
        {
            expect_udp(input, attached.link, &datagram);
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "the link never routed to the instance"
        );
    }
}

/// G-Q-44: a link the endpoint closes while its attach waits for a full instance queue. Its first
/// `UdpDetached` may reach the instance before the attach (two spawned sends), where it is ignored;
/// so once the attach is delivered the endpoint detaches the link again, and the instance always
/// hears of the close after the connection arrived.
#[tokio::test]
async fn an_attach_delivered_after_its_link_closed_is_detached_after_it() {
    let mut f = fixture_with_queue(1).await;
    let (character, tcp) = admitted(&f, "Ali").await;
    f.instance_tx.try_send(InstanceInput::Shutdown).unwrap();
    let (server, metrics) = start_udp(&f);
    let mut client = UdpClient::new(server).await;
    client.handshake().await;
    nmt_login_with(&mut client, tcp.guid_hash.as_str(), tcp.account).await;
    // The link counts among the attached ones from the moment its attach waits.
    wait_for_attached_links(&metrics, 1.0).await;
    // A new handshake from the same address closes the waiting link (a later challenge time gives
    // another cookie).
    f.clock.advance(Duration::from_secs(1));
    client.handshake().await;

    assert!(matches!(f.next_input().await, InstanceInput::Shutdown));
    let mut attached = None;
    let mut early = Vec::new();
    loop {
        match f.next_input().await {
            InstanceInput::UdpAttach(attach) => {
                assert_eq!(attach.character, character);
                assert!(attached.is_none(), "one attach");
                attached = Some(attach.link);
            }
            InstanceInput::UdpDetached { character: c, link } => {
                assert_eq!(c, character);
                match attached {
                    Some(attached) => {
                        assert_eq!(link, attached);
                        break;
                    }
                    None => early.push(link),
                }
            }
            other => panic!("expected the attach and its detach, got {other:?}"),
        }
    }
    // A detach that came before the attach named the same link: at most one.
    assert!(early.len() <= 1, "{early:?}");
    assert!(early.iter().all(|link| Some(*link) == attached));
}

#[tokio::test]
async fn tcp_connection_without_handshake_or_login_is_closed_after_the_timeout() {
    let mut f = fixture().await;
    let limits = EndpointLimits {
        tcp_handshake_timeout_ms: NonZeroU64::new(200).unwrap(),
        ..EndpointLimits::default()
    };
    let (addr, _metrics) = start_tcp_with(&f, limits);

    // No 0x79 at all.
    let mut silent = TcpStream::connect(addr).await.unwrap();
    let mut buf = [0u8; 16];
    let read = tokio::time::timeout(WAIT, silent.read(&mut buf))
        .await
        .expect("the server closes the silent connection in time");
    assert!(matches!(read, Ok(0) | Err(_)), "closed, got {read:?}");

    // The handshake, then no login.
    let mut client = TcpClient::connect(addr).await;
    assert!(client.recv().await.is_none(), "closed without a login");
    f.assert_no_input();
}

// covers: tcp:0x01:login_request
#[tokio::test]
async fn a_teleport_login_is_resolved_by_its_hash_and_waits_for_the_old_zone() {
    let mut f = fixture().await;
    // Lunaskar, served at this endpoint with an advertised address: a transfer can lead there.
    let (lunaskar_tx, mut lunaskar) = mpsc::channel(QUEUE);
    let mut open = ChannelOpen::new(
        ChannelKey::new(ZoneId(2000), ChannelNo::FIRST),
        "Lunaskar Kingdom",
        ENDPOINT,
        InstanceHandle {
            id: InstanceId(2),
            tx: lunaskar_tx,
        },
    )
    .unwrap();
    open.address = Some(SocketAddr::from((Ipv4Addr::new(203, 0, 113, 42), 2000)));
    f.world.open_channel(open).await.unwrap();
    let (account, character, key) = f.selected("Ali").await;
    let admitted = f
        .world
        .resolve_tcp_login(ENDPOINT, key.as_str(), character)
        .await
        .unwrap();
    f.world
        .request_transfer(ro_game::world::TransferRequest {
            character,
            admission: admitted.admission,
            zone: ZoneId(2000),
            channel: None,
            kind: ro_game::world::TransferKind::Zone,
        })
        .await
        .unwrap();
    let issued = loop {
        if let InstanceInput::Transfer(answer) = tokio::time::timeout(WAIT, f.instance.recv())
            .await
            .unwrap()
            .unwrap()
        {
            break answer.outcome.unwrap();
        }
    };
    let (addr, _metrics) = start_tcp(&f);

    // An unknown hash: refused like any bad credential.
    let mut client = TcpClient::connect(addr).await;
    client
        .send(&teleport_login(
            account.id.0,
            character,
            key.as_str(),
            "00000000-00000000-00000000-00000000",
        ))
        .await;
    assert_refused_and_closed(&mut client).await;

    // The right hash while the old zone still holds the player: "Teleport Wait".
    let mut client = TcpClient::connect(addr).await;
    client
        .send(&teleport_login(
            account.id.0,
            character,
            key.as_str(),
            issued.hash.as_str(),
        ))
        .await;
    assert_refused_with(&mut client, facts::TCP_LOGIN_REFUSAL_TELEPORT_WAIT).await;

    // The old zone saves the destination and lets go: the same hash now joins Lunaskar.
    let row = f.characters.load(character).await.unwrap().unwrap();
    f.characters
        .save_snapshot(&ro_db::CharacterSnapshot {
            id: row.id,
            zone_id: 2000,
            channel: Some(1),
            position: Vec3::new(178_000.0, 13_000.0, 2_100.0),
            rotation_yaw: row.rotation_yaw,
            level: row.level,
            experience: row.experience,
            writes_level_and_experience: true,
            health: row.health,
            mana: row.mana,
            appearance: row.appearance.clone(),
            game_total_seconds: row.game_total_seconds,
            logged_out_at: None,
            shortcuts: None,
            progress: None,
            saved_skills: None,
            professions: None,
            item_durations: Vec::new(),
            item_rune_flags: Vec::new(),
            item_decrements: Vec::new(),
            premiums: None,
            helper: None,
            auto_loot: None,
            hides_equipment_info: None,
            points: None,
            quests: ro_db::QuestSave::default(),
            settled_rewards: Vec::new(),
        })
        .await
        .unwrap();
    drop(admitted);
    let mut client = TcpClient::connect(addr).await;
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        client
            .send(&teleport_login(
                account.id.0,
                character,
                key.as_str(),
                issued.hash.as_str(),
            ))
            .await;
        if let Ok(Some(input)) =
            tokio::time::timeout(Duration::from_millis(200), lunaskar.recv()).await
        {
            let join = expect_join(input);
            assert_eq!(join.admission.character, character);
            assert_eq!(join.admission.row.zone_id, 2000);
            break;
        }
        assert!(tokio::time::Instant::now() < deadline, "no join");
        // The leave report (the dropped admission's guard) may not have been taken yet.
        client = TcpClient::connect(addr).await;
    }
}

/// The limit of a link (Phase 4 Task 20, I-1, N-4): a burst reaches the instance, the datagrams over it are
/// dropped and counted, and another client's are not touched. However long the client goes on, its link
/// stays: a client that draws many frames a second must not be thrown out.
#[tokio::test]
async fn a_link_over_its_limit_loses_the_surplus_and_stays() {
    const BURST: u32 = 5;
    let one = |n| std::num::NonZeroU32::new(n).unwrap();
    let limits = EndpointLimits {
        udp_inbound: ro_game::zone::UdpInboundLimit {
            packets_per_s: one(1),
            bytes_per_s: one(100_000),
            burst: one(BURST),
        },
        ..EndpointLimits::default()
    };
    let mut f = fixture().await;
    let (ali, ali_tcp) = admitted(&f, "Ali").await;
    let (_, kaan_tcp) = admitted(&f, "Kaan").await;
    let (server, metrics) = start_udp_with(&f, limits);
    let mut ali_client = UdpClient::new(server).await;
    let (_, ali_attach) = attach(&mut f, &mut ali_client, &ali_tcp).await;
    let mut kaan_client = UdpClient::new(server).await;
    let (_, kaan_attach) = attach(&mut f, &mut kaan_client, &kaan_tcp).await;
    wait_for_attached_links(&metrics, 2.0).await;
    // The login took some of the burst: the link is full again after a pause.
    f.clock.advance(Duration::from_secs(u64::from(BURST)));

    let flood = 20;
    for n in 0..flood {
        ali_client.send(&[n, 1]).await;
    }
    for n in 0..u8::try_from(BURST).unwrap() {
        expect_udp(f.next_input().await, ali_attach.link, &[n, 1]);
    }
    let dropped = f64::from(flood) - f64::from(BURST);
    let flooded = ["reason=\"flood\""];
    wait_for_sample(&metrics, "ro_zone_udp_dropped_total", &flooded, dropped).await;
    f.assert_no_input();
    kaan_client.send(&[9, 9]).await;
    expect_udp(f.next_input().await, kaan_attach.link, &[9, 9]);

    // Ten seconds of it, three datagrams for every half token.
    for round in 0..20 {
        f.clock.advance(Duration::from_millis(500));
        for n in 0..3 {
            ali_client.send(&[round, n, 2]).await;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    // The link is still attached: once the client is quiet again it is served.
    f.clock.advance(Duration::from_secs(2));
    ali_client.send(&[7, 7]).await;
    loop {
        match f.next_input().await {
            InstanceInput::Udp { link, datagram, .. } => {
                assert_eq!(link, ali_attach.link);
                if datagram.as_ref() == [7, 7] {
                    break;
                }
            }
            other => panic!("{ali:?} lost its link: {other:?}"),
        }
    }
}

/// A client at the engine's own cap of 120 datagrams a second, each full, loses none of a minute's.
#[test]
fn the_default_limit_of_a_link_takes_a_client_at_the_engines_cap() {
    const ENGINE_CAP_PER_S: u32 = 120;
    const FULL_DATAGRAM: usize = 1024;
    let mut link = ro_game::zone::UdpInboundLimit::default().bucket();
    let start = std::time::Instant::now();
    for n in 0..ENGINE_CAP_PER_S * 60 {
        let at = start + Duration::from_secs(1) * n / ENGINE_CAP_PER_S;
        assert!(link.admit(at, FULL_DATAGRAM), "datagram {n}");
    }
}

//! Test support for the side-service stubs: a run-time test certificate (no key in the repository,
//! R-SEC-1), a running server on ephemeral ports, a minimal Engine.IO v4 / Socket.IO v5 client over
//! TLS or plain TCP, and a process-wide log capture.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, dead_code)]

use std::collections::VecDeque;
use std::io::Write;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use futures::future::BoxFuture;
use futures::{SinkExt, StreamExt};
use ro_protocol::socketio::Service;
use ro_social::{
    ActorDirectory, ChatDirectory, ChatGroup, ChatHandshake, ChatIdentity, ChatLimits, ChatSalt,
    ChatScope, ClanCharacter, ClanSockets, CompanionSockets, IdentityKey, MarketSlot, MuteSink,
    NoChatDirectory, NoticeSink, PresenceSink, RecoveryWindows, SessionKey, SessionSockets,
    SocialConfig, SocialServer, TicketDesk, TlsConfig,
};
use ro_util::source_limit::Sources;
use rustls::pki_types::{CertificateDer, ServerName};
use serde_json::Value;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::oneshot;
use tokio_rustls::TlsConnector;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

/// How long a test waits for an expected frame or log line.
pub const WAIT: Duration = Duration::from_secs(5);
/// How long a test waits to conclude that no frame comes.
pub const QUIET: Duration = Duration::from_millis(400);

/// The shard name the test server answers `get-server` with.
pub const SHARD: &str = "TestShard";

/// The salt of the test server's auction registration hash: made up, not the client's (K417: the real one is
/// the operator's `RO_CHAT_SALT` alone, R-SEC-1).
pub const CHAT_SALT: &str = "made-up-chat-salt";

/// [`CHAT_SALT`] as the server takes it.
pub fn chat_salt() -> ChatSalt {
    ChatSalt::new(CHAT_SALT).unwrap()
}

// ---------------------------------------------------------------------------------------------
// Log capture
// ---------------------------------------------------------------------------------------------

#[derive(Clone)]
struct Capture(Arc<Mutex<Vec<u8>>>);

impl Write for Capture {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// A log buffer that a subscriber writes into.
pub type LogBuffer = Arc<Mutex<Vec<u8>>>;

/// The filter of the capture: everything at trace, plus `directives` (the packet-logging cap).
fn filter(directives: &[String]) -> tracing_subscriber::EnvFilter {
    let mut filter = String::from("trace");
    for directive in directives {
        filter.push(',');
        filter.push_str(directive);
    }
    tracing_subscriber::EnvFilter::new(filter)
}

/// A subscriber at trace with `directives` that writes into a new buffer.
pub fn capture_subscriber(
    directives: &[String],
) -> (impl tracing::Subscriber + Send + Sync, LogBuffer) {
    let buf: LogBuffer = Arc::new(Mutex::new(Vec::new()));
    let writer = Capture(Arc::clone(&buf));
    let subscriber = tracing_subscriber::fmt()
        .with_env_filter(filter(directives))
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    (subscriber, buf)
}

static LOG: OnceLock<LogBuffer> = OnceLock::new();

/// Installs the process-wide capture (once; every test of the binary shares it, so each test
/// looks for its own markers) and returns it. Everything at trace, with the packet-logging cap
/// the server applies (`ro_social::packet_log_directives`). Also routes `log` records (tungstenite)
/// into tracing.
pub fn log_capture() -> LogBuffer {
    Arc::clone(LOG.get_or_init(|| {
        let buf: LogBuffer = Arc::new(Mutex::new(Vec::new()));
        let writer = Capture(Arc::clone(&buf));
        tracing_subscriber::fmt()
            .with_env_filter(filter(&ro_social::packet_log_directives()))
            .with_ansi(false)
            .with_writer(move || writer.clone())
            .init();
        buf
    }))
}

/// The text of `buf`.
pub fn text_of(buf: &LogBuffer) -> String {
    String::from_utf8_lossy(&buf.lock().unwrap()).into_owned()
}

/// The captured process-wide log so far.
pub fn log_text() -> String {
    text_of(&log_capture())
}

/// Forgets the captured lines, so that a later wait does not find an earlier one.
pub fn clear_log() {
    log_capture().lock().unwrap().clear();
}

/// Waits until `buf` holds a line with every one of `parts`; returns that line.
pub async fn wait_for_in(buf: &LogBuffer, parts: &[&str]) -> String {
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        if let Some(line) = text_of(buf)
            .lines()
            .find(|line| parts.iter().all(|p| line.contains(p)))
        {
            return line.to_owned();
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "no log line with {parts:?} in:
{}",
            text_of(buf)
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Waits until the process-wide log holds a line with every one of `parts`.
pub async fn wait_for_log(parts: &[&str]) -> String {
    wait_for_in(&log_capture(), parts).await
}

// ---------------------------------------------------------------------------------------------
// Certificate and server
// ---------------------------------------------------------------------------------------------

/// A self-signed certificate for `hosts`, written to a temporary directory.
pub struct TestCert {
    _dir: tempfile::TempDir,
    pub tls: TlsConfig,
    pub client: Arc<rustls::ClientConfig>,
}

pub fn test_cert(hosts: &[&str]) -> TestCert {
    let names: Vec<String> = hosts.iter().map(|h| (*h).to_owned()).collect();
    let certified = rcgen::generate_simple_self_signed(names).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let cert_path = dir.path().join("server-cert.pem");
    let key_path = dir.path().join("server-key.pem");
    std::fs::write(&cert_path, certified.cert.pem()).unwrap();
    std::fs::write(&key_path, certified.signing_key.serialize_pem()).unwrap();

    let mut roots = rustls::RootCertStore::empty();
    roots
        .add(CertificateDer::from(certified.cert.der().to_vec()))
        .unwrap();
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let client = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();
    TestCert {
        _dir: dir,
        tls: TlsConfig {
            cert_path,
            key_path,
            ca_path: None,
        },
        client: Arc::new(client),
    }
}

/// Every host the stubs serve over TLS.
pub const ALL_HOSTS: [&str; 4] = [
    "chat.riseonlineworld.com",
    "auction.riseonlineworld.com",
    "clan.riseonlineworld.com",
    "subevent.riseonlineworld.com",
];

/// A directory with one live session, [`KNOWN_SESSION`], which selected character 4242.
pub struct OneCharacter;

/// The character the session [`KNOWN_SESSION`] selected.
pub const KNOWN_CHARACTER: i64 = 4242;
/// The live session of [`OneCharacter`]; one whose key only begins with it can be ended ([`end_session`]).
pub const KNOWN_SESSION: &str = "SessionOf4242";

/// A session of [`OneCharacter`] that answers only a lookup with the client's address, and only from this
/// machine: what World does with the session of a GM who logged in here (K309 (6)).
pub const ADDRESSED_SESSION: &str = "SessionOfAGmHere";

/// The character of [`KNOWN_SESSION`] and [`ADDRESSED_SESSION`].
fn tester() -> ClanCharacter {
    ClanCharacter {
        id: KNOWN_CHARACTER,
        user_id: 77,
        name: "Tester".to_owned(),
        level: 12,
        loyalty: 345,
        loyalty_monthly: 6,
        clan_id: -1,
        nation: 1,
        class: 101,
        race: 1,
        awake_level: 0,
    }
}

/// The sessions that ended.
static ENDED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The login behind the session `key` ends.
pub fn end_session(key: &str) {
    ENDED.lock().unwrap().push(key.to_owned());
}

/// The keys whose whole character was looked up ([`ActorDirectory::session_character`] and its address form),
/// once per lookup.
static LOADED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// How often the whole character of the session `key` was looked up: in the server a database read each time.
pub fn character_loads(key: &str) -> usize {
    LOADED.lock().unwrap().iter().filter(|k| *k == key).count()
}

impl OneCharacter {
    /// Whether `key` names the live session of [`KNOWN_CHARACTER`].
    fn is_live(key: &str) -> bool {
        let has_ended = ENDED.lock().unwrap().iter().any(|ended| ended == key);
        key.starts_with(KNOWN_SESSION) && !has_ended
    }
}

impl ActorDirectory for OneCharacter {
    fn session_character(&self, key: &SessionKey) -> BoxFuture<'static, Option<ClanCharacter>> {
        let key = key.expose();
        LOADED.lock().unwrap().push(key.to_owned());
        let has_ended = ENDED.lock().unwrap().iter().any(|ended| ended == key);
        let known = key.starts_with(KNOWN_SESSION) && !has_ended;
        Box::pin(async move { known.then(tester) })
    }

    fn session_character_from(
        &self,
        key: &SessionKey,
        from: IpAddr,
    ) -> BoxFuture<'static, Option<ClanCharacter>> {
        if key.expose() == ADDRESSED_SESSION {
            LOADED.lock().unwrap().push(key.expose().to_owned());
            let here = from.to_canonical().is_loopback();
            return Box::pin(async move { here.then(tester) });
        }
        self.session_character(key)
    }

    fn session_plays(
        &self,
        key: &SessionKey,
        from: Option<IpAddr>,
    ) -> BoxFuture<'static, Option<i64>> {
        let plays = if key.expose() == ADDRESSED_SESSION {
            from.is_some_and(|from| from.to_canonical().is_loopback())
        } else {
            Self::is_live(key.expose())
        };
        Box::pin(async move { plays.then_some(KNOWN_CHARACTER) })
    }
}

/// A chat directory for the tests: the socket's handshake `GUID` names its character (the test
/// client cannot vary its address). The production rule lives in the server wiring. The in-range
/// sets are given per character; [`TestChat::hold`] holds the binding lookups until
/// [`TestChat::release`].
#[derive(Debug, Clone, Default)]
pub struct TestChat {
    by_guid: Arc<Mutex<Vec<(String, ChatIdentity)>>>,
    in_range: Arc<Mutex<Vec<InRange>>>,
    held: Arc<Mutex<Option<Arc<tokio::sync::Notify>>>>,
    range_held: Arc<Mutex<Option<Arc<tokio::sync::Notify>>>>,
    groups: Arc<Mutex<Vec<(ChatScope, ChatGroup)>>>,
    groups_held: Arc<Mutex<Option<Arc<tokio::sync::Semaphore>>>>,
    not_online: Arc<Mutex<Vec<i64>>>,
    muted: Arc<Mutex<Vec<(i64, bool)>>>,
    /// The binding lookups get no whole answer ([`TestChat::answer_nothing`]).
    silent: Arc<Mutex<bool>>,
    key: Option<IdentityKey>,
}

/// A character and the characters that see it.
type InRange = (i64, Vec<i64>);

impl TestChat {
    /// The directory of these (GUID, identity) pairs.
    pub fn of(pairs: &[(&str, ChatIdentity)]) -> Self {
        let chat = Self::default();
        for (guid, identity) in pairs {
            chat.set(guid, identity.clone());
        }
        chat
    }

    /// Adds `identity` to the candidates of `guid` (several players behind one address, K128).
    pub fn add(&self, guid: &str, identity: ChatIdentity) {
        self.by_guid
            .lock()
            .unwrap()
            .push((guid.to_owned(), identity));
    }

    /// Makes `guid` name `identity` from now on (a zone change).
    pub fn set(&self, guid: &str, identity: ChatIdentity) {
        let mut pairs = self.by_guid.lock().unwrap();
        pairs.retain(|(g, _)| g != guid);
        pairs.push((guid.to_owned(), identity));
    }

    /// Makes `guid` name nobody from now on (its player left the game).
    pub fn clear(&self, guid: &str) {
        self.by_guid.lock().unwrap().retain(|(g, _)| g != guid);
    }

    /// The characters that see `character` (its Say lines' in-range set).
    pub fn set_in_range(&self, character: i64, seen_by: &[i64]) {
        let mut sets = self.in_range.lock().unwrap();
        sets.retain(|(c, _)| *c != character);
        sets.push((character, seen_by.to_vec()));
    }

    /// The sockets of this directory are bound by the identity token of `key`.
    pub fn with_key(self, key: &str) -> Self {
        Self {
            key: IdentityKey::new(key),
            ..self
        }
    }

    /// The members of the group `id` from now on; nobody ends it.
    pub fn set_group(&self, scope: ChatScope, id: i64, members: &[i64]) {
        let mut groups = self.groups.lock().unwrap();
        groups.retain(|(s, group)| (*s, group.id) != (scope, id));
        let members = members.to_vec();
        groups.push((scope, ChatGroup { id, members }));
    }

    /// Holds the group asks that start from now on until [`Self::release_groups`]. Their answer is taken
    /// when they are let go, as World and the clans' owner answer from their state then.
    pub fn hold_groups(&self) {
        *self.groups_held.lock().unwrap() = Some(Arc::new(tokio::sync::Semaphore::new(0)));
    }

    /// Lets the held group asks answer; later asks are not held.
    pub fn release_groups(&self) {
        if let Some(gate) = self.groups_held.lock().unwrap().take() {
            gate.add_permits(tokio::sync::Semaphore::MAX_PERMITS);
        }
    }

    /// The characters that were told that a player is not online, in order.
    pub fn told_not_online(&self) -> Vec<i64> {
        self.not_online.lock().unwrap().clone()
    }

    /// The characters that were told of their mute, and whether it stopped a whisper, in order.
    pub fn told_muted(&self) -> Vec<(i64, bool)> {
        self.muted.lock().unwrap().clone()
    }

    /// Holds the binding lookups that start from now on until [`Self::release`]; their identity is
    /// taken when they start.
    pub fn hold(&self) {
        *self.held.lock().unwrap() = Some(Arc::new(tokio::sync::Notify::new()));
    }

    /// Lets the held lookups answer; later lookups are not held.
    pub fn release(&self) {
        if let Some(gate) = self.held.lock().unwrap().take() {
            gate.notify_waiters();
            gate.notify_one();
        }
    }

    /// From now on the directory does not know every player of an address (`true`), as when World does not
    /// answer in time, or knows them again (`false`).
    pub fn answer_nothing(&self, is_silent: bool) {
        *self.silent.lock().unwrap() = is_silent;
    }

    fn gate(&self) -> Option<Arc<tokio::sync::Notify>> {
        self.held.lock().unwrap().clone()
    }

    /// Holds the in-range asks that start from now on until [`Self::release_range`].
    pub fn hold_range(&self) {
        *self.range_held.lock().unwrap() = Some(Arc::new(tokio::sync::Notify::new()));
    }

    /// Lets the held in-range asks answer; later asks are not held.
    pub fn release_range(&self) {
        if let Some(gate) = self.range_held.lock().unwrap().take() {
            gate.notify_waiters();
            gate.notify_one();
        }
    }
}

impl ChatDirectory for TestChat {
    fn candidates(
        &self,
        handshake: &ChatHandshake,
    ) -> BoxFuture<'static, Option<Vec<ChatIdentity>>> {
        let guid = handshake.guid().unwrap_or_default().to_owned();
        let found: Vec<ChatIdentity> = self
            .by_guid
            .lock()
            .unwrap()
            .iter()
            .filter(|(g, _)| *g == guid)
            .map(|(_, identity)| identity.clone())
            .collect();
        let gate = self.gate();
        let is_silent = *self.silent.lock().unwrap();
        Box::pin(async move {
            if let Some(gate) = gate {
                gate.notified().await;
            }
            (!is_silent).then_some(found)
        })
    }

    fn character_identity(&self, character: i64) -> BoxFuture<'static, Option<ChatIdentity>> {
        let found = self
            .by_guid
            .lock()
            .unwrap()
            .iter()
            .find(|(_, identity)| identity.character == character)
            .map(|(_, identity)| identity.clone());
        Box::pin(async move { found })
    }

    fn in_range(&self, character: i64) -> BoxFuture<'static, Option<Vec<i64>>> {
        let found = self
            .in_range
            .lock()
            .unwrap()
            .iter()
            .find(|(c, _)| *c == character)
            .map(|(_, seen_by)| seen_by.clone());
        let gate = self.range_held.lock().unwrap().clone();
        Box::pin(async move {
            if let Some(gate) = gate {
                gate.notified().await;
            }
            found
        })
    }

    fn group(&self, character: i64, scope: ChatScope) -> BoxFuture<'static, Option<ChatGroup>> {
        let gate = self.groups_held.lock().unwrap().clone();
        let groups = Arc::clone(&self.groups);
        Box::pin(async move {
            if let Some(gate) = gate {
                let _permit = gate.acquire().await.unwrap();
            }
            let groups = groups.lock().unwrap();
            groups
                .iter()
                .find(|(s, group)| *s == scope && group.members.contains(&character))
                .map(|(_, group)| group.clone())
        })
    }

    fn tell_not_online(&self, character: i64) {
        self.not_online.lock().unwrap().push(character);
    }

    fn tell_muted(&self, character: i64, is_whisper: bool) {
        self.muted.lock().unwrap().push((character, is_whisper));
    }

    fn identity_key(&self) -> Option<&IdentityKey> {
        self.key.as_ref()
    }
}

/// One listener per service on ephemeral loopback ports.
pub fn test_config() -> SocialConfig {
    let any_port = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);
    SocialConfig {
        chat_auction: vec![any_port],
        clan: vec![any_port],
        subevent: vec![any_port],
        game_events: vec![any_port],
        shard_name: SHARD.to_owned(),
        max_connections: 64,
        players_per_address: 100,
        sources: Sources::default(),
        chat_limits: ChatLimits::DEVELOPMENT,
        chat_salt: Some(chat_salt()),
    }
}

/// A running server; dropping it stops the server.
pub struct Running {
    pub cert: TestCert,
    pub chat_auction: SocketAddr,
    pub clan: SocketAddr,
    pub subevent: SocketAddr,
    pub game_events: SocketAddr,
    /// Where World's presence updates go (the test plays World, Phase 2 Task 30).
    pub presence: PresenceSink,
    /// Where the GM notices for the clan sockets go (the test plays the instances).
    pub notices: NoticeSink,
    /// The violations of sockets whose character the server knows (P9-288; the test plays the wiring).
    pub reports: tokio::sync::mpsc::Receiver<ro_social::SocialReport>,
    /// Where the mutes of the players go (the test plays World).
    pub mutes: MuteSink,
    /// The clan sockets as the friends reach them, and the place of the desk (the test plays both).
    pub companions: CompanionSockets,
    /// The clan sockets, and the place of the clan service (the test plays the clans' owner).
    pub clans: ClanSockets,
    /// The place of the market (the test plays it).
    pub market: MarketSlot,
    /// Where the end of a login session closes its sockets (the test plays World, Phase 8 Task 19).
    pub sessions: SessionSockets,
    _stop: oneshot::Sender<()>,
}

pub async fn start() -> Running {
    start_with(test_config()).await
}

/// Starts a server with `cfg` (its ports should be 0).
pub async fn start_with(cfg: SocialConfig) -> Running {
    start_with_wire(cfg, ro_protocol::wire_dump::WireDump::off()).await
}

/// Starts a server whose sockets write the development wire log to `wire` (Task 41).
pub async fn start_wired(wire: ro_protocol::wire_dump::WireDump) -> Running {
    start_with_wire(test_config(), wire).await
}

async fn start_with_wire(cfg: SocialConfig, wire: ro_protocol::wire_dump::WireDump) -> Running {
    start_full(cfg, Arc::new(NoChatDirectory), wire, None, None).await
}

/// Starts a server whose clan socket serves the item windows over `windows` (K319).
pub async fn start_recovery(windows: Arc<dyn RecoveryWindows>) -> Running {
    start_full(
        test_config(),
        Arc::new(NoChatDirectory),
        ro_protocol::wire_dump::WireDump::off(),
        Some(windows),
        None,
    )
    .await
}

/// Starts a server whose clan socket serves the ticket window over `desk` (K301 (3)).
pub async fn start_tickets(desk: Arc<dyn TicketDesk>) -> Running {
    start_full(
        test_config(),
        Arc::new(NoChatDirectory),
        ro_protocol::wire_dump::WireDump::off(),
        None,
        Some(desk),
    )
    .await
}

/// Starts a server whose chat sockets are bound by `chat` (Phase 2 Task 18).
pub async fn start_chat(chat: TestChat, limits: ChatLimits) -> Running {
    let mut cfg = test_config();
    cfg.chat_limits = limits;
    start_full(
        cfg,
        Arc::new(chat),
        ro_protocol::wire_dump::WireDump::off(),
        None,
        None,
    )
    .await
}

async fn start_full(
    cfg: SocialConfig,
    chat: Arc<dyn ChatDirectory>,
    wire: ro_protocol::wire_dump::WireDump,
    windows: Option<Arc<dyn RecoveryWindows>>,
    tickets: Option<Arc<dyn TicketDesk>>,
) -> Running {
    log_capture();
    let cert = test_cert(&ALL_HOSTS);
    let mut server =
        SocialServer::bind_with_wire(&cfg, &cert.tls, Arc::new(OneCharacter), chat, wire)
            .await
            .unwrap();
    if let Some(windows) = windows {
        server.open_recovery(windows);
    }
    if let Some(tickets) = tickets {
        server.open_tickets(tickets);
    }
    let reports = server.take_reports().unwrap();
    assert!(
        server.take_reports().is_none(),
        "only the first call gets them"
    );
    let first = |service| server.local_addrs(service)[0];
    let (chat_auction, clan, subevent, game_events) = (
        first(Service::ChatAuction),
        first(Service::Clan),
        first(Service::Subevent),
        first(Service::GameEvents),
    );
    let presence = server.presence();
    let notices = server.notices();
    let mutes = server.mutes();
    let companions = server.companions();
    let clans = server.clans();
    let market = server.market();
    let sessions = server.sessions();
    let (stop, stopped) = oneshot::channel::<()>();
    tokio::spawn(server.run(async move {
        let _ = stopped.await;
    }));
    Running {
        cert,
        chat_auction,
        clan,
        subevent,
        game_events,
        presence,
        notices,
        reports,
        mutes,
        companions,
        clans,
        market,
        sessions,
        _stop: stop,
    }
}

// ---------------------------------------------------------------------------------------------
// Socket.IO client
// ---------------------------------------------------------------------------------------------

pub trait Io: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Io for T {}

/// Opens TCP to `addr` and, with `tls`, a TLS session for `host`.
pub async fn open(
    addr: SocketAddr,
    host: &str,
    tls: Option<&TestCert>,
) -> std::io::Result<Box<dyn Io>> {
    let tcp = TcpStream::connect(addr).await?;
    match tls {
        None => Ok(Box::new(tcp)),
        Some(cert) => {
            let name = ServerName::try_from(host.to_owned()).unwrap();
            let stream = TlsConnector::from(Arc::clone(&cert.client))
                .connect(name, tcp)
                .await?;
            Ok(Box::new(stream))
        }
    }
}

/// A plain HTTP/1.1 GET; returns the status line and the body.
pub async fn http_get(
    addr: SocketAddr,
    host: &str,
    tls: Option<&TestCert>,
    path: &str,
) -> (String, String) {
    let mut io = open(addr, host, tls).await.unwrap();
    let request = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
    io.write_all(request.as_bytes()).await.unwrap();
    let mut response = Vec::new();
    // A TLS peer may close without close_notify; what was read is enough.
    let _ = tokio::time::timeout(WAIT, io.read_to_end(&mut response)).await;
    let text = String::from_utf8_lossy(&response).into_owned();
    let status = text.lines().next().unwrap_or_default().to_owned();
    let body = text.split("\r\n\r\n").nth(1).unwrap_or_default().to_owned();
    (status, body)
}

/// A Socket.IO client connected to namespace `/`.
pub struct SioClient {
    ws: WebSocketStream<Box<dyn Io>>,
    pending: VecDeque<(String, Value)>,
}

impl SioClient {
    /// Connects to `addr` with the `Host` `host` and the extra query `query` (`&k=v...`).
    pub async fn connect(
        addr: SocketAddr,
        host: &str,
        tls: Option<&TestCert>,
        query: &str,
    ) -> Self {
        Self::try_connect(addr, host, tls, query)
            .await
            .expect("the Socket.IO connection failed")
    }

    /// Like [`Self::connect`], with extra headers on the WebSocket upgrade request.
    pub async fn connect_with_headers(
        addr: SocketAddr,
        host: &str,
        tls: Option<&TestCert>,
        query: &str,
        headers: &[(&'static str, &str)],
    ) -> Self {
        Self::try_connect_with_headers(addr, host, tls, query, headers)
            .await
            .expect("the Socket.IO connection failed")
    }

    /// Like [`Self::connect`]; `None` when the server closes the connection before the
    /// Socket.IO connect completes.
    pub async fn try_connect(
        addr: SocketAddr,
        host: &str,
        tls: Option<&TestCert>,
        query: &str,
    ) -> Option<Self> {
        Self::try_connect_with_headers(addr, host, tls, query, &[]).await
    }

    async fn try_connect_with_headers(
        addr: SocketAddr,
        host: &str,
        tls: Option<&TestCert>,
        query: &str,
        headers: &[(&'static str, &str)],
    ) -> Option<Self> {
        let io = open(addr, host, tls).await.ok()?;
        // The TLS session is ours, so the URL only feeds the request line and the Host header.
        let url = format!(
            "ws://{host}:{}/socket.io/?EIO=4&transport=websocket&t=1{query}",
            addr.port()
        );
        let mut request = url.into_client_request().unwrap();
        for (name, value) in headers {
            request.headers_mut().insert(*name, value.parse().unwrap());
        }
        let (ws, _) = tokio_tungstenite::client_async(request, io).await.ok()?;
        Self::handshake(ws).await
    }

    /// A Socket.IO client over a stream whose WebSocket upgrade the test sent and read itself
    /// ([`raw_upgrade`]): a target the WebSocket library would refuse to build.
    pub async fn over_upgraded(io: Box<dyn Io>) -> Option<Self> {
        let ws = WebSocketStream::from_raw_socket(
            io,
            tokio_tungstenite::tungstenite::protocol::Role::Client,
            None,
        )
        .await;
        Self::handshake(ws).await
    }

    /// The Engine.IO open packet and the Socket.IO connect of namespace `/`.
    async fn handshake(ws: WebSocketStream<Box<dyn Io>>) -> Option<Self> {
        let mut client = Self {
            ws,
            pending: VecDeque::new(),
        };
        let open = client.next_text().await?;
        assert!(
            open.starts_with('0'),
            "not an Engine.IO open packet: {open}"
        );
        client.send_raw("40").await;
        loop {
            let text = client.next_text().await?;
            if text.starts_with("40") {
                break;
            }
            if let Some(event) = parse_event(&text) {
                client.pending.push_back(event);
            }
        }
        Some(client)
    }

    /// Whether the server closes the connection within `wait` (events on the way are dropped);
    /// `false` when it is still open then.
    pub async fn closed_within(&mut self, wait: Duration) -> bool {
        let deadline = tokio::time::Instant::now() + wait;
        loop {
            match tokio::time::timeout_at(deadline, self.ws.next()).await {
                Err(_) => return false,
                Ok(None | Some(Err(_)) | Some(Ok(Message::Close(_)))) => return true,
                Ok(Some(Ok(_))) => {}
            }
        }
    }

    /// Closes the WebSocket and waits for the server's close.
    pub async fn close(mut self) {
        let _ = self.ws.close(None).await;
        while let Ok(Some(_)) = tokio::time::timeout(WAIT, self.ws.next()).await {}
    }

    /// Sends one Engine.IO text frame as is.
    pub async fn send_raw(&mut self, text: &str) {
        self.ws.send(Message::text(text.to_owned())).await.unwrap();
    }

    /// Emits `event` with `data`.
    pub async fn emit(&mut self, event: &str, data: Value) {
        let frame = format!("42{}", serde_json::json!([event, data]));
        self.send_raw(&frame).await;
    }

    /// The next text frame within [`WAIT`]; answers pings on the way. `None` on close or timeout.
    async fn next_text_within(&mut self, wait: Duration) -> Option<String> {
        let deadline = tokio::time::Instant::now() + wait;
        loop {
            let frame = tokio::time::timeout_at(deadline, self.ws.next())
                .await
                .ok()??;
            match frame.ok()? {
                Message::Text(text) => {
                    let text = text.as_str().to_owned();
                    if text == "2" {
                        self.send_raw("3").await;
                        continue;
                    }
                    return Some(text);
                }
                Message::Close(_) => return None,
                _ => {}
            }
        }
    }

    async fn next_text(&mut self) -> Option<String> {
        self.next_text_within(WAIT).await
    }

    /// The next event within `wait`, or `None`.
    pub async fn next_event_within(&mut self, wait: Duration) -> Option<(String, Value)> {
        if let Some(event) = self.pending.pop_front() {
            return Some(event);
        }
        loop {
            let text = self.next_text_within(wait).await?;
            if let Some(event) = parse_event(&text) {
                return Some(event);
            }
        }
    }

    /// The next event; fails the test when none comes within [`WAIT`].
    pub async fn next_event(&mut self) -> (String, Value) {
        self.next_event_within(WAIT)
            .await
            .expect("no event arrived")
    }

    /// Fails the test when an event arrives within [`QUIET`].
    pub async fn expect_quiet(&mut self) {
        if let Some(event) = self.next_event_within(QUIET).await {
            panic!("unexpected event {event:?}");
        }
    }
}

/// Sends a WebSocket upgrade for the raw request target `target` to `addr` (with TLS when `tls`)
/// and reads the response head; returns its status line and the stream (empty status when the
/// server closed without one).
pub async fn raw_upgrade(
    addr: SocketAddr,
    host: &str,
    tls: Option<&TestCert>,
    target: &[u8],
) -> (String, Box<dyn Io>) {
    let mut io = open(addr, host, tls).await.unwrap();
    let mut request = b"GET ".to_vec();
    request.extend_from_slice(target);
    request.extend_from_slice(
        format!(
            " HTTP/1.1\r\nHost: {host}:{}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\
             Sec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n",
            addr.port()
        )
        .as_bytes(),
    );
    io.write_all(&request).await.unwrap();
    let mut head = Vec::new();
    let mut byte = [0_u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        match tokio::time::timeout(WAIT, io.read(&mut byte)).await {
            Ok(Ok(1)) => head.push(byte[0]),
            _ => break,
        }
    }
    let text = String::from_utf8_lossy(&head).into_owned();
    let status = text.lines().next().unwrap_or_default().to_owned();
    (status, io)
}

fn parse_event(text: &str) -> Option<(String, Value)> {
    let body = text.strip_prefix("42")?;
    let mut items: Vec<Value> = serde_json::from_str(body).ok()?;
    if items.is_empty() {
        return None;
    }
    let name = items.remove(0).as_str()?.to_owned();
    let data = items.into_iter().next().unwrap_or(Value::Null);
    Some((name, data))
}

//! The login API (Task 19) through its router, without a socket or a database: in-memory
//! repositories, a fake World gateway, a `ManualClock` and a seeded RNG (R-ARCH-8). The peer address
//! the listener would add is inserted into each request.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use std::collections::HashMap;
use std::io;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Extension;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Method, Request, StatusCode, header};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use glam::Vec3;
use hmac::{Hmac, KeyInit as _, Mac as _};
use rand::SeedableRng;
use rand::rngs::StdRng;
use ro_content::test_support::ContentBuilder;
use ro_content::{ContentHandle, ValueStatus, ZoneDefinition};
use ro_db::{
    AccountRepo, AccountRow, Appearance, CharacterRepo, MORPH_ARRAY_LEN, MemAccountRepo,
    MemCharacterRepo, MemServerSettings, NewCharacter, PasswordHasher,
};
use ro_login::jwt::{self, CharacterTicketClaims, PreLoginTicketClaims, SessionTokenClaims};
use ro_login::{
    GatewayError, ListedServer, LoginConfig, LoginDeps, LoginError, LoginState, TlsConfig,
    WorldGateway, ZoneTicket, router, serve,
};
use ro_protocol::Dir;
use ro_protocol::enums::{RoomType, ZoneAbilityType};
use ro_protocol::facts;
use ro_protocol::http::{HttpBody, decode_http_json};
use ro_util::credential::SessionKey;
use ro_util::{AccountId, CharacterId, ClientBuild, Clock, ManualClock, ZoneId};
use serde_json::{Value, json};
use tower::ServiceExt as _;

#[path = "api/connections.rs"]
mod connections;
#[path = "api/gm_networks.rs"]
mod gm_networks;
#[path = "api/hostile.rs"]
mod hostile;
#[path = "api/limits.rs"]
mod limits;
#[path = "api/login.rs"]
mod login;
#[path = "api/refusals.rs"]
mod refusals;
#[path = "api/support_tickets.rs"]
mod support_tickets;
#[path = "api/tickets.rs"]
mod tickets;
#[path = "api/tokens.rs"]
mod tokens;
#[path = "api/two_factor.rs"]
mod two_factor;
#[path = "api/webshop.rs"]
mod webshop;
#[path = "api/webshop_cart.rs"]
mod webshop_cart;
#[path = "api/webshop_orders.rs"]
mod webshop_orders;
#[path = "api/webshop_showroom.rs"]
mod webshop_showroom;

const START_MILLIS: i64 = 1_765_000_000_000;
const SESSION_TTL_S: u64 = 7_200;
const SERVER_ID: i32 = 1;
const SERVER_NAME: &str = "TestServer";
const DORION: i32 = 7000;
const PEER: &str = "203.0.113.7:54321";

// ---------------------------------------------------------------------------------------------
// Fake World

#[derive(Default)]
struct FakeWorld {
    sessions: Mutex<HashMap<SessionKey, AccountId>>,
    /// The sessions of logins that wait for their 2FA code: no session yet (r2-gm-auth-1).
    held: Mutex<HashMap<SessionKey, AccountId>>,
    opened: Mutex<Vec<SessionKey>>,
    /// The addresses the login API named (P9-288): `("open", login)` and `("session", request)`.
    froms: Mutex<Vec<(&'static str, std::net::IpAddr)>>,
    /// World answers nothing (shut down, database failure behind it).
    unavailable: AtomicBool,
    /// The accounts are banned.
    punished: AtomicBool,
    /// A logout cannot be made (World cannot answer).
    logout_fails: AtomicBool,
}

impl FakeWorld {
    /// A new key, never repeated.
    fn draw(&self) -> SessionKey {
        let mut opened = self.opened.lock().unwrap();
        let key = SessionKey::new(format!("{:020x}", opened.len() + 0xabc));
        opened.push(key.clone());
        key
    }

    fn may_open(&self) -> Result<(), GatewayError> {
        if self.unavailable.load(Ordering::SeqCst) {
            return Err(GatewayError::Unavailable);
        }
        if self.punished.load(Ordering::SeqCst) {
            return Err(GatewayError::Punished);
        }
        Ok(())
    }

    /// `key` becomes the one session of `account`.
    fn open_as(&self, account: AccountId, key: SessionKey) {
        let mut sessions = self.sessions.lock().unwrap();
        sessions.retain(|_, a| *a != account);
        sessions.insert(key, account);
    }
}

impl WorldGateway for FakeWorld {
    async fn open_session(&self, account: &AccountRow) -> Result<SessionKey, GatewayError> {
        self.may_open()?;
        let key = self.draw();
        self.open_as(account.id, key.clone());
        Ok(key)
    }

    async fn hold_session_from(
        &self,
        account: &AccountRow,
        from: std::net::IpAddr,
    ) -> Result<SessionKey, GatewayError> {
        self.froms.lock().unwrap().push(("hold", from));
        self.may_open()?;
        let key = self.draw();
        self.held.lock().unwrap().insert(key.clone(), account.id);
        Ok(key)
    }

    async fn release_session(
        &self,
        session: &SessionKey,
        _from: Option<std::net::IpAddr>,
    ) -> Result<(), GatewayError> {
        if self.unavailable.load(Ordering::SeqCst) {
            return Err(GatewayError::Unavailable);
        }
        let account = self.held.lock().unwrap().remove(session);
        let account = account.ok_or(GatewayError::SessionRejected)?;
        self.open_as(account, session.clone());
        Ok(())
    }

    async fn session(&self, session: &SessionKey) -> Result<AccountId, GatewayError> {
        if self.unavailable.load(Ordering::SeqCst) {
            return Err(GatewayError::Unavailable);
        }
        self.sessions
            .lock()
            .unwrap()
            .get(session)
            .copied()
            .ok_or(GatewayError::SessionRejected)
    }

    async fn open_session_from(
        &self,
        account: &AccountRow,
        from: std::net::IpAddr,
    ) -> Result<SessionKey, GatewayError> {
        self.froms.lock().unwrap().push(("open", from));
        self.open_session(account).await
    }

    async fn session_from(
        &self,
        session: &SessionKey,
        from: std::net::IpAddr,
    ) -> Result<AccountId, GatewayError> {
        self.froms.lock().unwrap().push(("session", from));
        self.session(session).await
    }

    async fn select(
        &self,
        _account: AccountId,
        _session: &SessionKey,
        _character: CharacterId,
    ) -> Result<ZoneTicket, GatewayError> {
        Err(GatewayError::ZoneNotServed)
    }

    async fn open_channels(&self) -> Result<Vec<(ZoneId, u16)>, GatewayError> {
        if self.unavailable.load(Ordering::SeqCst) {
            return Err(GatewayError::Unavailable);
        }
        Ok(Vec::new())
    }

    async fn logout(&self, session: &SessionKey) -> Result<(), GatewayError> {
        if self.logout_fails.load(Ordering::SeqCst) {
            return Err(GatewayError::Unavailable);
        }
        self.sessions.lock().unwrap().remove(session);
        self.held.lock().unwrap().remove(session);
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------
// Fixture

struct Fixture {
    state: LoginState,
    clock: Arc<ManualClock>,
    accounts: Arc<MemAccountRepo>,
    characters: Arc<MemCharacterRepo>,
    world: Arc<FakeWorld>,
}

fn config() -> LoginConfig {
    LoginConfig {
        bind: "127.0.0.1:0".parse().unwrap(),
        dev_bind: None,
        tls: TlsConfig {
            cert_path: "certs/server-cert.pem".into(),
            key_path: "certs/server-key.pem".into(),
            ca_path: None,
        },
        server_id: SERVER_ID,
        servers: vec![ListedServer {
            id: SERVER_ID,
            name: SERVER_NAME.to_owned(),
        }],
        session_ttl_s: SESSION_TTL_S,
        lan_public_ip: None,
        limits: ro_login::LoginLimits::default(),
        gm_networks: ro_util::source_limit::AllowedNetworks::EVERYWHERE,
        pre_login_salt: None,
    }
}

fn dorion() -> ZoneDefinition {
    ZoneDefinition {
        zone_id: ZoneId(DORION),
        zone_name: "Dorion".to_owned(),
        zone_packet_name: "New_Dorion".to_owned(),
        room_type: RoomType::None,
        event_room_type: None,
        dungeon_type: None,
        zone_type: ZoneAbilityType::ZoneAbilityNeutral,
        zone_flags: 0,
        tariff: 10,
        minimum_level: 1,
        maximum_level: 85,
        general_chat_id: 7000,
        trade_chat_id: 7000,
        loyalty_source: 50,
        loyalty_target: -50,
        is_pvp_coin_drop: false,
        is_add_loyalty_monthly: false,
        is_trade_other_nation: false,
        is_trade_same_nation: true,
        trade_player_merchant: 1,
        is_talk_other_nation: false,
        is_talk_same_nation: false,
        is_attack_same_nation: false,
        is_attack_other_nation: false,
        is_war_zone: false,
        is_friendly_npc: false,
        is_clan_update: false,
        is_blink_enabled: true,
        is_player_kill_zone: false,
        is_player_kill_event_zone: false,
        is_event_zone: false,
        is_block_pawn: false,
        maximum_users: 1000,
        row_status: ValueStatus::Observed,
    }
}

fn fixture(settings: MemServerSettings) -> Fixture {
    fixture_with(settings, |accounts| accounts)
}

/// A fixture whose login API reads accounts through `wrap(accounts)`.
fn fixture_with<A: AccountRepo + 'static>(
    settings: MemServerSettings,
    wrap: impl FnOnce(Arc<MemAccountRepo>) -> Arc<A>,
) -> Fixture {
    fixture_configured(&config(), settings, wrap)
}

/// A fixture of a login API configured by `cfg`.
fn fixture_configured<A: AccountRepo + 'static>(
    cfg: &LoginConfig,
    settings: MemServerSettings,
    wrap: impl FnOnce(Arc<MemAccountRepo>) -> Arc<A>,
) -> Fixture {
    fixture_built(cfg, settings, wrap, FIXTURE_SEED)
}

/// The RNG seed of the fixtures.
const FIXTURE_SEED: u64 = 19;

/// A fixture configured by `cfg` whose RNG is seeded with `seed` (auto-register on).
fn fixture_seeded(cfg: &LoginConfig, seed: u64) -> Fixture {
    fixture_built(cfg, auto_register(true), |accounts| accounts, seed)
}

fn fixture_built<A: AccountRepo + 'static>(
    cfg: &LoginConfig,
    settings: MemServerSettings,
    wrap: impl FnOnce(Arc<MemAccountRepo>) -> Arc<A>,
    seed: u64,
) -> Fixture {
    let clock = Arc::new(ManualClock::new(START_MILLIS));
    let accounts = Arc::new(MemAccountRepo::new(clock.clone()));
    let characters = Arc::new(MemCharacterRepo::new(accounts.clone(), clock.clone()));
    let world = Arc::new(FakeWorld::default());
    let content = ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap())
        .zone(dorion())
        .build()
        .unwrap();
    let state = LoginState::new(
        cfg,
        LoginDeps {
            accounts: wrap(accounts.clone()),
            characters: characters.clone(),
            settings: Arc::new(settings),
            gateway: world.clone(),
            passwords: PasswordHasher::for_tests(2),
            content: ContentHandle::new(content),
            clock: clock.clone() as Arc<dyn Clock>,
            rng: Box::new(StdRng::seed_from_u64(seed)),
        },
    )
    .unwrap();
    Fixture {
        state,
        clock,
        accounts,
        characters,
        world,
    }
}

fn auto_register(on: bool) -> MemServerSettings {
    MemServerSettings::new().with("auto_register", if on { "true" } else { "false" })
}

struct Answer {
    status: StatusCode,
    content_type: Option<String>,
    bytes: Vec<u8>,
}

impl Answer {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.bytes).unwrap_or_else(|_| {
            panic!(
                "not JSON (status {}): {:?}",
                self.status,
                String::from_utf8_lossy(&self.bytes)
            )
        })
    }

    /// Decodes the body as the cataloged s2c object of `path` (success or refusal); proves the
    /// body has exactly the official keys (s2c objects refuse unknown keys).
    fn decoded(&self, path: &str) -> HttpBody {
        decode_http_json(path, Dir::S2C, &self.bytes)
            .unwrap_or_else(|e| panic!("{path}: {e}: {:?}", String::from_utf8_lossy(&self.bytes)))
    }

    fn assert_refusal(&self, status: StatusCode, message: &str) {
        assert_eq!(
            self.status,
            status,
            "{:?}",
            String::from_utf8_lossy(&self.bytes)
        );
        assert_eq!(
            self.json(),
            json!({"type": "error", "message": message}),
            "the refusal is the official envelope"
        );
        assert_eq!(
            self.content_type.as_deref(),
            Some(facts::HTTP_RESPONSE_CONTENT_TYPE)
        );
    }
}

impl Fixture {
    async fn send(
        &self,
        method: Method,
        path: &str,
        token: Option<&str>,
        body: impl Into<Body>,
        peer: SocketAddr,
    ) -> Answer {
        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::CONTENT_TYPE, "application/json");
        if let Some(token) = token {
            request = request.header(header::AUTHORIZATION, token);
        }
        let request = request.body(body.into()).unwrap();
        // The listener adds the peer address to every request (serve.rs).
        let response = router(self.state.clone())
            .layer(Extension(ConnectInfo(peer)))
            .oneshot(request)
            .await
            .unwrap();
        let status = response.status();
        let content_type = response
            .headers()
            .get(header::CONTENT_TYPE)
            .map(|v| v.to_str().unwrap().to_owned());
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec();
        Answer {
            status,
            content_type,
            bytes,
        }
    }

    async fn post(&self, path: &str, token: Option<&str>, body: Value) -> Answer {
        self.send(
            Method::POST,
            path,
            token,
            serde_json::to_vec(&body).unwrap(),
            PEER.parse().unwrap(),
        )
        .await
    }

    async fn pre_login(&self, user: &str) -> String {
        self.pre_login_from(user, PEER.parse().unwrap()).await
    }

    async fn pre_login_from(&self, user: &str, peer: SocketAddr) -> String {
        let answer = self
            .send(
                Method::POST,
                "/pre-login",
                None,
                serde_json::to_vec(&json!({"secret": "0".repeat(32), "username": user})).unwrap(),
                peer,
            )
            .await;
        assert_eq!(answer.status, StatusCode::OK);
        match answer.decoded("/pre-login") {
            HttpBody::PreLoginResponse(r) => {
                assert_eq!(r.api_version, facts::HTTP_PRE_LOGIN_API_VERSION);
                assert!(!r.ticket.is_empty());
                r.ticket
            }
            other => panic!("expected a PreLoginResponse, got {other:?}"),
        }
    }

    fn login_body(user: &str, password: &str, ticket: &str) -> Value {
        json!({
            "username": user,
            "password": password,
            "ticket": ticket,
            "mac": "0123456789abcdef0123456789abcdef",
            "motherboard": "01234567-89ab-cdef-0123-456789abcdef"
        })
    }

    async fn login_as(&self, user: &str, password: &str, peer: SocketAddr) -> Answer {
        let ticket = self.pre_login(user).await;
        self.send(
            Method::POST,
            "/login",
            None,
            serde_json::to_vec(&Self::login_body(user, password, &ticket)).unwrap(),
            peer,
        )
        .await
    }

    async fn login(&self, user: &str, password: &str) -> Answer {
        self.login_as(user, password, PEER.parse().unwrap()).await
    }

    /// Logs in and returns the session token.
    async fn token(&self, user: &str, password: &str) -> String {
        let answer = self.login(user, password).await;
        match answer.decoded("/login") {
            HttpBody::LoginResponse(r) => r.token,
            other => panic!("login refused: {other:?}"),
        }
    }

    async fn account(&self, login: &str) -> AccountRow {
        self.accounts.find_by_login(login).await.unwrap().unwrap()
    }

    async fn character(&self, account: AccountId, name: &str) -> CharacterId {
        self.characters
            .create(&NewCharacter {
                account,
                name: name.to_owned(),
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
                stat_points: 10,
                skill_points: [0; 11],
                zone_id: DORION,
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
                    morph_array: (0..MORPH_ARRAY_LEN)
                        .map(|i| u8::try_from(i % 256).unwrap())
                        .collect(),
                },
                start: ro_db::StartGrant::default(),
                guessed_fields: vec![],
            })
            .await
            .unwrap()
            .id
    }
}

fn now_s() -> i64 {
    START_MILLIS / 1000
}

/// A session key World never issued.
const UNKNOWN_SESSION_KEY: &str = "ffffffffffffffffffff";

/// Session claims of `account` with `session_key`, issued now, valid for 100 s.
fn session_claims(account: AccountId, session_key: &str) -> SessionTokenClaims {
    SessionTokenClaims {
        user_id: i32::try_from(account.0).unwrap(),
        username: "Ali".to_owned(),
        email: String::new(),
        ip: PEER.to_owned(),
        security: String::new(),
        motherboard: "01234567-89ab-cdef-0123-456789abcdef".to_owned(),
        is_login: true,
        mobile_login: 0,
        session_key: session_key.to_owned(),
        sub: "00000000-0000-4000-8000-000000000001".to_owned(),
        preferred_username: "Ali".to_owned(),
        exp: now_s() + 100,
        iat: now_s(),
    }
}

/// A session token signed with the server's session key (K123) for `session_key`.
fn session_token(f: &Fixture, account: AccountId, session_key: &str) -> String {
    f.state
        .token_keys()
        .sign(&session_claims(account, session_key))
        .unwrap()
}

/// The claim names of a token's payload, in their order on the wire.
fn claim_names(token: &str) -> Vec<String> {
    let payload = URL_SAFE_NO_PAD
        .decode(token.split('.').nth(1).unwrap())
        .unwrap();
    let text = String::from_utf8(payload).unwrap();
    let value: Value = serde_json::from_str(&text).unwrap();
    let mut names: Vec<(usize, String)> = value
        .as_object()
        .unwrap()
        .keys()
        .map(|k| (text.find(&format!("\"{k}\":")).unwrap(), k.clone()))
        .collect();
    names.sort();
    names.into_iter().map(|(_, k)| k).collect()
}

/// The official session token claims in their order (prototype logs/server_fullproxy2.log:147 and
/// server_fullproxy3.log:147, names only).
const SESSION_CLAIMS: [&str; 13] = [
    "user_id",
    "username",
    "email",
    "ip",
    "security",
    "motherboard",
    "is_login",
    "mobile_login",
    "session_key",
    "sub",
    "preferred_username",
    "exp",
    "iat",
];

/// The claims the official character ticket adds after the session claims (prototype
/// logs/server_fullproxy2.log:189 and server_fullproxy3.log:189, names only).
const CHARACTER_CLAIMS: [&str; 6] = [
    "clan_id",
    "character_id",
    "level",
    "zoneId",
    "server_id",
    "world_route",
];

async fn stored_account(accounts: &MemAccountRepo, login: &str, password: &str) -> AccountRow {
    let hash = PasswordHasher::for_tests(1).hash(password).await.unwrap();
    accounts.create(login, &hash).await.unwrap()
}

//! `/create-character` and `/select-character` (Task 28) through the router, without a socket or a
//! database: in-memory repositories, creation content built in memory (`ContentBuilder`), a fake
//! World that checks the session and the owner like `ro_game::world` does, a `ManualClock` and a
//! seeded RNG (R-ARCH-8).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use std::collections::HashMap;
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::{Arc, Mutex};

use axum::Extension;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Method, Request, StatusCode, header};
use glam::Vec3;
use rand::SeedableRng;
use rand::rngs::StdRng;
use ro_content::creation::{derived_max_health, derived_max_mana};
use ro_content::test_support::ContentBuilder;
use ro_content::{
    AppearanceList, AppearanceOption, CharacterClass, ClassCoefficient, ClassStart, ContentHandle,
    LevelSelection, Nation, PlayerClass, Race, TattooOption, ValueStatus, ZoneDefinition,
    ZoneLevel,
};
use ro_db::{
    AccountRepo, AccountRow, CharacterRepo, CharacterRow, MemAccountRepo, MemCharacterRepo,
};
use ro_db::{MORPH_ARRAY_LEN, MemServerSettings, PasswordHasher};
use ro_login::jwt::{CharacterTicketClaims, SessionTokenClaims};
use ro_login::{
    GatewayError, LoginConfig, LoginDeps, LoginState, TlsConfig, WorldGateway, ZoneTicket, router,
};
use ro_protocol::Dir;
use ro_protocol::enums::{RoomType, ZoneAbilityType};
use ro_protocol::facts;
use ro_protocol::http::{CharacterListEntry, HttpBody, SelectCharacterResponse, decode_http_json};
use ro_util::credential::SessionKey;
use ro_util::{AccountId, CharacterId, ClientBuild, Clock, ManualClock, ZoneId};
use serde_json::{Value, json};
use tower::ServiceExt as _;

const START_MILLIS: i64 = 1_765_000_000_000;
const SERVER_ID: i32 = 1;
const DORION: i32 = 7000;
const DORION_LEVEL: &str = "/Game/Maps/Dorion/L_Dorion";
const ZONE_IP: Ipv4Addr = Ipv4Addr::new(127, 0, 0, 1);
/// UDP port of the fake zone endpoint; not the zone number, so a swap of `ZonePort` and
/// `m_nZoneNumber` fails.
const ZONE_PORT: u16 = 7100;
/// Largest UDP port whose TCP port (+ `tcp.port_offset`) is still a port.
const LARGEST_ZONE_PORT: u16 = 45_535;
const PEER: &str = "203.0.113.7:54321";
/// Positions 0..LIST_LEN of every creator list of the test races.
const LIST_LEN: i32 = 3;
/// Real Archmage factors of `live_ram_COEFFICIENT.jsonl` (build 2026-12-04): hp, mp, SP.
const ARCHMAGE_FACTORS: (f32, f32, f32) = (0.001, 0.0018, 0.0);

// ---------------------------------------------------------------------------------------------
// Fake World

/// What the fake World answers to a selection whose session and owner are right.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SelectOutcome {
    Admit,
    ZoneNotServed,
    ChannelsFull,
    Punished,
    ZoneIpv6,
}

/// Checks the session and the owner like World (Task 21): the session must be live and belong to
/// the account, the character must be a living character of that account.
struct FakeWorld {
    characters: Arc<MemCharacterRepo>,
    sessions: Mutex<HashMap<SessionKey, AccountId>>,
    opened: Mutex<usize>,
    outcome: Mutex<SelectOutcome>,
    /// The UDP port and the channel of an admitted selection.
    endpoint: Mutex<(u16, u32)>,
    /// Every selection World was asked for: (account, session, character).
    selects: Mutex<Vec<(AccountId, SessionKey, CharacterId)>>,
    /// The open channels World reports: (zone, channel number).
    open: Mutex<Vec<(ZoneId, u16)>>,
}

impl FakeWorld {
    fn new(characters: Arc<MemCharacterRepo>) -> Self {
        Self {
            characters,
            sessions: Mutex::default(),
            opened: Mutex::default(),
            outcome: Mutex::new(SelectOutcome::Admit),
            endpoint: Mutex::new((ZONE_PORT, 1)),
            selects: Mutex::default(),
            open: Mutex::new(vec![(ZoneId(DORION), 1)]),
        }
    }

    fn select_count(&self) -> usize {
        self.selects.lock().unwrap().len()
    }
}

impl WorldGateway for FakeWorld {
    async fn open_session(&self, account: &AccountRow) -> Result<SessionKey, GatewayError> {
        let mut opened = self.opened.lock().unwrap();
        *opened += 1;
        let key = SessionKey::new(format!("{:020x}", *opened + 0xabc));
        let mut sessions = self.sessions.lock().unwrap();
        sessions.retain(|_, a| *a != account.id);
        sessions.insert(key.clone(), account.id);
        Ok(key)
    }

    async fn session(&self, session: &SessionKey) -> Result<AccountId, GatewayError> {
        self.sessions
            .lock()
            .unwrap()
            .get(session)
            .copied()
            .ok_or(GatewayError::SessionRejected)
    }

    async fn select(
        &self,
        account: AccountId,
        session: &SessionKey,
        character: CharacterId,
    ) -> Result<ZoneTicket, GatewayError> {
        self.selects
            .lock()
            .unwrap()
            .push((account, session.clone(), character));
        let owner = self.sessions.lock().unwrap().get(session).copied();
        if owner != Some(account) {
            return Err(GatewayError::SessionRejected);
        }
        let row = self.characters.load(character).await.unwrap();
        if row.is_none_or(|row| row.account != account) {
            return Err(GatewayError::CharacterNotOwned);
        }
        let outcome = *self.outcome.lock().unwrap();
        let zone_ip = match outcome {
            SelectOutcome::Admit => IpAddr::V4(ZONE_IP),
            SelectOutcome::ZoneIpv6 => IpAddr::V6(Ipv6Addr::LOCALHOST),
            SelectOutcome::ZoneNotServed => return Err(GatewayError::ZoneNotServed),
            SelectOutcome::ChannelsFull => return Err(GatewayError::ChannelsFull),
            SelectOutcome::Punished => return Err(GatewayError::Punished),
        };
        let (zone_port, channel) = *self.endpoint.lock().unwrap();
        Ok(ZoneTicket {
            zone_ip,
            zone_port,
            zone: ZoneId(DORION),
            channel,
            // the channel's wire zone number, as the server wiring computes it
            wire_zone: ZoneId(DORION + i32::try_from(channel).unwrap() - 1),
        })
    }

    async fn open_channels(&self) -> Result<Vec<(ZoneId, u16)>, GatewayError> {
        Ok(self.open.lock().unwrap().clone())
    }

    async fn logout(&self, session: &SessionKey) -> Result<(), GatewayError> {
        self.sessions.lock().unwrap().remove(session);
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------
// Content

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
        general_chat_id: DORION,
        trade_chat_id: DORION,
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

/// A `content.class_start` row: STR, STA, DEX, INT, CHA, points, HP, MP and the statuses.
#[allow(clippy::too_many_arguments, reason = "one column per argument")]
fn start(
    race: Race,
    nation: Nation,
    character_class: CharacterClass,
    class: PlayerClass,
    stats: [i32; 6],
    vitals: (i32, i32),
    vital_status: ValueStatus,
) -> ClassStart {
    ClassStart {
        race,
        nation,
        character_class,
        class,
        strength: stats[0],
        stamina: stats[1],
        dexterity: stats[2],
        intelligence: stats[3],
        charisma: stats[4],
        stat_points: stats[5],
        stat_status: ValueStatus::Guessed,
        maximum_health: vitals.0,
        maximum_mana: vitals.1,
        vital_status,
        zone_id: ZoneId(DORION),
        location_cm: Vec3::new(-103_610.45, -2891.3936, -56.871857),
        rotation_yaw_deg: 0.0,
        random_radius_cm: 1880.2515,
    }
}

/// Karus warrior and mage, Elmorad warrior (class_start.md §1c values).
fn starts() -> Vec<ClassStart> {
    vec![
        start(
            Race::OrcWarriorMale,
            Nation::Karus,
            CharacterClass::Warrior,
            PlayerClass::Warlord,
            [70, 70, 60, 50, 40, 10],
            (41, 21),
            ValueStatus::Observed,
        ),
        start(
            Race::OrcMageFemale,
            Nation::Karus,
            CharacterClass::Mage,
            PlayerClass::Archmage,
            [50, 40, 50, 75, 75, 10],
            (32, 62),
            ValueStatus::Guessed,
        ),
        start(
            Race::HumanWarriorBarbar,
            Nation::Elmorad,
            CharacterClass::Warrior,
            PlayerClass::ProteanKnight,
            [70, 70, 60, 50, 40, 10],
            (41, 21),
            ValueStatus::Observed,
        ),
    ]
}

fn archmage_coefficient() -> ClassCoefficient {
    let (hp, mp, sp) = ARCHMAGE_FACTORS;
    ClassCoefficient {
        class_code: i32::from(u8::from(PlayerClass::Archmage)),
        short_sword: 0.0,
        sword: 0.0,
        axe: 0.0,
        club: 0.0,
        spear: 0.0,
        pole: 0.0,
        staff: 0.0,
        bow: 0.0,
        jamadar: 0.0,
        health_factor: hp,
        intelligence_mana_factor: mp,
        stamina_mana_factor: sp,
        defense_factor: 1.0,
        hit_rate: 0.0,
        evasion_rate: 0.0,
    }
}

fn content() -> ro_content::Content {
    let mut b = ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap())
        .zone(dorion())
        .zone_level(ZoneLevel {
            zone_id: ZoneId(DORION),
            level_path: DORION_LEVEL.to_owned(),
            map_name: Some("Dorion".to_owned()),
            level_selection: LevelSelection::Only,
            is_default: true,
            landing_level_number: None,
            row_status: ValueStatus::Observed,
        })
        .class_coefficient(archmage_coefficient());
    for s in starts() {
        for position in 0..LIST_LEN {
            for list in [
                AppearanceList::SkinColor,
                AppearanceList::EyeTexture,
                AppearanceList::HairMesh,
            ] {
                b = b.appearance_option(
                    s.race,
                    list,
                    AppearanceOption {
                        position,
                        color: None,
                        asset_path: None,
                    },
                );
            }
            b = b.tattoo(
                s.race,
                TattooOption {
                    position,
                    base_color_image: String::new(),
                },
            );
        }
        b = b.class_start(s);
    }
    b.build().unwrap()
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

struct Answer {
    status: StatusCode,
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
    }

    fn assert_created(&self) {
        assert_eq!(self.status, StatusCode::OK);
        match self.decoded("/create-character") {
            HttpBody::CreateCharacterResponse(r) => {
                assert_eq!(r.outcome, facts::HTTP_OUTCOME_SUCCESS);
                assert_eq!(r.message, facts::HTTP_CREATE_CHARACTER_MESSAGE);
            }
            other => panic!("expected a CreateCharacterResponse, got {other:?}"),
        }
    }
}

fn fixture() -> Fixture {
    let clock = Arc::new(ManualClock::new(START_MILLIS));
    let accounts = Arc::new(MemAccountRepo::new(clock.clone()));
    let characters = Arc::new(MemCharacterRepo::new(accounts.clone(), clock.clone()));
    let world = Arc::new(FakeWorld::new(characters.clone()));
    let state = LoginState::new(
        &LoginConfig {
            bind: "127.0.0.1:0".parse().unwrap(),
            dev_bind: None,
            tls: TlsConfig {
                cert_path: "unused".into(),
                key_path: "unused".into(),
                ca_path: None,
            },
            server_id: SERVER_ID,
            servers: Vec::new(),
            session_ttl_s: 7_200,
            lan_public_ip: None,
            limits: ro_login::LoginLimits::default(),
            gm_networks: ro_util::source_limit::AllowedNetworks::EVERYWHERE,
            pre_login_salt: None,
        },
        LoginDeps {
            accounts: accounts.clone(),
            characters: characters.clone(),
            settings: Arc::new(MemServerSettings::new().with("auto_register", "true")),
            gateway: world.clone(),
            passwords: PasswordHasher::for_tests(2),
            content: ContentHandle::new(content()),
            clock: clock.clone() as Arc<dyn Clock>,
            rng: Box::new(StdRng::seed_from_u64(28)),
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

/// The 19 keys of the one recorded client request (catalog `CreateCharacterRequest`), with a valid
/// appearance of the test content.
fn create_body(name: &str, nation: i64, class: i64, race: Race) -> Value {
    json!({
        "name": name,
        "serverId": SERVER_ID,
        "nation": nation,
        "classid": class,
        "Race": u8::from(race),
        "SkinColorIndex": 0,
        "EyeIndex": 1,
        "HairIndex": 2,
        "HairRgb": -16_711_936,
        "LipKenar": 2,
        "LipOrta": 3,
        "EyeShadow": 4,
        "EyeLash": 5,
        "EyeRgb": 1,
        "MorfArray": "00".repeat(MORPH_ARRAY_LEN),
        "TattoImageIdxHead": 255,
        "TattoColor": 6,
        "MaskScalar": 16,
        "FadeDistance": 1
    })
}

fn karus_warrior(name: &str) -> Value {
    create_body(name, 1, 0, Race::OrcWarriorMale)
}

impl Fixture {
    async fn post(&self, path: &str, token: Option<&str>, body: &Value) -> Answer {
        let mut request = Request::builder()
            .method(Method::POST)
            .uri(path)
            .header(header::CONTENT_TYPE, "application/json");
        if let Some(token) = token {
            request = request.header(header::AUTHORIZATION, token);
        }
        let request = request
            .body(Body::from(serde_json::to_vec(body).unwrap()))
            .unwrap();
        let peer: SocketAddr = PEER.parse().unwrap();
        let response = router(self.state.clone())
            .layer(Extension(ConnectInfo(peer)))
            .oneshot(request)
            .await
            .unwrap();
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec();
        Answer { status, bytes }
    }

    /// Logs `user` in (auto-register) and returns the session token.
    async fn token(&self, user: &str) -> String {
        let pre = self
            .post(
                "/pre-login",
                None,
                &json!({"secret": "0".repeat(32), "username": user}),
            )
            .await
            .json();
        let ticket = pre["ticket"].as_str().unwrap();
        let answer = self
            .post(
                "/login",
                None,
                &json!({
                    "username": user,
                    "password": format!("pw-{user}"),
                    "ticket": ticket,
                    "mac": "0123456789abcdef0123456789abcdef",
                    "motherboard": "01234567-89ab-cdef-0123-456789abcdef"
                }),
            )
            .await;
        match answer.decoded("/login") {
            HttpBody::LoginResponse(r) => r.token,
            other => panic!("login refused: {other:?}"),
        }
    }

    async fn account(&self, login: &str) -> AccountRow {
        self.accounts.find_by_login(login).await.unwrap().unwrap()
    }

    async fn rows(&self, account: AccountId) -> Vec<CharacterRow> {
        self.characters.list(account).await.unwrap()
    }

    async fn list(&self, token: &str) -> Vec<CharacterListEntry> {
        let answer = self
            .post("/characters", Some(token), &json!({"serverId": SERVER_ID}))
            .await;
        match answer.decoded("/characters") {
            HttpBody::CharactersResponse(r) => r.characters,
            other => panic!("expected a CharactersResponse, got {other:?}"),
        }
    }

    /// Creates a Karus warrior and returns its character ticket.
    async fn warrior_ticket(&self, token: &str, name: &str) -> String {
        self.post("/create-character", Some(token), &karus_warrior(name))
            .await
            .assert_created();
        self.list(token)
            .await
            .into_iter()
            .find(|c| c.name == name)
            .unwrap()
            .ticket
    }

    async fn select(&self, token: &str, ticket: &str) -> Answer {
        self.post("/select-character", Some(token), &json!({"ticket": ticket}))
            .await
    }

    /// Moves the clock past the selection interval of the login API.
    fn after_select_interval(&self) {
        self.clock.advance(std::time::Duration::from_secs(1));
    }
}

fn now_s() -> i64 {
    START_MILLIS / 1000
}

/// The claims of a session token of `f`'s login API.
fn claims(f: &Fixture, token: &str) -> SessionTokenClaims {
    f.state.token_keys().verify(token, now_s()).unwrap()
}

/// A character ticket signed with `f`'s character-ticket key (K123) for `session` and `character`.
fn ticket_of(f: &Fixture, session: SessionTokenClaims, character: i64) -> String {
    let s = session;
    f.state
        .token_keys()
        .sign(&CharacterTicketClaims {
            user_id: s.user_id,
            username: s.username,
            email: s.email,
            ip: s.ip,
            security: s.security,
            motherboard: s.motherboard,
            is_login: s.is_login,
            mobile_login: s.mobile_login,
            session_key: s.session_key,
            sub: s.sub,
            preferred_username: s.preferred_username,
            exp: s.exp,
            iat: s.iat,
            clan_id: -1,
            character_id: i32::try_from(character).unwrap(),
            level: 1,
            zone_id: DORION,
            server_id: SERVER_ID,
            world_route: "0".repeat(64),
        })
        .unwrap()
}

// ---------------------------------------------------------------------------------------------
// /create-character

// covers: http:create_character
#[tokio::test]
async fn create_then_list_shows_the_new_character() {
    let f = fixture();
    let token = f.token("Ali").await;
    assert!(
        f.list(&token).await.is_empty(),
        "vacuum guard: no character yet"
    );

    f.post(
        "/create-character",
        Some(&token),
        &karus_warrior("Dabrin_1"),
    )
    .await
    .assert_created();

    let ali = f.account("Ali").await;
    let rows = f.rows(ali.id).await;
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row.name, "Dabrin_1");
    assert_eq!(
        (row.nation, row.race),
        (1, i32::from(u8::from(Race::OrcWarriorMale)))
    );
    assert_eq!(row.class, i32::from(u8::from(PlayerClass::Warlord)));
    assert_eq!((row.level, row.health, row.mana), (1, 41, 21));
    assert_eq!(row.zone_id, DORION);
    assert_eq!(row.appearance.morph_array, vec![0; MORPH_ARRAY_LEN]);
    assert_eq!(row.appearance.hair_color, -16_711_936);
    assert_eq!(row.appearance.head_tattoo_image_index, 255);

    let list = f.list(&token).await;
    assert_eq!(list.len(), 1);
    let entry = &list[0];
    assert_eq!(entry.name, "Dabrin_1");
    assert_eq!(i64::from(entry.character_id), row.id.0);
    assert_eq!(entry.zone, DORION);
    assert_eq!(entry.zone_name, "Dorion 1");
    assert_eq!(entry.morph_hex, "00".repeat(MORPH_ARRAY_LEN));
    assert_eq!(entry.hair_rgb, -16_711_936);

    // The ids also arrive as decimal strings (catalog `string_or_number`, guessed tolerance).
    let mut as_strings = karus_warrior("Dabrin_2");
    as_strings["serverId"] = json!("1");
    as_strings["nation"] = json!("1");
    as_strings["classid"] = json!("0");
    f.post("/create-character", Some(&token), &as_strings)
        .await
        .assert_created();
    assert_eq!(f.list(&token).await.len(), 2);
}

#[tokio::test]
async fn create_mage_succeeds_with_guessed_vitals() {
    let f = fixture();
    let token = f.token("Ali").await;
    f.post(
        "/create-character",
        Some(&token),
        &create_body("Magus", 1, 2, Race::OrcMageFemale),
    )
    .await
    .assert_created();

    let ali = f.account("Ali").await;
    let rows = f.rows(ali.id).await;
    assert_eq!(rows.len(), 1);
    let mage = &rows[0];
    assert_eq!(mage.class, i32::from(u8::from(PlayerClass::Archmage)));
    // The mage's vital_status is guessed: HP and MP come from the class_start.md §1c formulas, not
    // from the row (32/62).
    let coefficient = archmage_coefficient();
    let (health, mana) = (
        derived_max_health(&coefficient, 1, 40),
        derived_max_mana(&coefficient, 1, 40, 75),
    );
    assert_eq!((mage.health, mage.mana), (health, mana));
    assert!(health > 0 && mana > 0, "vacuum guard: {health} / {mana}");
    assert_eq!((mage.intelligence, mage.charisma), (75, 75));
}

#[tokio::test]
async fn create_kurian_is_refused() {
    let f = fixture();
    let token = f.token("Ali").await;
    // `classid` 4 is CharacterClassMax, the Kurian row: no class_start row has it (K45).
    f.post(
        "/create-character",
        Some(&token),
        &create_body("Kurian", 1, 4, Race::OrcWarriorMale),
    )
    .await
    .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_CHARACTER_NOT_CREATABLE);
    // A race of the other nation, an unknown class, nation 0 and an out-of-range race id.
    for body in [
        create_body("Mixed", 1, 0, Race::HumanWarriorBarbar),
        create_body("NoClass", 1, 9, Race::OrcWarriorMale),
        create_body("NoNation", 0, 0, Race::OrcWarriorMale),
        {
            let mut b = karus_warrior("BadRace");
            b["Race"] = json!(100_000);
            b
        },
    ] {
        f.post("/create-character", Some(&token), &body)
            .await
            .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_CHARACTER_NOT_CREATABLE);
    }
    let ali = f.account("Ali").await;
    assert!(f.rows(ali.id).await.is_empty());
}

#[tokio::test]
async fn an_appearance_out_of_range_is_refused() {
    let f = fixture();
    let token = f.token("Ali").await;
    let mut cases = Vec::new();
    for (key, value) in [
        ("SkinColorIndex", json!(LIST_LEN)),
        ("HairIndex", json!(-1)),
        ("TattoImageIdxHead", json!(LIST_LEN)),
        ("MaskScalar", json!(256)),
        ("FadeDistance", json!(i32::MAX)),
        // 122 bytes, 124 bytes, odd length, not hexadecimal.
        ("MorfArray", json!("00".repeat(MORPH_ARRAY_LEN - 1))),
        ("MorfArray", json!("00".repeat(MORPH_ARRAY_LEN + 1))),
        (
            "MorfArray",
            json!(format!("{}0", "00".repeat(MORPH_ARRAY_LEN))),
        ),
        ("MorfArray", json!("zz".repeat(MORPH_ARRAY_LEN))),
    ] {
        let mut body = karus_warrior("Dabrin_1");
        body[key] = value;
        cases.push(body);
    }
    for body in cases {
        f.post("/create-character", Some(&token), &body)
            .await
            .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_CHARACTER_NOT_CREATABLE);
    }
    // Lower-case hex is the same bytes.
    let mut lower = karus_warrior("Dabrin_1");
    lower["MorfArray"] = json!("0a".repeat(MORPH_ARRAY_LEN));
    let mut upper = lower.clone();
    upper["name"] = json!("Dabrin_2");
    upper["MorfArray"] = json!("0A".repeat(MORPH_ARRAY_LEN));
    for body in [lower, upper] {
        f.post("/create-character", Some(&token), &body)
            .await
            .assert_created();
    }
    let ali = f.account("Ali").await;
    for row in f.rows(ali.id).await {
        assert_eq!(row.appearance.morph_array, vec![0x0a; MORPH_ARRAY_LEN]);
    }
}

#[tokio::test]
async fn invalid_names_are_refused() {
    let f = fixture();
    let token = f.token("Ali").await;
    for name in ["ab", "Çiğdem", "has space", "a-b-c", &"x".repeat(21), ""] {
        f.post("/create-character", Some(&token), &karus_warrior(name))
            .await
            .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_CHARACTER_NAME_INVALID);
    }
    let ali = f.account("Ali").await;
    assert!(f.rows(ali.id).await.is_empty());
}

#[tokio::test]
async fn duplicate_name_is_refused_with_the_envelope() {
    let f = fixture();
    let ali = f.token("Ali").await;
    let kaan = f.token("Kaan").await;
    f.post("/create-character", Some(&ali), &karus_warrior("Dabrin"))
        .await
        .assert_created();
    // The same name, case ignored (K68), on the same and on another account.
    for (token, name) in [(&ali, "Dabrin"), (&kaan, "dABRIN")] {
        f.post("/create-character", Some(token), &karus_warrior(name))
            .await
            .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_CHARACTER_NAME_TAKEN);
    }
    let kaan_account = f.account("Kaan").await;
    assert!(f.rows(kaan_account.id).await.is_empty());
}

#[tokio::test]
async fn second_nation_on_one_account_is_refused() {
    let f = fixture();
    let token = f.token("Ali").await;
    f.post("/create-character", Some(&token), &karus_warrior("Karus_1"))
        .await
        .assert_created();
    f.post(
        "/create-character",
        Some(&token),
        &create_body("Elmo_1", 2, 0, Race::HumanWarriorBarbar),
    )
    .await
    .assert_refusal(
        StatusCode::OK,
        facts::HTTP_REFUSAL_CHARACTER_NATION_MISMATCH,
    );
    let ali = f.account("Ali").await;
    assert_eq!(f.rows(ali.id).await.len(), 1);
}

#[tokio::test]
async fn a_fifth_character_is_refused() {
    let f = fixture();
    let token = f.token("Ali").await;
    for i in 0..4 {
        f.post(
            "/create-character",
            Some(&token),
            &karus_warrior(&format!("Hero_{i}")),
        )
        .await
        .assert_created();
    }
    f.post("/create-character", Some(&token), &karus_warrior("Hero_4"))
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_CHARACTER_SLOTS_FULL);
}

#[tokio::test]
async fn create_requires_a_session_and_the_request_object() {
    let f = fixture();
    f.post("/create-character", None, &karus_warrior("Dabrin"))
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_NOT_LOGGED_IN);
    f.post(
        "/create-character",
        Some("garbage"),
        &karus_warrior("Dabrin"),
    )
    .await
    .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_NOT_LOGGED_IN);
    let token = f.token("Ali").await;
    // A body without the keys, a missing key, and another server.
    let mut missing = karus_warrior("Dabrin");
    missing.as_object_mut().unwrap().remove("MorfArray");
    let mut other_server = karus_warrior("Dabrin");
    other_server["serverId"] = json!(SERVER_ID + 1);
    for body in [json!({}), missing, other_server] {
        f.post("/create-character", Some(&token), &body)
            .await
            .assert_refusal(StatusCode::BAD_REQUEST, facts::HTTP_REFUSAL_BAD_REQUEST);
    }
    let ali = f.account("Ali").await;
    assert!(f.rows(ali.id).await.is_empty());
}

// ---------------------------------------------------------------------------------------------
// /select-character

// covers: http:select_character
#[tokio::test]
async fn select_returns_the_dorion_endpoint() {
    let f = fixture();
    let token = f.token("Ali").await;
    let ticket = f.warrior_ticket(&token, "Dabrin").await;
    let ali = f.account("Ali").await;
    let id = f.rows(ali.id).await[0].id;

    let answer = f.select(&token, &ticket).await;
    assert_eq!(answer.status, StatusCode::OK);
    let expected = SelectCharacterResponse {
        outcome: facts::HTTP_OUTCOME_SUCCESS.to_owned(),
        character_id: i32::try_from(id.0).unwrap(),
        message: "Lütfen bekleyiniz, Dorion 1 giriş yapılıyor..".to_owned(),
        zone_number: DORION,
        zone_name: "Dorion 1".to_owned(),
        zone_address: ZONE_IP.to_string(),
        zone_port: i32::from(ZONE_PORT),
        zone_level: "L_Dorion".to_owned(),
    };
    match answer.decoded("/select-character") {
        HttpBody::SelectCharacterResponse(r) => assert_eq!(r, expected),
        other => panic!("expected a SelectCharacterResponse, got {other:?}"),
    }
    // The official key order (catalog, verified), read from the raw body.
    let body = String::from_utf8(answer.bytes.clone()).unwrap();
    let positions: Vec<usize> = [
        "type",
        "character_id",
        "message",
        "m_nZoneNumber",
        "ZoneName",
        "ZoneIP",
        "ZonePort",
        "ZoneNamePacket",
    ]
    .iter()
    .map(|key| body.find(&format!("\"{key}\":")).unwrap())
    .collect();
    assert!(positions.is_sorted(), "{body}");
    // World was asked once, for the session's account and key and the ticket's character.
    let session = SessionKey::new(claims(&f, &token).session_key);
    assert_eq!(
        *f.world.selects.lock().unwrap(),
        vec![(ali.id, session, id)]
    );
}

#[tokio::test]
async fn select_foreign_character_is_refused() {
    let f = fixture();
    let ali_token = f.token("Ali").await;
    let ali_ticket = f.warrior_ticket(&ali_token, "Dabrin").await;
    let ali = f.account("Ali").await;
    let dabrin = f.rows(ali.id).await[0].id;
    let kaan_token = f.token("Kaan").await;
    let kaan = f.account("Kaan").await;

    // Ali's real ticket with Kaan's session: the ticket names another session, World is not asked.
    f.select(&kaan_token, &ali_ticket)
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_NOT_LOGGED_IN);
    assert_eq!(f.world.select_count(), 0);

    // A ticket made with Kaan's own session for Ali's character (as if the key had leaked): only
    // the session key and the character id are taken from it, World refuses the owner.
    let forged = ticket_of(&f, claims(&f, &kaan_token), dabrin.0);
    f.select(&kaan_token, &forged)
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_CHARACTER_NOT_FOUND);
    assert_eq!(
        *f.world.selects.lock().unwrap(),
        vec![(
            kaan.id,
            SessionKey::new(claims(&f, &kaan_token).session_key),
            dabrin
        )]
    );

    // Forged claims naming Ali's account inside Kaan's session change nothing: the account is the
    // session's.
    f.after_select_interval();
    let mut lying = claims(&f, &kaan_token);
    lying.user_id = i32::try_from(ali.id.0).unwrap();
    lying.username = "Ali".to_owned();
    let lying = ticket_of(&f, lying, dabrin.0);
    f.select(&kaan_token, &lying)
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_CHARACTER_NOT_FOUND);
    assert_eq!(f.world.selects.lock().unwrap()[1].0, kaan.id);
}

#[tokio::test]
async fn select_refuses_tokens_that_are_not_a_live_ticket() {
    let f = fixture();
    let token = f.token("Ali").await;
    let ticket = f.warrior_ticket(&token, "Dabrin").await;
    // No session, the session token itself as the ticket (another kind), garbage, an empty body.
    f.post("/select-character", None, &json!({"ticket": ticket}))
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_NOT_LOGGED_IN);
    for bad in [token.as_str(), "garbage", ""] {
        f.select(&token, bad)
            .await
            .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_NOT_LOGGED_IN);
    }
    f.post("/select-character", Some(&token), &json!({}))
        .await
        .assert_refusal(StatusCode::BAD_REQUEST, facts::HTTP_REFUSAL_BAD_REQUEST);
    // An expired ticket of the live session.
    let mut old = claims(&f, &token);
    old.exp = now_s() - 1;
    let expired = ticket_of(&f, old, 1);
    f.select(&token, &expired)
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_NOT_LOGGED_IN);
    assert_eq!(f.world.select_count(), 0);
    // A ticket of an ended session (a newer login of the account).
    let newer = f.token("Ali").await;
    f.select(&newer, &ticket)
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_NOT_LOGGED_IN);
    assert_eq!(f.world.select_count(), 0);
    // The vacuum guard: the newer session's own ticket is accepted.
    let fresh = f.list(&newer).await.remove(0).ticket;
    assert_eq!(f.select(&newer, &fresh).await.json()["type"], "success");
}

#[tokio::test]
async fn select_is_limited_to_one_per_interval_and_account() {
    let f = fixture();
    let token = f.token("Ali").await;
    let ticket = f.warrior_ticket(&token, "Dabrin").await;
    assert_eq!(f.select(&token, &ticket).await.json()["type"], "success");
    f.select(&token, &ticket)
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_SELECT_TOO_SOON);
    assert_eq!(
        f.world.select_count(),
        1,
        "the refused selection never reached World"
    );
    // Another account is not limited by Ali's selection.
    let kaan = f.token("Kaan").await;
    let kaan_ticket = f.warrior_ticket(&kaan, "Kaan_1").await;
    assert_eq!(
        f.select(&kaan, &kaan_ticket).await.json()["type"],
        "success"
    );
    f.after_select_interval();
    assert_eq!(f.select(&token, &ticket).await.json()["type"], "success");
}

#[tokio::test]
async fn select_names_the_channel_world_picked() {
    let f = fixture();
    let token = f.token("Ali").await;
    let ticket = f.warrior_ticket(&token, "Dabrin").await;
    *f.world.endpoint.lock().unwrap() = (ZONE_PORT, 2);
    match f.select(&token, &ticket).await.decoded("/select-character") {
        HttpBody::SelectCharacterResponse(r) => {
            assert_eq!(r.zone_name, "Dorion 2");
            assert_eq!(r.message, "Lütfen bekleyiniz, Dorion 2 giriş yapılıyor..");
            // channel 2 of Dorion throughout: wire zone number 7001, "Dorion 2", its own port
            // (Task 17 review I-2 ruling, guessed until an official channel-2 selection is seen)
            assert_eq!(
                (r.zone_number, r.zone_port),
                (DORION + 1, i32::from(ZONE_PORT))
            );
        }
        other => panic!("expected a SelectCharacterResponse, got {other:?}"),
    }
}

#[tokio::test]
async fn a_zone_port_the_client_cannot_use_is_a_server_error() {
    let f = fixture();
    let token = f.token("Ali").await;
    let ticket = f.warrior_ticket(&token, "Dabrin").await;
    // Port 0, and the first port whose TCP port (+ 20000) passes 65535.
    for port in [0, LARGEST_ZONE_PORT + 1] {
        *f.world.endpoint.lock().unwrap() = (port, 1);
        f.select(&token, &ticket).await.assert_refusal(
            StatusCode::SERVICE_UNAVAILABLE,
            facts::HTTP_REFUSAL_SERVER_ERROR,
        );
        f.after_select_interval();
    }
    // The vacuum guard: the largest usable port is sent.
    *f.world.endpoint.lock().unwrap() = (LARGEST_ZONE_PORT, 1);
    match f.select(&token, &ticket).await.decoded("/select-character") {
        HttpBody::SelectCharacterResponse(r) => {
            assert_eq!(r.zone_port, i32::from(LARGEST_ZONE_PORT));
        }
        other => panic!("expected a SelectCharacterResponse, got {other:?}"),
    }
    assert_eq!(
        i64::from(LARGEST_ZONE_PORT) + facts::TCP_PORT_OFFSET,
        i64::from(u16::MAX),
        "the boundary follows the catalog offset"
    );
}

#[tokio::test]
async fn select_without_a_running_zone_is_refused() {
    let f = fixture();
    let token = f.token("Ali").await;
    let ticket = f.warrior_ticket(&token, "Dabrin").await;
    for (outcome, message) in [
        (
            SelectOutcome::ZoneNotServed,
            facts::HTTP_REFUSAL_ZONE_UNAVAILABLE,
        ),
        (SelectOutcome::ChannelsFull, facts::HTTP_REFUSAL_ZONE_FULL),
        // Phase 6 Task 19.
        (SelectOutcome::Punished, facts::HTTP_REFUSAL_PUNISHED),
        // The client takes an IPv4 address only: a misconfigured endpoint is a server error.
        (SelectOutcome::ZoneIpv6, facts::HTTP_REFUSAL_SERVER_ERROR),
    ] {
        *f.world.outcome.lock().unwrap() = outcome;
        let answer = f.select(&token, &ticket).await;
        let status = if outcome == SelectOutcome::ZoneIpv6 {
            StatusCode::SERVICE_UNAVAILABLE
        } else {
            StatusCode::OK
        };
        answer.assert_refusal(status, message);
        f.after_select_interval();
    }
    assert_eq!(f.world.select_count(), 4);
}

// ---------------------------------------------------------------------------------------------
// Logs

#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl io::Write for Captured {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn tickets_and_session_keys_never_reach_the_log() {
    let captured = Captured::default();
    let writer = captured.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);

    let f = fixture();
    let token = f.token("Ali").await;
    let ticket = f.warrior_ticket(&token, "Dabrin").await;
    f.post("/create-character", Some(&token), &karus_warrior("Dabrin"))
        .await
        .assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_CHARACTER_NAME_TAKEN);
    assert_eq!(f.select(&token, &ticket).await.json()["type"], "success");
    f.select(&token, &ticket).await;
    let kaan = f.token("Kaan").await;
    f.select(&kaan, &ticket).await;
    f.after_select_interval();
    *f.world.outcome.lock().unwrap() = SelectOutcome::ZoneNotServed;
    f.select(&token, &ticket).await;

    let logs = String::from_utf8(captured.0.lock().unwrap().clone()).unwrap();
    for line in [
        "character created",
        "character selected",
        "character name taken",
        "selection refused",
    ] {
        assert!(logs.contains(line), "vacuum guard `{line}`: {logs}");
    }
    let session = claims(&f, &token).session_key;
    let kaan_session = claims(&f, &kaan).session_key;
    // the world route and the subject of the claims (K123)
    let route = f
        .state
        .token_keys()
        .verify::<CharacterTicketClaims>(&ticket, now_s())
        .unwrap()
        .world_route;
    let sub = claims(&f, &token).sub;
    for secret in [
        token.as_str(),
        ticket.as_str(),
        kaan.as_str(),
        session.as_str(),
        kaan_session.as_str(),
        route.as_str(),
        sub.as_str(),
    ] {
        assert!(!logs.contains(secret), "a secret reached the log");
    }
}

// ---------------------------------------------------------------------------------------------
// The channel in the list (K127, Task 17 review N-4)

#[tokio::test]
async fn the_list_names_the_stored_channel_while_it_is_open() {
    let f = fixture();
    let token = f.token("Ali").await;
    f.warrior_ticket(&token, "Dabrin").await;
    let ali = f.account("Ali").await;
    let row = f.rows(ali.id).await.remove(0);
    // the character was last saved on channel 2
    f.characters
        .save_snapshot(&ro_db::CharacterSnapshot {
            id: row.id,
            zone_id: row.zone_id,
            channel: Some(2),
            position: glam::Vec3::new(1.0, 2.0, 3.0),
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
    // channel 2 is not open: the first channel
    assert_eq!(f.list(&token).await[0].zone_name, "Dorion 1");
    // channel 2 opens: the login would take it, and the list says so
    f.world.open.lock().unwrap().push((ZoneId(DORION), 2));
    assert_eq!(f.list(&token).await[0].zone_name, "Dorion 2");
}

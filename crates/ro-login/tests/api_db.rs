//! The login API against the test database: auto-register writes `game.account` with an Argon2id
//! hash (K21, seeded `auto_register = true`), and turning the setting off refuses unknown names;
//! `/create-character` writes `game.character` and the account's nation, and the account's nation
//! refuses a character of the other one (Task 28). Runs in rollback mode (`TestDb::tx`, K100): every
//! write, the setting change included, is rolled back. Everything else is in `api.rs` and
//! `characters.rs`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use axum::Extension;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Method, Request, header};
use glam::Vec3;
use rand::SeedableRng;
use rand::rngs::StdRng;
use ro_content::test_support::ContentBuilder;
use ro_content::{
    AppearanceList, AppearanceOption, CharacterClass, ClassStart, Content, ContentHandle, Nation,
    PlayerClass, Race, ValueStatus, ZoneDefinition,
};
use ro_db::test_support::TestDb;
use ro_db::{
    AccountRepo, AccountRow, MORPH_ARRAY_LEN, PasswordHasher, PgAccountRepo, PgCharacterRepo,
    PgPool, PgServerSettings,
};
use ro_login::{
    GatewayError, LoginConfig, LoginDeps, LoginState, TlsConfig, WorldGateway, ZoneTicket, router,
};
use ro_protocol::enums::{RoomType, ZoneAbilityType};
use ro_protocol::facts;
use ro_util::credential::SessionKey;
use ro_util::{AccountId, CharacterId, ClientBuild, Clock, ManualClock, ZoneId};
use serde_json::{Value, json};
use tower::ServiceExt as _;

#[derive(Default)]
struct FakeWorld(Mutex<HashMap<SessionKey, AccountId>>);

impl WorldGateway for FakeWorld {
    async fn open_session(&self, account: &AccountRow) -> Result<SessionKey, GatewayError> {
        let mut sessions = self.0.lock().unwrap();
        let key = SessionKey::new(format!("{:020x}", sessions.len() + 1));
        sessions.insert(key.clone(), account.id);
        Ok(key)
    }
    async fn session(&self, session: &SessionKey) -> Result<AccountId, GatewayError> {
        self.0
            .lock()
            .unwrap()
            .get(session)
            .copied()
            .ok_or(GatewayError::SessionRejected)
    }
    async fn select(
        &self,
        _: AccountId,
        _: &SessionKey,
        _: CharacterId,
    ) -> Result<ZoneTicket, GatewayError> {
        Err(GatewayError::ZoneNotServed)
    }
    async fn open_channels(&self) -> Result<Vec<(ZoneId, u16)>, GatewayError> {
        Ok(Vec::new())
    }
    async fn logout(&self, session: &SessionKey) -> Result<(), GatewayError> {
        self.0.lock().unwrap().remove(session);
        Ok(())
    }
}

async fn post(state: &LoginState, path: &str, body: Value) -> Value {
    post_as(state, path, None, body).await
}

/// A POST with the session token in `Authorization`, if one is given.
async fn post_as(state: &LoginState, path: &str, token: Option<&str>, body: Value) -> Value {
    let peer: SocketAddr = "198.51.100.1:50000".parse().unwrap();
    let mut request = Request::builder()
        .method(Method::POST)
        .uri(path)
        .header(header::CONTENT_TYPE, "application/json");
    if let Some(token) = token {
        request = request.header(header::AUTHORIZATION, token);
    }
    let request = request
        .body(Body::from(serde_json::to_vec(&body).unwrap()))
        .unwrap();
    let response = router(state.clone())
        .layer(Extension(ConnectInfo(peer)))
        .oneshot(request)
        .await
        .unwrap();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

async fn login(state: &LoginState, user: &str, password: &str) -> Value {
    let pre = post(
        state,
        "/pre-login",
        json!({"secret": "s", "username": user}),
    )
    .await;
    let ticket = pre["ticket"].as_str().unwrap();
    post(
        state,
        "/login",
        json!({"username": user, "password": password, "ticket": ticket, "mac": "m", "motherboard": "b"}),
    )
    .await
}

fn login_state(pool: &PgPool, accounts: Arc<PgAccountRepo>, content: Content) -> LoginState {
    let cfg = LoginConfig {
        bind: "127.0.0.1:0".parse().unwrap(),
        dev_bind: None,
        tls: TlsConfig {
            cert_path: "unused".into(),
            key_path: "unused".into(),
            ca_path: None,
        },
        server_id: 1,
        servers: Vec::new(),
        session_ttl_s: 7_200,
        lan_public_ip: None,
        limits: ro_login::LoginLimits::default(),
        gm_networks: ro_util::source_limit::AllowedNetworks::EVERYWHERE,
        pre_login_salt: None,
    };
    LoginState::new(
        &cfg,
        LoginDeps {
            accounts,
            characters: Arc::new(PgCharacterRepo::new(pool.clone())),
            settings: Arc::new(PgServerSettings::new(pool.clone())),
            gateway: Arc::new(FakeWorld::default()),
            passwords: PasswordHasher::for_tests(2),
            content: ContentHandle::new(content),
            clock: Arc::new(ManualClock::new(1_765_000_000_000)) as Arc<dyn Clock>,
            rng: Box::new(StdRng::seed_from_u64(7)),
        },
    )
    .unwrap()
}

#[tokio::test]
async fn auto_register_creates_the_account_in_postgres_and_can_be_turned_off() {
    let db = TestDb::tx().await;
    let accounts = Arc::new(PgAccountRepo::new(db.pool().clone()));
    let state = login_state(
        db.pool(),
        accounts.clone(),
        ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap())
            .build()
            .unwrap(),
    );

    let answer = login(&state, "DbUser", "db-password").await;
    assert_eq!(answer["type"], "success", "{answer}");
    let row = accounts.find_by_login("dbuser").await.unwrap().unwrap();
    assert_eq!(answer["userid"], json!(row.id.0));
    assert_eq!(answer["accountName"], "DbUser");
    assert!(row.password_hash.as_str().starts_with("$argon2id$"));
    assert!(row.last_login_at.is_some());
    let stored: String =
        sqlx::query_scalar("SELECT password_hash FROM game.account WHERE account_id = $1")
            .bind(row.id.0)
            .fetch_one(db.pool())
            .await
            .unwrap();
    assert!(!stored.contains("db-password"));

    // The same name with another password is refused; the right one logs in.
    assert_eq!(
        login(&state, "DbUser", "other").await,
        json!({"type": "error", "message": facts::HTTP_REFUSAL_CREDENTIALS})
    );
    assert_eq!(
        login(&state, "DbUser", "db-password").await["type"],
        "success"
    );

    sqlx::query("UPDATE game.server_settings SET value = 'false' WHERE key = 'auto_register'")
        .execute(db.pool())
        .await
        .unwrap();
    assert_eq!(
        login(&state, "Second", "pw").await,
        json!({"type": "error", "message": facts::HTTP_REFUSAL_CREDENTIALS})
    );
    assert!(accounts.find_by_login("Second").await.unwrap().is_none());
}

fn dorion() -> ZoneDefinition {
    ZoneDefinition {
        zone_id: ZoneId(7000),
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

/// Creation content: the Karus warrior and the Elmorad warrior of class_start.md §1c, each race
/// with creator lists of three positions.
fn creation_content() -> Content {
    let mut b = ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap()).zone(dorion());
    for (race, nation, class) in [
        (Race::OrcWarriorMale, Nation::Karus, PlayerClass::Warlord),
        (
            Race::HumanWarriorBarbar,
            Nation::Elmorad,
            PlayerClass::ProteanKnight,
        ),
    ] {
        for position in 0..3 {
            for list in [
                AppearanceList::SkinColor,
                AppearanceList::EyeTexture,
                AppearanceList::HairMesh,
            ] {
                b = b.appearance_option(
                    race,
                    list,
                    AppearanceOption {
                        position,
                        color: None,
                        asset_path: None,
                    },
                );
            }
        }
        b = b.class_start(ClassStart {
            race,
            nation,
            character_class: CharacterClass::Warrior,
            class,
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
            zone_id: ZoneId(7000),
            location_cm: Vec3::new(-103_610.45, -2891.3936, -56.871857),
            rotation_yaw_deg: 0.0,
            random_radius_cm: 1880.2515,
        });
    }
    b.build().unwrap()
}

fn create_body(name: &str, nation: Nation, race: Race) -> Value {
    json!({
        "name": name,
        "serverId": 1,
        "nation": u8::from(nation),
        "classid": u8::from(CharacterClass::Warrior),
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

/// The content rows the character's foreign keys need (`character_race_nation_class_fkey`,
/// `character_level_fkey`, `character_zone_id_fkey`) for the two warriors of [`creation_content`]; rolled back with the test.
async fn seed_creation_rows(pool: &PgPool) {
    for (race, nation, class) in [
        (Race::OrcWarriorMale, Nation::Karus, PlayerClass::Warlord),
        (
            Race::HumanWarriorBarbar,
            Nation::Elmorad,
            PlayerClass::ProteanKnight,
        ),
    ] {
        let class = i32::from(u8::from(class));
        sqlx::query(
            "INSERT INTO content.class_coefficient (class, short_sword, sword, axe, club, spear,
             pole, staff, bow, jamadar, health_factor, intelligence_mana_factor,
             stamina_mana_factor, defense_factor, hit_rate, evasion_rate)
             VALUES ($1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1) ON CONFLICT DO NOTHING",
        )
        .bind(class)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO content.class_start (race, nation, character_class, class, strength,
             stamina, dexterity, intelligence, charisma, stat_points, stat_status, maximum_health,
             maximum_mana, vital_status, zone_id, position_x, position_y, position_z, rotation_yaw,
             random_radius)
             VALUES ($1, $2, 0, $3, 70, 70, 60, 50, 40, 10, 'observed', 41, 21, 'observed', 7000,
             0, 0, 0, 0, 0) ON CONFLICT DO NOTHING",
        )
        .bind(i32::from(u8::from(race)))
        .bind(i32::from(u8::from(nation)))
        .bind(class)
        .execute(pool)
        .await
        .unwrap();
    }
    sqlx::query(
        "INSERT INTO content.level_exp (level, maximum_experience) VALUES (1, 1000)
         ON CONFLICT DO NOTHING",
    )
    .execute(pool)
    .await
    .unwrap();
    // `character_zone_id_fkey`; the values of the repository tests (repo_character.rs).
    sqlx::query(
        "INSERT INTO content.zone_definition (zone_id, zone_name, zone_packet_name, room_type,
         zone_type, zone_flags, tariff, minimum_level, maximum_level, general_chat_id,
         trade_chat_id, loyalty_source, loyalty_target, is_pvp_coin_drop, is_add_loyalty_monthly,
         is_trade_other_nation, is_trade_same_nation, trade_player_merchant,
         is_talk_other_nation, is_talk_same_nation, is_attack_same_nation,
         is_attack_other_nation, is_war_zone, is_friendly_npc, is_clan_update, is_blink_enabled,
         is_player_kill_zone, is_player_kill_event_zone, is_event_zone, is_block_pawn,
         maximum_users, premium_users_percent, zone_load, row_status, row_basis)
         VALUES (7000, 'z', 'z', 0, 0, 0, 0, 1, 100, 0, 0, 0, 0, false, false, false, false, 0,
         false, false, false, false, false, false, false, false, false, false, false, false, 100,
         0, 0, 'guessed', 'test') ON CONFLICT DO NOTHING",
    )
    .execute(pool)
    .await
    .unwrap();
}

#[tokio::test]
async fn second_nation_on_one_account_is_refused() {
    let db = TestDb::tx().await;
    seed_creation_rows(db.pool()).await;
    let accounts = Arc::new(PgAccountRepo::new(db.pool().clone()));
    let state = login_state(db.pool(), accounts.clone(), creation_content());
    let answer = login(&state, "Task28Nation", "pw-nation").await;
    let token = answer["token"].as_str().unwrap().to_owned();
    let account = accounts
        .find_by_login("Task28Nation")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        account.nation, None,
        "vacuum guard: no nation before the first character"
    );

    let created = post_as(
        &state,
        "/create-character",
        Some(&token),
        create_body("Task28Karus", Nation::Karus, Race::OrcWarriorMale),
    )
    .await;
    assert_eq!(
        created,
        json!({"type": "success", "message": facts::HTTP_CREATE_CHARACTER_MESSAGE})
    );
    let list = post_as(&state, "/characters", Some(&token), json!({"serverId": 1})).await;
    assert_eq!(list["nation"], 1, "{list}");
    assert_eq!(list["results"][0]["name"], "Task28Karus", "{list}");

    // The account took the nation of its first character; the other nation is refused.
    let account = accounts
        .find_by_login("Task28Nation")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(account.nation, Some(1));
    assert_eq!(
        post_as(
            &state,
            "/create-character",
            Some(&token),
            create_body("Task28Elmo", Nation::Elmorad, Race::HumanWarriorBarbar),
        )
        .await,
        json!({"type": "error", "message": facts::HTTP_REFUSAL_CHARACTER_NATION_MISMATCH})
    );
    // The name is unique in the table, case ignored (K68).
    assert_eq!(
        post_as(
            &state,
            "/create-character",
            Some(&token),
            create_body("TASK28KARUS", Nation::Karus, Race::OrcWarriorMale),
        )
        .await,
        json!({"type": "error", "message": facts::HTTP_REFUSAL_CHARACTER_NAME_TAKEN})
    );
    let names: Vec<String> =
        sqlx::query_scalar("SELECT name FROM game.character WHERE account_id = $1")
            .bind(account.id.0)
            .fetch_all(db.pool())
            .await
            .unwrap();
    assert_eq!(names, ["Task28Karus"]);
}

/// `/characters` lists each character's worn items (`itemNum`, `slotNumber`) in slot order, from
/// the equipment container of `game.inventory_slot`; an inventory item is not listed (Phase 3
/// Task 22, G-P1-30).
#[tokio::test]
async fn characters_list_shows_equipped_items() {
    const SWORD: i32 = 120_010_041;
    const HELMET: i32 = 281_005_006;
    const POTION: i32 = 389_020_000;
    let db = TestDb::tx().await;
    seed_creation_rows(db.pool()).await;
    for item in [SWORD, HELMET, POTION] {
        // Every NOT NULL column of content.item with its zero value, the key set.
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "DO $$ DECLARE c text; v text; BEGIN \
             SELECT string_agg(quote_ident(column_name), ', ' ORDER BY ordinal_position), \
                    string_agg(CASE WHEN column_name = 'item_id' THEN '{item}' \
                    WHEN data_type = 'text' THEN '''''' WHEN data_type = 'boolean' THEN 'false' \
                    ELSE '0' END, ', ' ORDER BY ordinal_position) INTO c, v \
             FROM information_schema.columns WHERE table_schema = 'content' \
             AND table_name = 'item' AND is_nullable = 'NO'; \
             EXECUTE format('INSERT INTO content.item (%s) VALUES (%s) ON CONFLICT DO NOTHING', c, v); \
             END $$"
        )))
        .execute(db.pool())
        .await
        .unwrap();
    }
    let accounts = Arc::new(PgAccountRepo::new(db.pool().clone()));
    let state = login_state(db.pool(), accounts.clone(), creation_content());
    let answer = login(&state, "Task22Items", "pw-items").await;
    let token = answer["token"].as_str().unwrap().to_owned();
    let created = post_as(
        &state,
        "/create-character",
        Some(&token),
        create_body("Task22Wearer", Nation::Karus, Race::OrcWarriorMale),
    )
    .await;
    assert_eq!(created["type"], "success", "{created}");
    let before = post_as(&state, "/characters", Some(&token), json!({"serverId": 1})).await;
    assert_eq!(before["results"][0]["items"], json!([]), "{before}");

    let character: i64 =
        sqlx::query_scalar("SELECT character_id FROM game.character WHERE name = 'Task22Wearer'")
            .fetch_one(db.pool())
            .await
            .unwrap();
    for (serial, item, container, slot) in [
        (9001_i64, SWORD, 3_i16, 6),
        (9002, HELMET, 3, 1),
        (9003, POTION, 2, 0),
    ] {
        sqlx::query(
            "INSERT INTO game.item_instance (item_serial, item_id, amount) VALUES ($1, $2, 1)",
        )
        .bind(serial)
        .bind(item)
        .execute(db.pool())
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO game.inventory_slot (item_serial, container, character_id, slot_number)
             VALUES ($1, $2, $3, $4)",
        )
        .bind(serial)
        .bind(container)
        .bind(character)
        .bind(slot)
        .execute(db.pool())
        .await
        .unwrap();
    }
    let list = post_as(&state, "/characters", Some(&token), json!({"serverId": 1})).await;
    assert_eq!(
        list["results"][0]["items"],
        json!([
            {"itemNum": HELMET, "slotNumber": 1},
            {"itemNum": SWORD, "slotNumber": 6}
        ]),
        "{list}"
    );
}

//! Character save and load across a server restart on Postgres (Task 29, spec 17 Phase 1
//! "persistence"): what the instance's persist phase committed is what a new World loads after
//! everything of the first run is gone, and the start items (K101) come back with the character.
//!
//! Needs `RO_TEST_DB_URL` (fails without it, R-TEST-2); runs in a rollback database (`TestDb::tx`,
//! K100).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]

mod common;

use glam::{IVec3, Vec3};
use rand::SeedableRng;
use rand::rngs::StdRng;
use ro_db::test_support::TestDb;
use ro_db::{
    AccountRepo, AccountRow, CharacterRepo, NewCharacter, PasswordHash, PgAccountRepo,
    PgCharacterRepo, StartGrant, StartItem,
};
use ro_game::effect::Effect;
use ro_game::instance::{
    ActorIdRange, Instance, InstanceConfig, InstanceDef, InstanceDeps, InstanceHandle, InstanceId,
    InstanceInput, PlayerJoin, WorldNotifier,
};
use ro_game::movement::SpeedCheckConfig;
use ro_game::nav::AlwaysWalkable;
use ro_game::persist::{PersistConfig, PersistHandle, spawn_writer};
use ro_game::player::Player;
use ro_game::player::tcp_out::{ServerEvents, SocialPorts};
use ro_game::unit::{ActorId, UnitRef};
use ro_game::world::{
    ChannelKey, ChannelNo, ChannelOpen, EndpointId, SessionAccount, TcpAdmission, WorldConfig,
    WorldDeps, WorldHandle, spawn_world,
};
use ro_game::zone::TcpSessionDeps;
use ro_util::credential::SessionKey;
use ro_util::{CharacterId, Clock, ManualClock, ZoneId};
use std::num::{NonZeroU32, NonZeroU64, NonZeroUsize};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;

const START_MILLIS: i64 = 1_765_000_000_000;
const DORION: ZoneId = ZoneId(common::DORION);
const QUEUE: usize = 16;
const ENDPOINT: EndpointId = EndpointId(1);
/// K91 (9): a save every 60 s (guessed, docs/phase-1/guessed-values.md).
const SAVE_INTERVAL_S: u64 = 60;
/// Upper bound of one zone login against the test database (hang guard).
const LOGIN_GUARD: Duration = Duration::from_secs(60);
const KARUS: i32 = 1;
/// `ClassRace::OrcWarriorMale`, `CharacterClass::Warrior`, `EPlayerClass::Warlord`.
const RACE: i32 = 8;
const FAMILY: i32 = 0;
const CLASS: i32 = 106;
/// The start item (item.md example: "Basic Knife (+1)"); its `content.item` row is seeded.
const KNIFE: i32 = 110_010_041;
/// `ELogTimingProcessSourceType::Inventory`.
const INVENTORY: i16 = 2;

/// The content rows the character's foreign keys need.
async fn seed(db: &TestDb) {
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
    // The start item's `content.item` row (the import is not needed): every other column is 0,
    // false or empty text.
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "DO $$ DECLARE c text; v text; BEGIN \
         SELECT string_agg(quote_ident(column_name), ', ' ORDER BY ordinal_position), \
                string_agg(CASE WHEN column_name = 'item_id' THEN '{KNIFE}' WHEN data_type = 'text' THEN '''''' \
                WHEN data_type = 'boolean' THEN 'false' ELSE '0' END, ', ' ORDER BY ordinal_position) INTO c, v \
         FROM information_schema.columns WHERE table_schema = 'content' AND table_name = 'item' AND is_nullable = 'NO'; \
         EXECUTE format('INSERT INTO content.item (%s) VALUES (%s) ON CONFLICT DO NOTHING', c, v); END $$"
    )))
    .execute(pool)
    .await
    .unwrap();
}

/// A new account with one character holding one start item in its inventory.
async fn account(db: &TestDb) -> (AccountRow, CharacterId) {
    // A well-formed Argon2id string that hashes nothing (a fixture, not a credential).
    let hash =
        PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
            .unwrap();
    let account = PgAccountRepo::new(db.pool().clone())
        .create("Restart", &hash)
        .await
        .unwrap();
    let row = common::warrior_row();
    let character = PgCharacterRepo::new(db.pool().clone())
        .create(&NewCharacter {
            account: account.id,
            name: "Restart_hero".to_owned(),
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
            position: Vec3::new(10.0, 20.0, 30.0),
            rotation_yaw: 0.0,
            appearance: row.appearance,
            start: StartGrant {
                items: vec![StartItem {
                    serial: 4_242_424_242,
                    item_id: KNIFE,
                    container: INVENTORY,
                    slot_number: 3,
                    amount: 1,
                    duration: 10,
                    item_flag: 0,
                    expiration_hours: None,
                }],
                ..StartGrant::default()
            },
            guessed_fields: vec![],
        })
        .await
        .unwrap();
    (account, character.id)
}

/// One run of the server: World, the persistence writer and the Dorion instance.
struct Run {
    world: WorldHandle,
    persist: PersistHandle,
    instance: Instance,
    tx: mpsc::Sender<InstanceInput>,
    _closed: mpsc::Sender<ro_game::instance::InstanceClosed>,
}

async fn start(db: &TestDb, clock: &Arc<ManualClock>) -> Run {
    let repo = Arc::new(PgCharacterRepo::new(db.pool().clone()));
    let spawned = spawn_world(
        WorldConfig {
            credential_ttl_ms: 60_000,
            session_ttl_s: 7_200,
            instance_capacity: 10,
            queue_capacity: NonZeroUsize::new(QUEUE).unwrap(),
        },
        WorldDeps {
            clock: clock.clone() as Arc<dyn Clock>,
            rng: Box::new(StdRng::seed_from_u64(29)),
            characters: repo.clone(),
        },
    );
    let (persist, _writer) = spawn_writer(
        repo,
        Arc::new(ro_db::PgItemRepo::new(db.pool().clone())),
        PersistConfig {
            save_interval_s: NonZeroU64::new(SAVE_INTERVAL_S).unwrap(),
            ..PersistConfig::default()
        },
        clock.clone() as Arc<dyn Clock>,
    );
    let (tx, rx) = mpsc::channel(QUEUE);
    let (notifier, _) = mpsc::channel(1);
    let id = InstanceId(1);
    let instance = Instance::new(
        id,
        InstanceDef {
            name: "Dorion 1".to_owned(),
            zone: DORION,
            channel: 1,
        },
        InstanceDeps {
            config: InstanceConfig {
                tick_hz: NonZeroU32::new(30).unwrap(),
                inbound_capacity: NonZeroUsize::new(QUEUE).unwrap(),
                player_actor_ids: ActorIdRange {
                    first: 9000,
                    last: 9999,
                },
            },
            clock: clock.clone(),
            nav: Arc::new(AlwaysWalkable),
            systems: Vec::new(),
            world: WorldNotifier::new(notifier),
            session: TcpSessionDeps {
                content: Arc::new(content()),
                social: SocialPorts {
                    chat_url: "https://chat.example.test:9443/".to_owned(),
                    auction_url: "https://auction.example.test:9444/".to_owned(),
                    clan_url: "https://clan.example.test:9096/".to_owned(),
                },
                events: ServerEvents::default(),
                speed_check: SpeedCheckConfig::K91,
                movement: ro_game::movement::MovementConfig::default(),
                wire: ro_protocol::wire_dump::WireDump::off(),
                transfers: std::sync::Arc::new(ro_game::world::NoTransfers),
                server_zone: ro_game::server_zone::ServerZone::default(),
                server: ro_game::server_number::ServerNumber::DEVELOPMENT,
            },
            persist: persist.clone(),
            save_interval: Duration::from_secs(SAVE_INTERVAL_S),
            rng: Box::new(<rand::rngs::StdRng as rand::SeedableRng>::seed_from_u64(25)),
            items: ro_game::instance::ItemDeps::new(ro_util::Gold(2_100_000_000)),
        },
        rx,
    );
    spawned
        .handle
        .open_channel(
            ChannelOpen::new(
                ChannelKey::new(DORION, ChannelNo::FIRST),
                "Dorion",
                ENDPOINT,
                InstanceHandle { id, tx: tx.clone() },
            )
            .unwrap(),
        )
        .await
        .unwrap();
    Run {
        world: spawned.handle,
        persist,
        instance,
        tx,
        _closed: spawned.instance_closed,
    }
}

async fn admit(
    run: &Run,
    account: &AccountRow,
    character: CharacterId,
) -> (TcpAdmission, SessionKey) {
    let key = run
        .world
        .open_session(SessionAccount::from(account))
        .await
        .unwrap();
    run.world.select(account.id, &key, character).await.unwrap();
    // A hang guard, not a tolerance: the login of a fresh World never waits at a barrier.
    let admission = tokio::time::timeout(
        LOGIN_GUARD,
        run.world
            .resolve_tcp_login(ENDPOINT, key.as_str(), character),
    )
    .await
    .expect("the zone login never completed")
    .unwrap();
    (admission, key)
}

/// The in-memory test content (the test database has no class factors): the warrior of `common`,
/// Dorion and the start item.
fn content() -> ro_content::Content {
    ro_content::test_support::ContentBuilder::new(ro_util::ClientBuild::new("2026-12-04").unwrap())
        .zone(common::dorion())
        .class_coefficient(common::coefficient(
            ro_content::PlayerClass::Warlord,
            0.0026,
            0.0,
            0.003,
        ))
        .item(ro_content::Item {
            item_id: ro_util::ItemId(KNIFE),
            extension_number: 0,
            name: "Basic Knife (+1)".to_owned(),
            kind: 11,
            slot: 0,
            race_code: 0,
            class_code: 0,
            required_level: 0,
            weight: 10,
            defense: 0,
            strength_bonus: 0,
            stamina_bonus: 0,
            dexterity_bonus: 0,
            intelligence_bonus: 0,
            charisma_bonus: 0,
            maximum_health_bonus: 0,
            maximum_mana_bonus: 0,
            duration: 10,
            countable: 0,
        })
        .build()
        .unwrap()
}

/// The player entity of an admission, built as the join builds it.
fn player(admission: &TcpAdmission) -> Player {
    let mut entry = common::entry(admission.authority, ActorId::new(9000).unwrap());
    entry.items = admission.items.clone();
    Player::from_row(&admission.row, entry, &content()).unwrap()
}

/// Delivers the admission to the instance as the zone endpoint does and ticks once; the client end
/// of the connection is returned to be kept open.
async fn join(
    run: &mut Run,
    clock: &Arc<ManualClock>,
    admission: TcpAdmission,
    key: SessionKey,
) -> (ro_game::unit::PlayerId, tokio::io::DuplexStream) {
    let character = admission.character;
    let (tcp_out, client) = common::connection(clock.clone()).await;
    run.tx
        .send(InstanceInput::PlayerJoin(Box::new(PlayerJoin {
            admission,
            session_key: key,
            tcp_out,
        })))
        .await
        .unwrap();
    run.instance.tick(clock.now());
    let id = run
        .instance
        .player_id(character)
        .expect("the instance took the player");
    (id, client)
}

#[tokio::test]
async fn restart_loads_the_last_committed_snapshot() {
    let db = TestDb::tx().await;
    seed(&db).await;
    let (account, character) = account(&db).await;
    let clock = Arc::new(ManualClock::new(START_MILLIS));

    // First run: the player moves, its periodic save commits, then it moves on and the server
    // goes away without a final save (a crash).
    let mut run = start(&db, &clock).await;
    let (admission, key) = admit(&run, &account, character).await;
    assert_eq!(
        admission.items.len(),
        1,
        "vacuum guard: the start item is stored"
    );
    let (id, _client) = join(&mut run, &clock, admission, key).await;
    let saved_at = Vec3::new(4321.0, -1234.0, 55.0);
    run.instance.apply(&mut vec![Effect::MoveTo {
        unit: UnitRef::Player(id),
        position: saved_at,
        yaw_deg: Some(270.0),
    }]);
    clock.advance(Duration::from_secs(SAVE_INTERVAL_S));
    run.instance.tick(clock.now());
    run.instance.apply(&mut vec![Effect::MoveTo {
        unit: UnitRef::Player(id),
        position: Vec3::new(1.0, 1.0, 1.0),
        yaw_deg: Some(0.0),
    }]);
    // The writer commits what was queued and stops; then everything of the first run is dropped.
    assert_eq!(run.persist.clone().drain().await.unwrap(), 0);
    drop(run);

    // Second run: a new World and instance load the last committed state.
    let run = start(&db, &clock).await;
    let (admission, _) = admit(&run, &account, character).await;
    assert_eq!(admission.row.position, IVec3::new(4321, -1234, 55));
    assert_eq!(admission.row.rotation_yaw, 270.0);
    assert_eq!(admission.row.zone_id, DORION.0);
    assert_eq!(admission.row.game_total_seconds, 60);
    assert_eq!(admission.row.appearance, common::warrior_row().appearance);
    assert_eq!(admission.items.len(), 1);
    assert_eq!(
        (admission.items[0].serial, admission.items[0].slot_number),
        (4_242_424_242, 3)
    );
    let back = player(&admission);
    assert_eq!(back.unit.position, saved_at);
    assert_eq!(back.inventory.len(), 1);
    assert_eq!(
        back.inventory
            .all()
            .map(|e| e.item.item.0)
            .collect::<Vec<_>>(),
        [KNIFE]
    );
    assert_eq!(back.weight.carried, 10);
}

#[tokio::test]
async fn a_stored_waiting_process_flag_is_cleared_at_load() {
    // K59 (item_instance.md section 4): flag 18 is an in-memory lock; a stored one is cleared in
    // the load transaction.
    let db = TestDb::tx().await;
    seed(&db).await;
    let (_, character) = account(&db).await;
    sqlx::query("UPDATE game.item_instance SET item_flag = $1 WHERE item_serial = 4242424242")
        .bind(ro_db::WAITING_PROCESS_ITEM_FLAG)
        .execute(db.pool())
        .await
        .unwrap();
    let repo = PgCharacterRepo::new(db.pool().clone());
    let items = repo.load_entry(character).await.unwrap().unwrap().items;
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].item_flag, 0);
    let stored: i16 = sqlx::query_scalar(
        "SELECT item_flag FROM game.item_instance WHERE item_serial = 4242424242",
    )
    .fetch_one(db.pool())
    .await
    .unwrap();
    assert_eq!(stored, 0);
}

/// A quest skill of `content.skill_quest` (the row is not seeded: its key to the skill quest is dropped).
const UNLOCKED_MAGIC: i32 = 30_162_744;

/// Plan Phase 5 Task 16: the unlocked skills are read with the entry, and when they cannot be read the entry
/// fails: never a skill open that is closed, never one closed in silence. A stored source no code writes
/// stands for the row that cannot be read; the table's check is dropped for it (DDL: a pooled database,
/// rebuilt at its next lease).
#[tokio::test]
async fn a_failed_unlock_load_refuses_the_entry() {
    let db = TestDb::pooled().await;
    seed(&db).await;
    let (account, character) = account(&db).await;
    sqlx::query(
        "ALTER TABLE game.character_skill_quest \
         DROP CONSTRAINT character_skill_quest_unlock_source_check, \
         DROP CONSTRAINT character_skill_quest_magic_id_fkey",
    )
    .execute(db.pool())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO game.character_skill_quest (character_id, magic_id, unlock_source) \
         VALUES ($1, $2, 1)",
    )
    .bind(character.0)
    .bind(UNLOCKED_MAGIC)
    .execute(db.pool())
    .await
    .unwrap();
    let repo = PgCharacterRepo::new(db.pool().clone());
    let entry = repo.load_entry(character).await.unwrap().unwrap();
    assert_eq!(
        entry.unlocked_skills,
        [ro_db::SkillUnlock {
            magic: UNLOCKED_MAGIC,
            source: ro_db::SkillUnlockSource::PrimaryCost,
        }],
        "vacuum guard: a readable row is read"
    );
    sqlx::query("UPDATE game.character_skill_quest SET unlock_source = 9 WHERE character_id = $1")
        .bind(character.0)
        .execute(db.pool())
        .await
        .unwrap();

    let clock = Arc::new(ManualClock::new(START_MILLIS));
    let run = start(&db, &clock).await;
    let key = run
        .world
        .open_session(SessionAccount::from(&account))
        .await
        .unwrap();
    run.world.select(account.id, &key, character).await.unwrap();
    let login = tokio::time::timeout(
        LOGIN_GUARD,
        run.world
            .resolve_tcp_login(ENDPOINT, key.as_str(), character),
    )
    .await
    .expect("the zone login never completed");
    match login {
        Err(ro_game::world::WorldError::Db(ro_db::DbError::StoredValue(column))) => {
            assert_eq!(column, "unlock_source");
        }
        Err(other) => panic!("refused for another reason: {other}"),
        Ok(_) => panic!("entered with an unlock that cannot be read"),
    }
}

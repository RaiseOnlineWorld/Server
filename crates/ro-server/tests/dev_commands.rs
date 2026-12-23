//! The development correction command (plan Phase 2 Task 37): `dev_send_position` exists only in
//! a development server with a loopback admin API, refuses in production at call time too, parses
//! and refuses unknown or not-offered candidates, reaches the character's instance through World,
//! and writes one `admin:` audit line per call. The entity's messages and the instance side are in
//! `crates/ro-game/tests/correction.rs`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use glam::Vec3;
use rand::SeedableRng;
use rand::rngs::StdRng;
use ro_admin::{CommandHandler, CommandRegistry};
use ro_db::{
    AccountRepo, AccountRow, Appearance, CharacterRepo, MORPH_ARRAY_LEN, MemAccountRepo,
    MemCharacterRepo, NewCharacter, PasswordHash,
};
use ro_game::instance::{DevSendOutcome, InstanceHandle, InstanceId, InstanceInput};
use ro_game::player::correction::CorrectionCandidate;
use ro_game::world::{
    ChannelKey, ChannelNo, ChannelOpen, EndpointId, SessionAccount, WorldConfig, WorldDeps,
    WorldHandle, spawn_world,
};
use ro_server::config::Mode;
use ro_server::dev_commands::{
    DEV_SEND_POSITION, MAX_COORDINATE_CM, dev_send_position, parse_dev_send_position,
    register_dev_commands,
};
use ro_util::{CharacterId, Clock, ManualClock, ZoneId};
use serde_json::json;
use std::net::SocketAddr;
use std::num::NonZeroUsize;
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;

const DORION: ZoneId = ZoneId(7000);
const ENDPOINT: EndpointId = EndpointId(1);
const LOOPBACK: &str = "127.0.0.1:9130";

fn args(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_owned).collect()
}

/// A World with in-memory repositories.
struct Fixture {
    world: WorldHandle,
    accounts: Arc<MemAccountRepo>,
    characters: Arc<MemCharacterRepo>,
}

fn fixture() -> Fixture {
    let clock = Arc::new(ManualClock::new(1_765_000_000_000));
    let accounts = Arc::new(MemAccountRepo::new(clock.clone()));
    let characters = Arc::new(MemCharacterRepo::new(accounts.clone(), clock.clone()));
    let spawned = spawn_world(
        WorldConfig {
            credential_ttl_ms: 60_000,
            session_ttl_s: 7_200,
            instance_capacity: 10,
            queue_capacity: NonZeroUsize::new(16).unwrap(),
        },
        WorldDeps {
            clock: clock as Arc<dyn Clock>,
            rng: Box::new(StdRng::seed_from_u64(37)),
            characters: characters.clone(),
        },
    );
    Fixture {
        world: spawned.handle,
        accounts,
        characters,
    }
}

impl Fixture {
    async fn account_with_character(&self, login: &str) -> (AccountRow, CharacterId) {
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
        (account, character)
    }
}

/// Runs `handler` with `text` while capturing the log lines.
async fn call(handler: &CommandHandler, text: &str) -> (Result<serde_json::Value, String>, String) {
    #[derive(Clone, Default)]
    struct Lines(Arc<Mutex<Vec<u8>>>);
    impl std::io::Write for Lines {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let lines = Lines::default();
    let writer = lines.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(move || writer.clone())
        .with_ansi(false)
        .finish();
    let guard = tracing::subscriber::set_default(subscriber);
    let outcome = handler(args(text)).await;
    drop(guard);
    let text = String::from_utf8(lines.0.lock().unwrap().clone()).unwrap();
    (outcome, text)
}

/// The audit lines of a capture.
fn audit_lines(log: &str) -> Vec<&str> {
    log.lines()
        .filter(|l| l.contains("admin:") || l.contains(" admin "))
        .filter(|l| l.contains(DEV_SEND_POSITION))
        .collect()
}

#[tokio::test]
async fn dev_send_position_is_refused_in_production() {
    let f = fixture();
    // Production never registers it: the name is still free.
    let mut registry = CommandRegistry::new();
    assert!(
        !register_dev_commands(
            &mut registry,
            &f.world,
            Mode::Production,
            LOOPBACK.parse().unwrap()
        )
        .unwrap()
    );
    assert!(
        registry
            .register(
                DEV_SEND_POSITION,
                dev_send_position(f.world.clone(), Mode::Development)
            )
            .is_ok(),
        "the production registry had no dev_send_position"
    );
    // And the handler refuses at call time in production, with one audit line.
    let handler = dev_send_position(f.world.clone(), Mode::Production);
    let (outcome, log) = call(&handler, "1 transform_0x05 0 0 0 3").await;
    let error = outcome.unwrap_err();
    assert!(error.contains("production"), "{error}");
    assert_eq!(audit_lines(&log).len(), 1, "{log}");
}

#[test]
fn unknown_candidate_is_refused() {
    let unknown = parse_dev_send_position(&args("7 warp 0 0 0 1")).unwrap_err();
    assert!(unknown.contains("unknown candidate"), "{unknown}");
    for name in [
        "facing_0x02_01",
        "client_adjust_position",
        "multicast_reset_location",
        "client_set_location",
    ] {
        let refused = parse_dev_send_position(&args(&format!("7 {name} 0 0 0 1"))).unwrap_err();
        assert!(refused.contains("is not offered"), "{name}: {refused}");
    }
    for malformed in [
        "",
        "7 transform_0x05 0 0 0",
        "7 transform_0x05 0 0 0 1 extra",
        "seven transform_0x05 0 0 0 1",
        "7 transform_0x05 x 0 0 1",
        "7 transform_0x05 NaN 0 0 1",
        "7 transform_0x05 0 inf 0 1",
        "7 transform_0x05 0 0 0 256",
        "7 transform_0x05 0 0 0 -1",
    ] {
        assert!(
            parse_dev_send_position(&args(malformed)).is_err(),
            "{malformed}"
        );
    }
    let ok = parse_dev_send_position(&args("7 transform_0x05 -104668.7 -3132.2 -197.8 3")).unwrap();
    assert_eq!(ok.character, CharacterId(7));
    assert_eq!(ok.candidate, CorrectionCandidate::Transform0x05);
    assert_eq!(ok.target, Vec3::new(-104_668.7, -3132.2, -197.8));
    assert_eq!(ok.selector, 3);
}

#[test]
fn huge_coordinates_are_refused() {
    // Review I-1: finite is not enough; a typo must not strand the character far outside every map.
    for huge in ["3e38", "1048577", "-1048577", "1e7"] {
        for at in [
            format!("7 transform_0x05 {huge} 0 0 1"),
            format!("7 transform_0x05 0 {huge} 0 1"),
            format!("7 transform_0x05 0 0 {huge} 1"),
        ] {
            let refused = parse_dev_send_position(&args(&at)).unwrap_err();
            assert!(refused.contains("within"), "{at}: {refused}");
        }
    }
    // The bound itself is accepted; the farthest world-map point (868 909 cm) is well inside it.
    let edge =
        parse_dev_send_position(&args("7 transform_0x05 1048576 -1048576 868909 1")).unwrap();
    assert_eq!(
        edge.target,
        Vec3::new(MAX_COORDINATE_CM, -MAX_COORDINATE_CM, 868_909.0)
    );
}

/// The registration predicate. The admin listener's own loopback and allow-list enforcement is
/// `ro-admin`'s (`crates/ro-admin/src/guard.rs`, tests `loopback_binds_need_nothing`,
/// `mapped_non_loopback_bind_counts_as_public` and the request-guard tests).
#[tokio::test]
async fn admin_only_on_loopback() {
    let f = fixture();
    for bind in ["0.0.0.0:9130", "192.168.1.103:9130", "[::]:9130"] {
        let mut registry = CommandRegistry::new();
        let bind: SocketAddr = bind.parse().unwrap();
        assert!(
            !register_dev_commands(&mut registry, &f.world, Mode::Development, bind).unwrap(),
            "{bind}"
        );
    }
    for bind in [LOOPBACK, "[::1]:9130", "[::ffff:127.0.0.1]:9130"] {
        let mut registry = CommandRegistry::new();
        let bind: SocketAddr = bind.parse().unwrap();
        assert!(
            register_dev_commands(&mut registry, &f.world, Mode::Development, bind).unwrap(),
            "{bind}"
        );
        // Registered: the name is taken.
        assert!(
            registry
                .register(
                    DEV_SEND_POSITION,
                    dev_send_position(f.world.clone(), Mode::Development)
                )
                .is_err()
        );
    }
}

#[tokio::test]
async fn the_command_reaches_the_characters_instance_and_answers_with_its_actor() {
    let f = fixture();
    let (tx, mut rx) = mpsc::channel(16);
    f.world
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
    let (account, character) = f.account_with_character("Ali").await;
    let key = f
        .world
        .open_session(SessionAccount::from(&account))
        .await
        .unwrap();
    f.world.select(account.id, &key, character).await.unwrap();
    let _player = f
        .world
        .resolve_tcp_login(ENDPOINT, key.as_str(), character)
        .await
        .unwrap()
        .hand_over();

    // The instance side: answers with the player's actor id.
    let instance = tokio::spawn(async move {
        let Some(InstanceInput::DevSendPosition(dev)) = rx.recv().await else {
            panic!("the instance got no DevSendPosition");
        };
        assert_eq!(dev.candidate, CorrectionCandidate::Transform0x05);
        assert_eq!(dev.selector, 1);
        assert_eq!(dev.target, Vec3::new(10.0, 20.0, 30.0));
        let character = dev.character;
        dev.reply
            .send(DevSendOutcome::Sent { actor_id: 4242 })
            .unwrap();
        // The second call: a player without a zone TCP connection.
        let Some(InstanceInput::DevSendPosition(dev)) = rx.recv().await else {
            panic!("the instance got no second DevSendPosition");
        };
        dev.reply.send(DevSendOutcome::NoConnection).unwrap();
        character
    });
    let handler = dev_send_position(f.world.clone(), Mode::Development);
    let (outcome, log) = call(
        &handler,
        &format!("{} transform_0x05 10 20 30 1", character.0),
    )
    .await;
    assert_eq!(
        outcome.unwrap(),
        json!({
            "sent": "transform_0x05",
            "character_id": character.0,
            "actor_id": 4242,
            "selector": 1,
            "target": [10.0, 20.0, 30.0],
            "server_position_set": true,
        })
    );
    assert_eq!(audit_lines(&log).len(), 1, "{log}");

    // Review I-2: a player without a connection is refused, not reported as sent.
    let (outcome, log) = call(
        &handler,
        &format!("{} transform_0x05 10 20 30 1", character.0),
    )
    .await;
    let refused = outcome.unwrap_err();
    assert!(refused.contains("no zone TCP connection"), "{refused}");
    assert_eq!(audit_lines(&log).len(), 1, "{log}");
    assert_eq!(instance.await.unwrap(), character);

    // A character that is not in the game is refused, with its audit line.
    let (outcome, log) = call(&handler, "999999 transform_0x05 10 20 30 1").await;
    assert!(outcome.unwrap_err().contains("not in the game"));
    assert_eq!(audit_lines(&log).len(), 1, "{log}");
}

//! World (Task 21): login sessions, single-use zone credentials, the single active session with its
//! handover barrier, and the instance registry with fill-first channel choice.
//!
//! No database: the repositories are the in-memory ones of `ro-db`. Instances are fake handles whose
//! inbound queue the test reads, so the test sees exactly what World sends an instance; where the
//! test plays the instance that took a player it calls `TcpAdmission::hand_over` and reports the
//! leave itself. Time of the credentials and sessions comes from a `ManualClock` (R-ARCH-8); the
//! tests that check "has not completed" run on paused tokio time, where a timeout only elapses once
//! every task is idle.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use glam::Vec3;
use rand::SeedableRng;
use rand::rngs::StdRng;
use ro_db::{
    AccountRepo, AccountRow, Appearance, CharacterRepo, CharacterSnapshot, MORPH_ARRAY_LEN,
    MemAccountRepo, MemCharacterRepo, NewCharacter, PasswordHash,
};
use ro_game::instance::{InstanceClosed, InstanceHandle, InstanceId, InstanceInput, LeaveReason};
use ro_game::world::{
    ChannelKey, ChannelNo, ChannelOpen, CredentialKind, EndpointId, HandedOver, InstanceView,
    PANIC_WINDOW, PeerCharacter, Presence, PresenceUpdate, SaveCommitted, SessionAccount,
    SessionCharacter, SessionView, TcpAdmission, WorldConfig, WorldDeps, WorldError, WorldHandle,
    spawn_world,
};
use ro_util::credential::SessionKey;
use ro_util::{AccountId, CharacterId, Clock, ManualClock, ZoneId};
use std::io;
use std::net::{IpAddr, Ipv4Addr};
use std::num::NonZeroUsize;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

#[path = "world/held_session.rs"]
mod held_session;
#[path = "world/kick.rs"]
mod kick;
#[path = "world/one_character.rs"]
mod one_character;
#[path = "world/placement.rs"]
mod placement;
#[path = "world/punished.rs"]
mod punished;
#[path = "world/social.rs"]
mod social;

/// K91 (5): credentials live 60 s and the reserved slot is freed after 60 s (guessed,
/// docs/phase-1/guessed-values.md).
const TTL_MS: u64 = 60_000;
/// Login session lifetime: the official JWT's `exp - iat` (guessed for the session key).
const SESSION_TTL_S: u64 = 7_200;
const START_MILLIS: i64 = 1_765_000_000_000;
const DORION: ZoneId = ZoneId(7000);
/// A zone the test World hosts no instance of.
const OTHER_ZONE: ZoneId = ZoneId(7001);
const ENDPOINT: EndpointId = EndpointId(1);
const QUEUE: usize = 16;
/// Paused time: elapses only when World and every load task are idle, i.e. the login is parked.
const PARKED: Duration = Duration::from_secs(5);

struct Fixture {
    world: WorldHandle,
    notifier_tx: mpsc::Sender<InstanceClosed>,
    clock: Arc<ManualClock>,
    accounts: Arc<MemAccountRepo>,
    characters: Arc<MemCharacterRepo>,
}

fn fixture(instance_capacity: u32) -> Fixture {
    let clock = Arc::new(ManualClock::new(START_MILLIS));
    let accounts = Arc::new(MemAccountRepo::new(clock.clone()));
    let characters = Arc::new(MemCharacterRepo::new(accounts.clone(), clock.clone()));
    let config = WorldConfig {
        credential_ttl_ms: TTL_MS,
        session_ttl_s: SESSION_TTL_S,
        instance_capacity,
        queue_capacity: NonZeroUsize::new(QUEUE).unwrap(),
    };
    let spawned = spawn_world(
        config,
        WorldDeps {
            clock: clock.clone() as Arc<dyn Clock>,
            rng: Box::new(StdRng::seed_from_u64(21)),
            characters: characters.clone(),
        },
    );
    Fixture {
        world: spawned.handle,
        notifier_tx: spawned.instance_closed,
        clock,
        accounts,
        characters,
    }
}

fn hash() -> PasswordHash {
    PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
        .unwrap()
}

fn appearance() -> Appearance {
    Appearance {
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
    }
}

impl Fixture {
    /// A character of `account` saved in `zone`.
    async fn character(&self, account: AccountId, name: &str, zone: ZoneId) -> CharacterId {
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
                stat_points: 0,
                skill_points: [0; 11],
                zone_id: zone.0,
                position: Vec3::new(100.0, -200.0, 300.0),
                rotation_yaw: 90.0,
                appearance: appearance(),
                start: ro_db::StartGrant::default(),
                guessed_fields: vec![],
            })
            .await
            .unwrap()
            .id
    }

    /// An account with one character saved in `zone`.
    async fn account_with_character(&self, login: &str, zone: ZoneId) -> (AccountRow, CharacterId) {
        let account = self.accounts.create(login, &hash()).await.unwrap();
        let character = self
            .character(account.id, &format!("{login}_hero"), zone)
            .await;
        (account, character)
    }

    /// Registers a fake instance of Dorion; returns its inbound receiver.
    async fn instance(&self, id: u32) -> mpsc::Receiver<InstanceInput> {
        let (tx, rx) = mpsc::channel(QUEUE);
        self.world
            .open_channel(
                ChannelOpen::new(
                    ChannelKey::new(DORION, ChannelNo::new(u16::try_from(id).unwrap()).unwrap()),
                    "Dorion",
                    ENDPOINT,
                    InstanceHandle {
                        id: InstanceId(id),
                        tx,
                    },
                )
                .unwrap(),
            )
            .await
            .unwrap();
        rx
    }

    async fn session(&self, account: &AccountRow) -> SessionKey {
        self.world
            .open_session(SessionAccount::from(account))
            .await
            .unwrap()
    }

    /// Selects and logs in over TCP; the test then plays the instance that took the player.
    async fn enter(
        &self,
        account: &AccountRow,
        key: &SessionKey,
        character: CharacterId,
    ) -> HandedOver {
        self.world.select(account.id, key, character).await.unwrap();
        self.world
            .resolve_tcp_login(ENDPOINT, key.as_str(), character)
            .await
            .unwrap()
            .hand_over()
    }

    /// Starts a zone TCP login in its own task.
    fn login_task(
        &self,
        key: &SessionKey,
        character: CharacterId,
    ) -> JoinHandle<Result<TcpAdmission, WorldError>> {
        let world = self.world.clone();
        let key = key.as_str().to_owned();
        tokio::spawn(async move { world.resolve_tcp_login(ENDPOINT, &key, character).await })
    }

    fn advance_ms(&self, ms: u64) {
        self.clock.advance(Duration::from_millis(ms));
    }
}

fn rejected(result: Result<impl std::fmt::Debug, WorldError>, kind: CredentialKind) {
    match result {
        Err(WorldError::CredentialRejected { kind: k }) => assert_eq!(k, kind),
        other => panic!("expected a rejected {kind:?}, got {other:?}"),
    }
}

fn expect_replaced_leave(input: InstanceInput, character: CharacterId) {
    match input {
        InstanceInput::PlayerLeave {
            character: c,
            reason,
            ..
        } => {
            assert_eq!(c, character);
            assert_eq!(reason, LeaveReason::Replaced);
        }
        other => panic!("expected PlayerLeave, got {other:?}"),
    }
}

/// Saves the character with `experience` (the marker of the save), as the old instance's final
/// save would.
async fn final_save(f: &Fixture, character: CharacterId, experience: i64) {
    let saved = f.characters.load(character).await.unwrap().unwrap();
    f.characters
        .save_snapshot(&CharacterSnapshot {
            id: saved.id,
            zone_id: saved.zone_id,
            channel: None,
            position: saved.position.as_vec3(),
            rotation_yaw: saved.rotation_yaw,
            level: saved.level,
            experience,
            writes_level_and_experience: true,
            health: saved.health,
            mana: saved.mana,
            appearance: saved.appearance.clone(),
            game_total_seconds: saved.game_total_seconds,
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
}

#[tokio::test]
async fn credential_is_single_use_and_expires() {
    let f = fixture(10);
    let _dorion = f.instance(1).await;
    let (account, character) = f.account_with_character("Ali", DORION).await;
    let key = f.session(&account).await;

    // Session key as the zone TCP credential: one use per selection.
    let selection = f.world.select(account.id, &key, character).await.unwrap();
    assert_eq!(selection.instance, InstanceId(1));
    let first = f
        .world
        .resolve_tcp_login(ENDPOINT, key.as_str(), character)
        .await
        .unwrap()
        .hand_over();
    rejected(
        f.world
            .resolve_tcp_login(ENDPOINT, key.as_str(), character)
            .await,
        CredentialKind::SessionKey,
    );

    // GuidHash: one use.
    let udp = f
        .world
        .resolve_udp_login(ENDPOINT, first.guid_hash.as_str())
        .await
        .unwrap();
    assert_eq!(udp.character, character);
    assert_eq!(udp.admission, first.admission);
    rejected(
        f.world
            .resolve_udp_login(ENDPOINT, first.guid_hash.as_str())
            .await,
        CredentialKind::GuidHash,
    );

    // The player leaves, then a new selection: one millisecond before the end of its lifetime it
    // is still accepted...
    f.world
        .player_left(character, first.admission, SaveCommitted::Saved)
        .unwrap();
    f.world.select(account.id, &key, character).await.unwrap();
    f.advance_ms(TTL_MS - 1);
    let second = f
        .world
        .resolve_tcp_login(ENDPOINT, key.as_str(), character)
        .await
        .unwrap()
        .hand_over();
    assert_ne!(second.admission, first.admission);

    // ...and at the end of its lifetime it is not. Same for the GuidHash.
    f.advance_ms(TTL_MS);
    rejected(
        f.world
            .resolve_udp_login(ENDPOINT, second.guid_hash.as_str())
            .await,
        CredentialKind::GuidHash,
    );
    f.world
        .player_left(character, second.admission, SaveCommitted::Saved)
        .unwrap();
    f.world.select(account.id, &key, character).await.unwrap();
    f.advance_ms(TTL_MS);
    rejected(
        f.world
            .resolve_tcp_login(ENDPOINT, key.as_str(), character)
            .await,
        CredentialKind::SessionKey,
    );
}

#[tokio::test]
async fn login_session_expires_after_its_lifetime() {
    let f = fixture(10);
    let _dorion = f.instance(1).await;
    let (account, character) = f.account_with_character("Ali", DORION).await;
    let key = f.session(&account).await;

    let session_ms = SESSION_TTL_S * 1000;
    f.advance_ms(session_ms - 1);
    f.world.select(account.id, &key, character).await.unwrap();
    f.advance_ms(1);
    // The session has ended: no new selection, and its last ticket died with it.
    rejected(
        f.world.select(account.id, &key, character).await,
        CredentialKind::SessionKey,
    );
    rejected(
        f.world
            .resolve_tcp_login(ENDPOINT, key.as_str(), character)
            .await,
        CredentialKind::SessionKey,
    );
    // A new login works.
    let key = f.session(&account).await;
    f.enter(&account, &key, character).await;
}

#[tokio::test]
async fn credentials_have_the_official_formats() {
    let f = fixture(10);
    let _dorion = f.instance(1).await;
    let (account, character) = f.account_with_character("Ali", DORION).await;
    let key = f.session(&account).await;
    // Session key: 20 lowercase hexadecimal characters, like the official `/login` reply.
    assert_eq!(key.as_str().len(), 20);
    assert!(
        key.as_str()
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    );

    let admission = f.enter(&account, &key, character).await;
    // GuidHash: FGuid unique-object form "%08X-%08X-%08X-%08X" (udp.token.format).
    let groups: Vec<&str> = admission.guid_hash.as_str().split('-').collect();
    assert_eq!(admission.guid_hash.as_str().len(), 35);
    assert_eq!(groups.len(), 4);
    for group in groups {
        assert_eq!(group.len(), 8);
        assert!(
            group
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(&b))
        );
    }
    // The admission carries what the zone login checks and the player needs (K94 P4, P6).
    assert_eq!(admission.account, account.id);
    assert_eq!(admission.account_name, account.login_name);
    assert_eq!(admission.authority, account.authority);
    assert_eq!(admission.row.id, character);
    assert_eq!(admission.instance.id, InstanceId(1));
}

#[tokio::test(start_paused = true)]
async fn second_login_drops_first_session_and_waits_for_final_save() {
    let f = fixture(10);
    let mut dorion = f.instance(1).await;
    let (account, character) = f.account_with_character("Ali", DORION).await;

    // First login: in game.
    let first = f.session(&account).await;
    let old = f.enter(&account, &first, character).await;
    assert!(
        dorion.try_recv().is_err(),
        "nothing sent to the instance yet"
    );

    // Second login of the same account: the first session key is dead...
    let second = f.session(&account).await;
    assert_ne!(first, second);
    rejected(
        f.world.select(account.id, &first, character).await,
        CredentialKind::SessionKey,
    );
    // ...and selecting drops the player of the first session from its instance.
    f.world
        .select(account.id, &second, character)
        .await
        .unwrap();
    expect_replaced_leave(dorion.recv().await.unwrap(), character);

    // The new zone login waits for the old instance's final save, and drops the old player
    // again: once per replacing attempt (the instance ignores a leave it has already handled).
    let mut login = f.login_task(&second, character);
    assert!(
        tokio::time::timeout(PARKED, &mut login).await.is_err(),
        "the admission completed before the old instance's final save"
    );
    expect_replaced_leave(dorion.try_recv().unwrap(), character);
    assert!(dorion.try_recv().is_err(), "one leave per attempt");

    // The old instance's final save commits a value the new admission must see.
    final_save(&f, character, 1234).await;
    f.world
        .player_left(character, old.admission, SaveCommitted::Saved)
        .unwrap();

    let admission = login.await.unwrap().unwrap();
    assert_eq!(admission.character, character);
    assert_ne!(admission.admission, old.admission);
    assert_eq!(
        admission.row.experience, 1234,
        "the row is loaded after the final save, not before"
    );
}

#[tokio::test(start_paused = true)]
async fn a_failed_final_save_opens_the_barrier_on_the_last_committed_row() {
    // Controller ruling on Task 16 I-3: a final save that could not be committed (refused for good,
    // drain deadline, writer gone) opens the barrier with an `error` line and a metric; the next
    // admission loads the last committed state instead of waiting until a restart.
    let captured = Captured::default();
    let writer = captured.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let _logs = tracing::subscriber::set_default(subscriber);
    let recorder = metrics_exporter_prometheus::PrometheusBuilder::new().build_recorder();
    let metrics = recorder.handle();
    let _metrics = metrics::set_default_local_recorder(&recorder);

    let f = fixture(10);
    let mut dorion = f.instance(1).await;
    let (account, character) = f.account_with_character("Ali", DORION).await;
    let first = f.session(&account).await;
    let old = f.enter(&account, &first, character).await;
    final_save(&f, character, 55).await;
    let second = f.session(&account).await;
    f.world
        .select(account.id, &second, character)
        .await
        .unwrap();
    expect_replaced_leave(dorion.recv().await.unwrap(), character);
    let mut login = f.login_task(&second, character);
    assert!(
        tokio::time::timeout(PARKED, &mut login).await.is_err(),
        "the admission waits for the old player's leave"
    );

    f.world
        .player_left(character, old.admission, SaveCommitted::Failed)
        .unwrap();
    let admission = login.await.unwrap().unwrap();
    assert_eq!(admission.row.experience, 55, "the last committed state");

    let logs = captured.text();
    let failed: Vec<&str> = logs
        .lines()
        .filter(|l| l.contains("ERROR") && l.contains("without a committed final save"))
        .collect();
    assert_eq!(failed.len(), 1, "{logs}");
    assert!(
        failed[0].contains(&format!("character_id={}", character.0)),
        "{logs}"
    );
    let rendered = metrics.render();
    assert!(
        rendered
            .lines()
            .any(|l| l == "ro_world_failed_final_saves_total 1"),
        "{rendered}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_stale_leave_report_leaves_the_newer_admission_in_place() {
    let f = fixture(10);
    let mut dorion = f.instance(1).await;
    let (account, character) = f.account_with_character("Ali", DORION).await;
    let first = f.session(&account).await;
    let old = f.enter(&account, &first, character).await;

    // Replace, release, admit the new one.
    let second = f.session(&account).await;
    f.world
        .select(account.id, &second, character)
        .await
        .unwrap();
    let login = f.login_task(&second, character);
    f.world
        .player_left(character, old.admission, SaveCommitted::Saved)
        .unwrap();
    let new = login.await.unwrap().unwrap().hand_over();
    while dorion.try_recv().is_ok() {}

    // A late duplicate report of the old admission changes nothing...
    f.world
        .player_left(character, old.admission, SaveCommitted::Saved)
        .unwrap();
    let udp = f
        .world
        .resolve_udp_login(ENDPOINT, new.guid_hash.as_str())
        .await
        .unwrap();
    assert_eq!(udp.admission, new.admission);
    // ...so a third login still has to wait for the new admission's leave.
    let third = f.session(&account).await;
    f.world.select(account.id, &third, character).await.unwrap();
    let mut login = f.login_task(&third, character);
    assert!(tokio::time::timeout(PARKED, &mut login).await.is_err());
    f.world
        .player_left(character, new.admission, SaveCommitted::Saved)
        .unwrap();
    login.await.unwrap().unwrap();
}

#[tokio::test(start_paused = true)]
async fn an_admission_dropped_before_the_join_reports_not_loaded() {
    let f = fixture(10);
    let _dorion = f.instance(1).await;
    let (account, character) = f.account_with_character("Ali", DORION).await;
    let first = f.session(&account).await;
    f.world.select(account.id, &first, character).await.unwrap();
    // The endpoint refuses the login (e.g. identity mismatch) and drops the admission without
    // handing it to the instance.
    let dropped = f
        .world
        .resolve_tcp_login(ENDPOINT, first.as_str(), character)
        .await
        .unwrap();
    let guid_hash = dropped.guid_hash.as_str().to_owned();
    drop(dropped);

    // The admission ended: its GuidHash is dead and the next login does not wait for a save.
    rejected(
        f.world.resolve_udp_login(ENDPOINT, &guid_hash).await,
        CredentialKind::GuidHash,
    );
    let second = f.session(&account).await;
    f.world
        .select(account.id, &second, character)
        .await
        .unwrap();
    let mut login = f.login_task(&second, character);
    assert!(
        tokio::time::timeout(PARKED, &mut login).await.is_ok(),
        "the barrier stayed closed after the dropped admission"
    );
}

#[tokio::test(start_paused = true)]
async fn a_handed_over_admission_leaves_the_leave_report_to_the_instance() {
    let f = fixture(10);
    let _dorion = f.instance(1).await;
    let (account, character) = f.account_with_character("Ali", DORION).await;
    let first = f.session(&account).await;
    // The instance took the player and keeps only its leave reporter: the other parts are dropped
    // and no report comes from them.
    let HandedOver { leave, .. } = f.enter(&account, &first, character).await;

    let second = f.session(&account).await;
    f.world
        .select(account.id, &second, character)
        .await
        .unwrap();
    let mut login = f.login_task(&second, character);
    assert!(
        tokio::time::timeout(PARKED, &mut login).await.is_err(),
        "the handed-over admission still reported its leave"
    );
    // Only the instance's report opens the barrier.
    leave.report(SaveCommitted::Saved);
    login.await.unwrap().unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_leave_reporter_dropped_without_a_report_reports_a_failed_final_save() {
    // Task 32 review I1: a player the instance lost (bug, or the task ended with it inside) still
    // ends its admission, so the account is not locked out until a restart.
    let f = fixture(10);
    let _dorion = f.instance(1).await;
    let (account, character) = f.account_with_character("Ali", DORION).await;
    let first = f.session(&account).await;
    let HandedOver { leave, .. } = f.enter(&account, &first, character).await;

    let second = f.session(&account).await;
    f.world
        .select(account.id, &second, character)
        .await
        .unwrap();
    let mut login = f.login_task(&second, character);
    assert!(
        tokio::time::timeout(PARKED, &mut login).await.is_err(),
        "the barrier holds while the reporter lives"
    );
    drop(leave);
    login.await.unwrap().unwrap();
}

#[tokio::test(start_paused = true)]
async fn an_abandoned_zone_login_gives_its_seat_back() {
    let f = fixture(2);
    let _dorion = f.instance(1).await;
    let (ali, ali_char) = f.account_with_character("Ali", DORION).await;
    let (kaan, kaan_char) = f.account_with_character("Kaan", DORION).await;
    let first = f.session(&ali).await;
    let _old = f.enter(&ali, &first, ali_char).await;

    // Ali logs in again and the zone login waits for the old player's save: Ali holds two seats.
    let second = f.session(&ali).await;
    f.world.select(ali.id, &second, ali_char).await.unwrap();
    let mut login = f.login_task(&second, ali_char);
    assert!(tokio::time::timeout(PARKED, &mut login).await.is_err());
    let kaan_key = f.session(&kaan).await;
    assert!(matches!(
        f.world.select(kaan.id, &kaan_key, kaan_char).await,
        Err(WorldError::ChannelsFull { .. })
    ));

    // The waiting zone login goes away: its seat is free for others.
    login.abort();
    assert!(login.await.unwrap_err().is_cancelled());
    let sel = f.world.select(kaan.id, &kaan_key, kaan_char).await.unwrap();
    assert_eq!(sel.instance, InstanceId(1));
}

#[tokio::test]
async fn unknown_guid_hash_is_rejected() {
    let f = fixture(10);
    let _dorion = f.instance(1).await;
    rejected(
        f.world
            .resolve_udp_login(ENDPOINT, "0A1B2C3D-4E5F6071-8293A4B5-C6D7E8F9")
            .await,
        CredentialKind::GuidHash,
    );
    rejected(
        f.world.resolve_udp_login(ENDPOINT, "").await,
        CredentialKind::GuidHash,
    );
    // An unknown session key is rejected the same way at the zone TCP login.
    let (_, character) = f.account_with_character("Ali", DORION).await;
    rejected(
        f.world
            .resolve_tcp_login(ENDPOINT, "00112233445566778899", character)
            .await,
        CredentialKind::SessionKey,
    );
}

#[tokio::test]
async fn tcp_and_udp_of_one_session_land_on_the_same_instance() {
    // One seat per channel: the second account is routed to Dorion 2 (fill first, K34).
    let f = fixture(1);
    let _dorion1 = f.instance(1).await;
    let _dorion2 = f.instance(2).await;
    let (ali, ali_char) = f.account_with_character("Ali", DORION).await;
    let (kaan, kaan_char) = f.account_with_character("Kaan", DORION).await;

    let ali_key = f.session(&ali).await;
    let kaan_key = f.session(&kaan).await;
    let ali_sel = f.world.select(ali.id, &ali_key, ali_char).await.unwrap();
    let kaan_sel = f.world.select(kaan.id, &kaan_key, kaan_char).await.unwrap();
    assert_eq!(ali_sel.instance, InstanceId(1));
    assert_eq!(kaan_sel.instance, InstanceId(2));
    assert_eq!(kaan_sel.zone_endpoint, ENDPOINT);

    let tcp = f
        .world
        .resolve_tcp_login(ENDPOINT, kaan_key.as_str(), kaan_char)
        .await
        .unwrap();
    let udp = f
        .world
        .resolve_udp_login(ENDPOINT, tcp.guid_hash.as_str())
        .await
        .unwrap();
    assert_eq!(tcp.instance.id, kaan_sel.instance);
    assert_eq!(udp.instance.id, tcp.instance.id);
    assert_eq!(udp.account, kaan.id);
    assert_eq!(udp.character, kaan_char);
}

#[tokio::test]
async fn reserved_slot_is_freed_when_the_client_never_connects() {
    let f = fixture(1);
    let _dorion = f.instance(1).await;
    let (ali, ali_char) = f.account_with_character("Ali", DORION).await;
    let (kaan, kaan_char) = f.account_with_character("Kaan", DORION).await;
    let ali_key = f.session(&ali).await;
    let kaan_key = f.session(&kaan).await;

    // Ali's selection reserves the only seat.
    f.world.select(ali.id, &ali_key, ali_char).await.unwrap();
    match f.world.select(kaan.id, &kaan_key, kaan_char).await {
        Err(WorldError::ChannelsFull { zone }) => assert_eq!(zone, DORION),
        other => panic!("expected ChannelsFull, got {other:?}"),
    }

    // Ali never connects: after the lifetime the seat is free and Ali's credential is dead.
    f.advance_ms(TTL_MS);
    f.world.select(kaan.id, &kaan_key, kaan_char).await.unwrap();
    rejected(
        f.world
            .resolve_tcp_login(ENDPOINT, ali_key.as_str(), ali_char)
            .await,
        CredentialKind::SessionKey,
    );
}

#[tokio::test]
async fn a_replaced_player_does_not_lock_its_account_out_of_a_full_channel() {
    let f = fixture(1);
    let mut dorion = f.instance(1).await;
    let (ali, ali_char) = f.account_with_character("Ali", DORION).await;
    let (kaan, kaan_char) = f.account_with_character("Kaan", DORION).await;
    // Ali takes the only seat, then the client crashes: the instance still holds the player.
    let first = f.session(&ali).await;
    let _old = f.enter(&ali, &first, ali_char).await;

    // Ali logs in again: the seat of Ali's own replaced player is Ali's to take.
    let second = f.session(&ali).await;
    let sel = f.world.select(ali.id, &second, ali_char).await.unwrap();
    assert_eq!(sel.instance, InstanceId(1));
    expect_replaced_leave(dorion.recv().await.unwrap(), ali_char);
    // For anyone else the channel is full.
    let kaan_key = f.session(&kaan).await;
    assert!(matches!(
        f.world.select(kaan.id, &kaan_key, kaan_char).await,
        Err(WorldError::ChannelsFull { .. })
    ));
}

#[tokio::test]
async fn select_checks_the_session_the_owner_and_the_zone() {
    let f = fixture(10);
    let _dorion = f.instance(1).await;
    let (ali, ali_char) = f.account_with_character("Ali", DORION).await;
    let (kaan, kaan_char) = f.account_with_character("Kaan", DORION).await;
    let ali_far = f.character(ali.id, "Ali_far", OTHER_ZONE).await;
    let ali_key = f.session(&ali).await;
    let _kaan_key = f.session(&kaan).await;

    // Ali's key does not open Kaan's account, and Ali cannot select Kaan's character.
    rejected(
        f.world.select(kaan.id, &ali_key, kaan_char).await,
        CredentialKind::SessionKey,
    );
    assert!(matches!(
        f.world.select(ali.id, &ali_key, kaan_char).await,
        Err(WorldError::CharacterNotOwned(c)) if c == kaan_char
    ));
    assert!(matches!(
        f.world.select(ali.id, &ali_key, CharacterId(9999)).await,
        Err(WorldError::CharacterNotOwned(_))
    ));

    // A ticket of another character does not admit this one, and that refusal does not use it up.
    f.world.select(ali.id, &ali_key, ali_char).await.unwrap();
    rejected(
        f.world
            .resolve_tcp_login(ENDPOINT, ali_key.as_str(), kaan_char)
            .await,
        CredentialKind::SessionKey,
    );
    // A refused selection of a character saved in a zone this server does not host discards the
    // session's previous ticket.
    assert!(matches!(
        f.world.select(ali.id, &ali_key, ali_far).await,
        Err(WorldError::ZoneNotServed { zone }) if zone == OTHER_ZONE
    ));
    rejected(
        f.world
            .resolve_tcp_login(ENDPOINT, ali_key.as_str(), ali_char)
            .await,
        CredentialKind::SessionKey,
    );
    // A new selection gives a ticket that works.
    f.enter(&ali, &ali_key, ali_char).await;
}

#[tokio::test]
async fn session_account_answers_only_for_a_live_session() {
    let f = fixture(1);
    let (ali, _) = f.account_with_character("Ali", DORION).await;
    let first = f.session(&ali).await;
    assert_eq!(
        f.world.session_account(&first).await.unwrap(),
        SessionAccount::from(&ali)
    );
    // A newer login ends the first session.
    let second = f.session(&ali).await;
    rejected(
        f.world.session_account(&first).await,
        CredentialKind::SessionKey,
    );
    assert_eq!(f.world.session_account(&second).await.unwrap().id, ali.id);
    // Unknown keys, logged-out and expired sessions are refused.
    rejected(
        f.world
            .session_account(&SessionKey::new("00000000000000000000".to_owned()))
            .await,
        CredentialKind::SessionKey,
    );
    f.world.logout(&second).await.unwrap();
    rejected(
        f.world.session_account(&second).await,
        CredentialKind::SessionKey,
    );
    let third = f.session(&ali).await;
    f.advance_ms(SESSION_TTL_S * 1000);
    rejected(
        f.world.session_account(&third).await,
        CredentialKind::SessionKey,
    );
}

#[tokio::test]
async fn logout_kills_the_session_and_its_ticket() {
    let f = fixture(1);
    let _dorion = f.instance(1).await;
    let (ali, ali_char) = f.account_with_character("Ali", DORION).await;
    let (kaan, kaan_char) = f.account_with_character("Kaan", DORION).await;
    let ali_key = f.session(&ali).await;
    let kaan_key = f.session(&kaan).await;
    f.world.select(ali.id, &ali_key, ali_char).await.unwrap();

    f.world.logout(&ali_key).await.unwrap();
    rejected(
        f.world
            .resolve_tcp_login(ENDPOINT, ali_key.as_str(), ali_char)
            .await,
        CredentialKind::SessionKey,
    );
    rejected(
        f.world.select(ali.id, &ali_key, ali_char).await,
        CredentialKind::SessionKey,
    );
    // The seat Ali's ticket held is free at once.
    f.world.select(kaan.id, &kaan_key, kaan_char).await.unwrap();
}

/// Phase 8 Task 12: the account's password was changed. Its session, ticket and player are gone; the
/// next login waits for the final save as always.
#[tokio::test(start_paused = true)]
async fn the_end_of_an_account_ends_its_session_and_its_player() {
    let f = fixture(10);
    let mut dorion = f.instance(1).await;
    let (ali, ali_char) = f.account_with_character("Ali", DORION).await;
    let (kaan, _) = f.account_with_character("Kaan", DORION).await;
    let (ali_key, kaan_key) = (f.session(&ali).await, f.session(&kaan).await);

    // A session with a ticket, not in the game: both are dead, and nobody is told to leave.
    f.world.select(ali.id, &ali_key, ali_char).await.unwrap();
    f.world.end_account(ali.id).await.unwrap();
    rejected(
        f.world.session_account(&ali_key).await,
        CredentialKind::SessionKey,
    );
    rejected(
        f.world
            .resolve_tcp_login(ENDPOINT, ali_key.as_str(), ali_char)
            .await,
        CredentialKind::SessionKey,
    );
    assert!(dorion.try_recv().is_err(), "vacuum guard: no player");
    assert!(f.world.session_account(&kaan_key).await.is_ok());

    // In the game: the player is dropped, its UDP credential too.
    let key = f.session(&ali).await;
    let old = f.enter(&ali, &key, ali_char).await;
    f.world.end_account(ali.id).await.unwrap();
    expect_replaced_leave(dorion.recv().await.unwrap(), ali_char);
    rejected(
        f.world
            .resolve_udp_login(ENDPOINT, old.guid_hash.as_str())
            .await,
        CredentialKind::GuidHash,
    );
    // The new password's login enters once the old player is saved.
    let new = f.session(&ali).await;
    f.world.select(ali.id, &new, ali_char).await.unwrap();
    let mut login = f.login_task(&new, ali_char);
    assert!(tokio::time::timeout(PARKED, &mut login).await.is_err());
    f.world
        .player_left(ali_char, old.admission, SaveCommitted::Saved)
        .unwrap();
    // Held: a dropped admission reports its leave (`NotLoaded`), and the account would have no player left
    // for the next login to wait for.
    let _entered = login.await.unwrap().unwrap();

    // A zone login that waits is turned away.
    let third = f.session(&ali).await;
    f.world.select(ali.id, &third, ali_char).await.unwrap();
    let mut waiting = f.login_task(&third, ali_char);
    // Diagnostic (p8-fix3): what the third login got when it was not parked.
    if let Ok(early) = tokio::time::timeout(PARKED, &mut waiting).await {
        panic!("the third zone login was not parked: {early:?}");
    }
    f.world.end_account(ali.id).await.unwrap();
    assert!(matches!(waiting.await.unwrap(), Err(WorldError::Replaced)));
}

#[tokio::test(start_paused = true)]
async fn a_panicked_instance_leaves_the_registry_and_its_players_report_through_their_reporters() {
    let f = fixture(10);
    let _dorion1 = f.instance(1).await;
    let (ali, ali_char) = f.account_with_character("Ali", DORION).await;
    let first = f.session(&ali).await;
    let old = f.enter(&ali, &first, ali_char).await;

    // A second channel, then the second login waits for the first channel's final save.
    let _dorion2 = f.instance(2).await;
    let second = f.session(&ali).await;
    let sel = f.world.select(ali.id, &second, ali_char).await.unwrap();
    assert_eq!(sel.instance, InstanceId(1), "fill first");
    let mut login = f.login_task(&second, ali_char);
    assert!(tokio::time::timeout(PARKED, &mut login).await.is_err());

    // Dorion 1 panics: the admission that was bound to the closed instance fails instead of
    // hanging, and the instance leaves the registry.
    f.notifier_tx
        .send(InstanceClosed {
            id: InstanceId(1),
            panicked: true,
            culprit: None,
        })
        .await
        .unwrap();
    assert!(matches!(
        login.await.unwrap(),
        Err(WorldError::InstanceGone)
    ));

    // The player's record stays until its own leave report (Task 29, review I-1): a final save
    // may still be in flight. The next login waits...
    let third = f.session(&ali).await;
    let sel = f.world.select(ali.id, &third, ali_char).await.unwrap();
    assert_eq!(
        sel.instance,
        InstanceId(2),
        "the closed channel takes no one"
    );
    let mut login = f.login_task(&third, ali_char);
    assert!(
        tokio::time::timeout(PARKED, &mut login).await.is_err(),
        "the barrier opened on the panic instead of the player's report"
    );
    // ...until the player's reporter reports: the unwinding instance task drops it, and its armed
    // guard reports `Failed`.
    drop(old);
    let admission = login.await.unwrap().unwrap();
    assert_eq!(admission.instance.id, InstanceId(2));
}

#[tokio::test(start_paused = true)]
async fn a_stopped_instance_keeps_the_barrier_until_its_final_saves() {
    let f = fixture(10);
    let _dorion1 = f.instance(1).await;
    let _dorion2 = f.instance(2).await;
    let (ali, ali_char) = f.account_with_character("Ali", DORION).await;
    let first = f.session(&ali).await;
    let old = f.enter(&ali, &first, ali_char).await;
    assert_eq!(old.instance.id, InstanceId(1));

    // Dorion 1 stops normally: its shutdown saves its players, so the records stay.
    f.notifier_tx
        .send(InstanceClosed {
            id: InstanceId(1),
            panicked: false,
            culprit: None,
        })
        .await
        .unwrap();
    let second = f.session(&ali).await;
    let sel = f.world.select(ali.id, &second, ali_char).await.unwrap();
    assert_eq!(
        sel.instance,
        InstanceId(2),
        "the stopped channel takes no one"
    );
    let mut login = f.login_task(&second, ali_char);
    assert!(
        tokio::time::timeout(PARKED, &mut login).await.is_err(),
        "the barrier opened before the stopped instance's final save"
    );

    // The shutdown's final save is reported: the barrier opens.
    final_save(&f, ali_char, 77).await;
    f.world
        .player_left(ali_char, old.admission, SaveCommitted::Saved)
        .unwrap();
    let admission = login.await.unwrap().unwrap();
    assert_eq!(admission.instance.id, InstanceId(2));
    assert_eq!(admission.row.experience, 77);
}

/// A `tracing` writer that keeps every line.
#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Captured {
    fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }
}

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
async fn credentials_are_never_printed() {
    // World runs on this test's thread (current-thread runtime), so a thread-local subscriber sees
    // its log lines.
    let captured = Captured::default();
    let writer = captured.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);

    let f = fixture(10);
    let _dorion = f.instance(1).await;
    let (account, character) = f.account_with_character("Ali", DORION).await;
    let key = f.session(&account).await;
    let admission = f.enter(&account, &key, character).await;
    let error = f
        .world
        .resolve_tcp_login(ENDPOINT, key.as_str(), character)
        .await
        .unwrap_err();
    rejected(
        f.world
            .resolve_udp_login(ENDPOINT, "0A1B2C3D-4E5F6071-8293A4B5-C6D7E8F9")
            .await,
        CredentialKind::GuidHash,
    );
    f.world.logout(&key).await.unwrap();
    // A request after the logout makes sure World has logged it.
    let _ = f.world.resolve_udp_login(ENDPOINT, "").await;

    let printed = format!("{admission:?} {error:?} {error}");
    assert!(!printed.contains(admission.guid_hash.as_str()));
    assert!(!printed.contains(key.as_str()));

    let logs = String::from_utf8(captured.0.lock().unwrap().clone()).unwrap();
    // Vacuum guard: World did log the session and the admission, by fingerprint.
    assert!(logs.contains("session opened"), "{logs}");
    assert!(logs.contains(&format!("{key}")), "{logs}");
    assert!(logs.contains(&format!("{}", admission.guid_hash)), "{logs}");
    assert!(logs.contains("session closed"), "{logs}");
    assert!(!logs.contains(key.as_str()), "a session key was logged");
    assert!(
        !logs.contains(admission.guid_hash.as_str()),
        "a GuidHash was logged"
    );
    assert!(
        !logs.contains("0A1B2C3D-4E5F6071-8293A4B5-C6D7E8F9"),
        "a presented GuidHash was logged"
    );
}

#[tokio::test]
async fn login_at_another_endpoint_is_refused_and_the_credential_stays() {
    // Task 31: a credential is admitted only at the endpoint that serves its instance; a client
    // at the wrong ZonePort is refused without losing its credential.
    let f = fixture(10);
    let _dorion = f.instance(1).await;
    let other = EndpointId(ENDPOINT.0 + 1);
    let (account, character) = f.account_with_character("Ali", DORION).await;
    let key = f.session(&account).await;
    f.world.select(account.id, &key, character).await.unwrap();

    rejected(
        f.world
            .resolve_tcp_login(other, key.as_str(), character)
            .await,
        CredentialKind::SessionKey,
    );
    let admission = f
        .world
        .resolve_tcp_login(ENDPOINT, key.as_str(), character)
        .await
        .expect("the ticket survives a login at another endpoint");

    rejected(
        f.world
            .resolve_udp_login(other, admission.guid_hash.as_str())
            .await,
        CredentialKind::GuidHash,
    );
    let udp = f
        .world
        .resolve_udp_login(ENDPOINT, admission.guid_hash.as_str())
        .await
        .expect("the GuidHash survives a login at another endpoint");
    assert_eq!(udp.character, character);
    assert_eq!(udp.admission, admission.admission);
}

#[tokio::test]
async fn the_second_instance_of_a_zone_is_channel_2() {
    // One seat per channel: the second account goes to the second Dorion instance ("Dorion 2").
    let f = fixture(1);
    let _dorion1 = f.instance(1).await;
    let _dorion2 = f.instance(2).await;
    let (ali, ali_char) = f.account_with_character("Ali", DORION).await;
    let (kaan, kaan_char) = f.account_with_character("Kaan", DORION).await;
    let ali_key = f.session(&ali).await;
    let kaan_key = f.session(&kaan).await;
    let ali_sel = f.world.select(ali.id, &ali_key, ali_char).await.unwrap();
    let kaan_sel = f.world.select(kaan.id, &kaan_key, kaan_char).await.unwrap();
    assert_eq!(
        (ali_sel.instance, ali_sel.zone, ali_sel.channel.get()),
        (InstanceId(1), DORION, 1)
    );
    assert_eq!(
        (kaan_sel.instance, kaan_sel.zone, kaan_sel.channel.get()),
        (InstanceId(2), DORION, 2)
    );
}

#[tokio::test]
async fn session_character_follows_the_selection_and_the_admission() {
    let f = fixture(10);
    let _dorion = f.instance(1).await;
    let (ali, ali_char) = f.account_with_character("Ali", DORION).await;
    let key = f.session(&ali).await;
    // A live session without a selection has no character; an unknown key has none either.
    assert_eq!(f.world.session_character(&key).await.unwrap(), None);
    assert_eq!(
        f.world
            .session_character(&SessionKey::new("00000000000000000000".to_owned()))
            .await
            .unwrap(),
        None
    );
    let expected = Some(SessionCharacter {
        account: ali.id,
        character: ali_char,
    });
    f.world.select(ali.id, &key, ali_char).await.unwrap();
    assert_eq!(f.world.session_character(&key).await.unwrap(), expected);
    // In the game (the ticket is used up): the admitted character.
    let _player = f
        .world
        .resolve_tcp_login(ENDPOINT, key.as_str(), ali_char)
        .await
        .unwrap()
        .hand_over();
    assert_eq!(f.world.session_character(&key).await.unwrap(), expected);
    // After logout the key names no session.
    f.world.logout(&key).await.unwrap();
    assert_eq!(f.world.session_character(&key).await.unwrap(), None);
}

#[tokio::test]
async fn overview_lists_sessions_players_and_channels_without_credentials() {
    let f = fixture(10);
    let _dorion1 = f.instance(1).await;
    let _dorion2 = f.instance(2).await;
    let (ali, ali_char) = f.account_with_character("Ali", DORION).await;
    let (kaan, _) = f.account_with_character("Kaan", DORION).await;
    let ali_key = f.session(&ali).await;
    let kaan_key = f.session(&kaan).await;
    let _player = f.enter(&ali, &ali_key, ali_char).await;

    let overview = f.world.overview().await.unwrap();
    assert_eq!(
        overview.sessions,
        vec![
            SessionView {
                account_id: ali.id.0,
                login_name: Some("Ali".to_owned()),
                session_live: true,
                character_id: Some(ali_char.0),
                instance_id: Some(1),
                admission: overview.sessions[0].admission,
            },
            SessionView {
                account_id: kaan.id.0,
                login_name: Some("Kaan".to_owned()),
                session_live: true,
                character_id: None,
                instance_id: None,
                admission: None,
            },
        ]
    );
    assert!(overview.sessions[0].admission.is_some());
    assert_eq!(
        overview.instances,
        vec![
            InstanceView {
                instance_id: 1,
                zone_id: DORION.0,
                endpoint_id: ENDPOINT.0,
                channel: 1,
                players: 1,
                reserved: 0,
            },
            InstanceView {
                instance_id: 2,
                zone_id: DORION.0,
                endpoint_id: ENDPOINT.0,
                channel: 2,
                players: 0,
                reserved: 0,
            },
        ]
    );
    // No credential reaches the view (R-SEC-1).
    let json = serde_json::to_string(&overview).unwrap();
    assert!(
        !json.contains(ali_key.as_str()) && !json.contains(kaan_key.as_str()),
        "{json}"
    );

    // A player whose session ended stays listed, without a login name.
    f.world.logout(&ali_key).await.unwrap();
    let overview = f.world.overview().await.unwrap();
    assert_eq!(overview.sessions[0].account_id, ali.id.0);
    assert!(!overview.sessions[0].session_live);
    assert_eq!(overview.sessions[0].login_name, None);
    assert_eq!(overview.sessions[0].character_id, Some(ali_char.0));
}

#[tokio::test]
async fn instance_of_finds_the_instance_of_a_character_in_the_game() {
    // Task 37: the development commands reach a player through World.
    let f = fixture(10);
    let _dorion1 = f.instance(1).await;
    let _dorion2 = f.instance(2).await;
    let (ali, ali_char) = f.account_with_character("Ali", DORION).await;
    let (_kaan, kaan_char) = f.account_with_character("Kaan", DORION).await;
    let ali_key = f.session(&ali).await;
    assert!(
        f.world.instance_of(ali_char).await.unwrap().is_none(),
        "not in the game yet"
    );
    let _player = f.enter(&ali, &ali_key, ali_char).await;
    let handle = f.world.instance_of(ali_char).await.unwrap().unwrap();
    assert_eq!(handle.id, InstanceId(1));
    assert!(f.world.instance_of(kaan_char).await.unwrap().is_none());
    assert!(
        f.world
            .instance_of(CharacterId(999_999))
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn peer_and_playing_character_name_the_admission_while_it_plays() {
    // Task 18: the chat socket's binding. One seat per channel, so the second account plays in
    // Dorion 2 (zone number 7001).
    let f = fixture(1);
    let _dorion1 = f.instance(1).await;
    let _dorion2 = f.instance(2).await;
    let (ali, ali_char) = f.account_with_character("Ali", DORION).await;
    let (kaan, kaan_char) = f.account_with_character("Kaan", DORION).await;
    let home = IpAddr::V4(Ipv4Addr::new(10, 0, 0, 7));
    let elsewhere = IpAddr::V4(Ipv4Addr::new(10, 0, 0, 8));
    assert_eq!(f.world.peer_characters(home).await.unwrap(), vec![]);

    let ali_key = f.session(&ali).await;
    f.world.select(ali.id, &ali_key, ali_char).await.unwrap();
    let _ali = f
        .world
        .resolve_tcp_login_from(ENDPOINT, ali_key.as_str(), ali_char, Some(home))
        .await
        .unwrap()
        .hand_over();
    let ali_view = PeerCharacter {
        account: ali.id,
        authority: ali.authority,
        character: ali_char,
        name: "Ali_hero".to_owned(),
        nation: 1,
        instance: InstanceId(1),
        zone: DORION,
        zone_number: 7000,
    };
    assert_eq!(
        f.world.peer_characters(home).await.unwrap(),
        vec![ali_view.clone()]
    );
    assert_eq!(f.world.peer_characters(elsewhere).await.unwrap(), vec![]);
    // The same view by character (the binding by a verified clan socket); Kaan is not playing.
    assert_eq!(
        f.world.playing_character(ali_char).await.unwrap(),
        Some(ali_view.clone())
    );
    assert_eq!(f.world.playing_character(kaan_char).await.unwrap(), None);

    // A second player behind the same address: both are candidates (K128), in admission order.
    let kaan_key = f.session(&kaan).await;
    f.world.select(kaan.id, &kaan_key, kaan_char).await.unwrap();
    let HandedOver { leave, .. } = f
        .world
        .resolve_tcp_login_from(ENDPOINT, kaan_key.as_str(), kaan_char, Some(home))
        .await
        .unwrap()
        .hand_over();
    let found = f.world.peer_characters(home).await.unwrap();
    assert_eq!(found.len(), 2);
    assert_eq!(found[0], ali_view);
    assert_eq!(
        (found[1].character, found[1].instance, found[1].zone_number),
        (kaan_char, InstanceId(2), 7001)
    );

    // Kaan's admission ends: only Ali is left once World handled the leave (the relogin passes the
    // handover barrier only then; it gives no address, so nothing is recorded for it).
    let kaan_again = f.session(&kaan).await;
    f.world
        .select(kaan.id, &kaan_again, kaan_char)
        .await
        .unwrap();
    let relogin = f.login_task(&kaan_again, kaan_char);
    drop(leave);
    let _kaan = relogin.await.unwrap().unwrap().hand_over();
    assert_eq!(f.world.peer_characters(home).await.unwrap(), vec![ali_view]);
    // The relogin gave no address, but its player is found by character.
    let playing = f.world.playing_character(kaan_char).await.unwrap().unwrap();
    assert_eq!((playing.account, playing.character), (kaan.id, kaan_char));
}

/// The next presence update, failing the test when none comes while World and the test are idle.
async fn next_presence(
    presence: &mut tokio::sync::broadcast::Receiver<PresenceUpdate>,
) -> PresenceUpdate {
    tokio::time::timeout(PARKED, presence.recv())
        .await
        .expect("no presence update")
        .unwrap()
}

/// Phase 2 Task 30: World announces every admission to a channel (the channel, its wire zone
/// number and its instance) and every leave, so the side services follow the players (the chat
/// bindings). A second login of the account announces the first player's leave before the new
/// admission.
#[tokio::test(start_paused = true)]
async fn world_announces_admissions_and_leaves() {
    let f = fixture(10);
    let mut second_channel = f.instance(2).await;
    let mut presence = f.world.subscribe_presence();
    let (account, character) = f.account_with_character("ali", DORION).await;
    let key = f.session(&account).await;
    let first = f.enter(&account, &key, character).await;
    let online = PresenceUpdate {
        character,
        presence: Presence::Online {
            channel: ChannelKey::new(DORION, ChannelNo::new(2).unwrap()),
            zone_number: ZoneId(7001),
            instance: InstanceId(2),
            peer: None,
        },
    };
    assert_eq!(next_presence(&mut presence).await, online);
    assert!(presence.try_recv().is_err(), "one update per admission");

    // The account logs in again: the old player leaves first (its final save), then the new one
    // is admitted.
    let key = f.session(&account).await;
    f.world.select(account.id, &key, character).await.unwrap();
    let login = f.login_task(&key, character);
    let leave = tokio::time::timeout(PARKED, second_channel.recv())
        .await
        .expect("the replaced player got no leave")
        .unwrap();
    expect_replaced_leave(leave, character);
    first.leave.report(SaveCommitted::Saved);
    let second = tokio::time::timeout(PARKED, login)
        .await
        .expect("the new admission did not complete")
        .unwrap()
        .unwrap()
        .hand_over();
    let offline = PresenceUpdate {
        character,
        presence: Presence::Offline,
    };
    assert_eq!(next_presence(&mut presence).await, offline);
    assert_eq!(next_presence(&mut presence).await, online);

    // A logout (or a kick): the leave is announced.
    second.leave.report(SaveCommitted::Saved);
    assert_eq!(next_presence(&mut presence).await, offline);
    assert!(presence.try_recv().is_err());
}

/// Phase 8 Task 11: World counts the panics over one character, refuses its selection and its entry with
/// a ticket it already has, and forgets a panic after the window.
#[tokio::test(start_paused = true)]
async fn a_character_that_panics_its_instance_is_held_back() {
    let f = fixture(10);
    let _dorion1 = f.instance(1).await;
    let (ali, ali_char) = f.account_with_character("Ali", DORION).await;
    let panics = |id: u32| {
        let closed = f.notifier_tx.clone();
        let world = f.world.clone();
        async move {
            closed
                .send(InstanceClosed {
                    id: InstanceId(id),
                    panicked: true,
                    culprit: Some(ali_char),
                })
                .await
                .unwrap();
            // World has taken it once it answers a later request.
            world.overview().await.unwrap();
        }
    };
    // Instances 7 to 9 are rooms of their own: channel 1 stays open.
    panics(7).await;
    f.clock.advance(PANIC_WINDOW);
    panics(8).await;
    assert!(
        f.world.held_characters().await.unwrap().is_empty(),
        "the first one is a window old"
    );
    let key = f.session(&ali).await;
    f.world.select(ali.id, &key, ali_char).await.unwrap();
    panics(9).await;
    assert_eq!(f.world.held_characters().await.unwrap(), [ali_char]);
    // The ticket from before does not let it in.
    let entry = f
        .world
        .resolve_tcp_login(ENDPOINT, key.as_str(), ali_char)
        .await;
    assert!(
        matches!(entry, Err(WorldError::HeldBack(c)) if c == ali_char),
        "{entry:?}"
    );
    let selection = f.world.select(ali.id, &key, ali_char).await;
    assert!(
        matches!(selection, Err(WorldError::HeldBack(_))),
        "{selection:?}"
    );
    assert!(f.world.release_character(ali_char).await.unwrap());
    f.world.select(ali.id, &key, ali_char).await.unwrap();
}

/// G-P3-125: the drop-cap counters live in World's memory. A channel that opens later gets the counts so
/// far; a server that starts again counts from zero, so a cap may be reached once more per restart. No
/// cap is set today (`content.item_drop_limit` has no row); a stored counter would need a table.
#[tokio::test(start_paused = true)]
async fn a_drop_cap_after_a_restart_starts_at_zero() {
    let item = ro_util::ItemId(389_010_000);
    let f = fixture(10);
    let mut first = f.instance(1).await;
    assert!(f.world.report_drop_limit(
        InstanceId(1),
        ro_game::loot::DropLimitIncrement {
            item,
            drops: 1,
            rune_drops: 0,
            item_cap: Some(1),
            rune_cap: None,
        },
    ));
    let told = |input: InstanceInput| match input {
        InstanceInput::DropLimitCounts { item, counts, own } => (item, counts.drops, own),
        other => panic!("expected the counts, got {other:?}"),
    };
    assert_eq!(told(first.recv().await.unwrap()), (item, 1, true));
    let mut second = f.instance(2).await;
    let counts = loop {
        // The zone's channel list comes too, in either order.
        match second.recv().await.unwrap() {
            InstanceInput::ChannelList(_) => {}
            input => break told(input),
        }
    };
    assert_eq!(counts, (item, 1, false));

    let restarted = fixture(10);
    let mut channel = restarted.instance(1).await;
    assert!(
        tokio::time::timeout(PARKED, channel.recv()).await.is_err(),
        "a new World knows no counts"
    );
}

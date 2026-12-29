//! The persistence queue on Postgres (Task 16, spec 11.4): what the writer commits is what a load
//! returns, a save the table refuses is dropped instead of retried, and an unreachable server is
//! retried until the drain deadline.
//!
//! Needs `RO_TEST_DB_URL` (fails without it, R-TEST-2), except the unreachable-server test, which
//! talks to a closed local port. The happy path runs in a rollback database (`TestDb::tx`); the
//! refused save aborts its statement, so it runs in a pooled database (`TestDb::pooled`, K100).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]

use glam::Vec3;
use jiff::Timestamp;
use ro_db::test_support::TestDb;
use ro_db::{
    AccountRepo, Appearance, CharacterRepo, CharacterRow, CharacterSnapshot, MORPH_ARRAY_LEN,
    NewCharacter, PasswordHash, PgAccountRepo, PgCharacterRepo, PgItemRepo,
};
use ro_game::persist::{PersistConfig, PersistJob, spawn_writer};
use ro_game::world::SaveCommitted;
use ro_util::{Clock, SystemClock};
use std::num::{NonZeroU32, NonZeroU64, NonZeroUsize};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::oneshot;

const KARUS: i32 = 1;
const KARUS_RACE: i32 = 12;
const CLASS: i32 = 101;
const ZONES: [i32; 2] = [7000, 2000];

/// The minimal content rows the character's foreign keys need (as `ro-db`'s `repo_character.rs`).
async fn seed(db: &TestDb) {
    let pool = db.pool();
    sqlx::query("INSERT INTO content.class_coefficient VALUES ($1, 1,1,1,1,1,1,1,1,1,1,1,1,1,1,1) ON CONFLICT DO NOTHING")
        .bind(CLASS)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO content.class_start VALUES
         ($1, $2, 0, $3, 100, 60, 60, 40, 40, 0, 'guessed', 41, 21, 'guessed', 7000, 0, 0, 0, 0, 0)
         ON CONFLICT DO NOTHING",
    )
    .bind(KARUS_RACE)
    .bind(KARUS)
    .bind(CLASS)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO content.level_exp VALUES (1, 1000) ON CONFLICT DO NOTHING")
        .execute(pool)
        .await
        .unwrap();
    for zone in ZONES {
        sqlx::query(
            "INSERT INTO content.zone_definition VALUES
             ($1, 'z', 'z', 0, NULL, NULL, 0, 0, 0, 1, 100, 0, 0, 0, 0,
              false, false, false, false, 0, false, false, false, false, false, false, false,
              false, false, false, false, false, NULL, 100, NULL, 0, 0, 'guessed', 'test')
             ON CONFLICT DO NOTHING",
        )
        .bind(zone)
        .execute(pool)
        .await
        .unwrap();
    }
}

fn appearance() -> Appearance {
    Appearance {
        skin_color_index: 17,
        eye_index: 9,
        hair_index: 8,
        hair_color: -16_711_936,
        eye_color: 1,
        lip_edge_color: 2,
        lip_center_color: 3,
        eye_shadow_color: 4,
        eyelash_color: 5,
        head_tattoo_image_index: 255,
        tattoo_color: 6,
        mask_scalar: 10,
        fade_distance: 100,
        morph_array: vec![7; MORPH_ARRAY_LEN],
    }
}

/// A character of a new account `login`.
async fn character(db: &TestDb, login: &str) -> CharacterRow {
    // A well-formed Argon2id string that hashes nothing (a fixture, not a credential).
    let hash =
        PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
            .unwrap();
    let account = PgAccountRepo::new(db.pool().clone())
        .create(login, &hash)
        .await
        .unwrap();
    PgCharacterRepo::new(db.pool().clone())
        .create(&NewCharacter {
            account: account.id,
            name: format!("{login}_hero"),
            nation: KARUS,
            race: KARUS_RACE,
            class: CLASS,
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
            zone_id: 7000,
            position: Vec3::new(10.0, 20.0, 30.0),
            rotation_yaw: 0.0,
            appearance: appearance(),
            start: ro_db::StartGrant::default(),
            guessed_fields: vec![],
        })
        .await
        .unwrap()
}

fn snapshot(row: &CharacterRow, version: i32) -> CharacterSnapshot {
    CharacterSnapshot {
        id: row.id,
        zone_id: 7000,
        channel: None,
        position: Vec3::new(100.0 * f32::from(u8::try_from(version).unwrap()), -5.5, 7.0),
        rotation_yaw: 45.0,
        level: 1,
        experience: i64::from(version) * 10,
        writes_level_and_experience: true,
        health: 41,
        mana: 21,
        appearance: appearance(),
        game_total_seconds: version,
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
    }
}

fn config(deadline_s: u64, retry_ms: u64) -> PersistConfig {
    PersistConfig {
        queue_capacity: NonZeroUsize::new(64).unwrap(),
        retry_initial_ms: NonZeroU64::new(retry_ms).unwrap(),
        retry_max_ms: NonZeroU64::new(retry_ms * 4).unwrap(),
        drain_deadline_s: NonZeroU64::new(deadline_s).unwrap(),
        max_contended_attempts: NonZeroU32::new(3).unwrap(),
        save_interval_s: NonZeroU64::new(60).unwrap(),
        save_limit_s: PersistConfig::default().save_limit_s,
    }
}

#[tokio::test]
async fn final_save_and_coalesced_snapshots_reach_postgres() {
    let db = TestDb::tx().await;
    seed(&db).await;
    let row = character(&db, "Persist").await;
    let repo = Arc::new(PgCharacterRepo::new(db.pool().clone()));
    let (handle, task) = spawn_writer(
        repo.clone(),
        Arc::new(PgItemRepo::new(db.pool().clone())),
        config(30, 100),
        Arc::new(SystemClock) as Arc<dyn Clock>,
    );

    handle
        .try_enqueue(PersistJob::Snapshot(snapshot(&row, 1)))
        .unwrap();
    handle
        .try_enqueue(PersistJob::Snapshot(snapshot(&row, 2)))
        .unwrap();
    let out = Timestamp::from_second(1_765_000_000).unwrap();
    let last = CharacterSnapshot {
        zone_id: 2000,
        channel: None,
        logged_out_at: Some(out),
        shortcuts: None,
        saved_skills: None,
        professions: None,
        item_durations: Vec::new(),
        item_rune_flags: Vec::new(),
        item_decrements: Vec::new(),
        premiums: None,
        helper: None,
        auto_loot: None,
        hides_equipment_info: None,
        ..snapshot(&row, 3)
    };
    let (done, committed) = oneshot::channel();
    handle
        .enqueue(PersistJob::FinalSave {
            snapshot: last.clone(),
            done,
        })
        .await
        .unwrap();
    assert_eq!(handle.drain().await, Ok(0));
    task.await.unwrap();
    assert_eq!(committed.await.unwrap(), SaveCommitted::Saved);

    let loaded = repo.load(row.id).await.unwrap().unwrap();
    assert_eq!(loaded.zone_id, 2000);
    assert_eq!(
        (loaded.position.x, loaded.position.y, loaded.position.z),
        (300, -5, 7)
    );
    assert_eq!(loaded.experience, 30);
    // Gold is not part of a save: only item transactions write it (Phase 3 Task 15).
    assert_eq!(loaded.gold, row.gold);
    assert_eq!(loaded.game_total_seconds, 3);
    assert_eq!(loaded.logged_out_at, Some(out));
    assert_eq!(loaded.name, row.name, "untouched columns stay");
}

#[tokio::test]
async fn snapshot_the_table_refuses_is_dropped_not_retried() {
    let db = TestDb::pooled().await;
    seed(&db).await;
    let row = character(&db, "Refused").await;
    let repo = Arc::new(PgCharacterRepo::new(db.pool().clone()));
    let (handle, task) = spawn_writer(
        repo.clone(),
        Arc::new(PgItemRepo::new(db.pool().clone())),
        config(30, 100),
        Arc::new(SystemClock) as Arc<dyn Clock>,
    );
    // `character_health_check`: health >= 0. A constraint violation is permanent; were it
    // retried, the final save behind it would never be written.
    let (done, committed) = oneshot::channel();
    handle
        .try_enqueue(PersistJob::FinalSave {
            snapshot: CharacterSnapshot {
                health: -1,
                item_durations: Vec::new(),
                item_rune_flags: Vec::new(),
                item_decrements: Vec::new(),
                premiums: None,
                helper: None,
                auto_loot: None,
                hides_equipment_info: None,
                ..snapshot(&row, 1)
            },
            done,
        })
        .unwrap();
    let (done, second) = oneshot::channel();
    handle
        .try_enqueue(PersistJob::FinalSave {
            snapshot: snapshot(&row, 2),
            done,
        })
        .unwrap();

    let drained = tokio::time::timeout(Duration::from_secs(10), handle.drain())
        .await
        .expect("the refused save is not retried");
    assert_eq!(drained, Ok(0));
    task.await.unwrap();
    assert_eq!(
        committed.await.unwrap(),
        SaveCommitted::Failed,
        "the refused save reports its failure"
    );
    assert_eq!(second.await.unwrap(), SaveCommitted::Saved);
    let loaded = repo.load(row.id).await.unwrap().unwrap();
    assert_eq!((loaded.health, loaded.game_total_seconds), (41, 2));
}

#[tokio::test]
async fn unreachable_server_is_retried_until_the_drain_deadline() {
    // Port 1 on loopback: nothing listens there, the connect is refused at once.
    let pool = sqlx::postgres::PgPoolOptions::new()
        .acquire_timeout(Duration::from_millis(200))
        .connect_lazy("postgres://persist@127.0.0.1:1/none")
        .unwrap();
    let repo = Arc::new(PgCharacterRepo::new(pool.clone()));
    let (handle, task) = spawn_writer(
        repo,
        Arc::new(PgItemRepo::new(pool)),
        config(1, 50),
        Arc::new(SystemClock) as Arc<dyn Clock>,
    );
    let row_id = ro_util::CharacterId(1);
    let (done, committed) = oneshot::channel();
    handle
        .try_enqueue(PersistJob::FinalSave {
            snapshot: CharacterSnapshot {
                id: row_id,
                zone_id: 7000,
                channel: None,
                position: Vec3::ZERO,
                rotation_yaw: 0.0,
                level: 1,
                experience: 0,
                writes_level_and_experience: true,
                health: 1,
                mana: 1,
                appearance: appearance(),
                game_total_seconds: 0,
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
            },
            done,
        })
        .unwrap();
    let drained = tokio::time::timeout(Duration::from_secs(10), handle.drain())
        .await
        .expect("the drain ends at its deadline");
    assert_eq!(
        drained,
        Ok(1),
        "the connection error is retried, not dropped"
    );
    task.await.unwrap();
    assert_eq!(committed.await.unwrap(), SaveCommitted::Failed);
}

//! The persistence queue (Task 16, spec 11.4): per-character order, coalescing of snapshots, final
//! saves that are never skipped, retry with capped backoff while the database is unreachable, no
//! stale retry over a newer snapshot (K94 P10) and the shutdown drain with its deadline (K94 P9).
//!
//! No database: the repository is `ro-db`'s `MemCharacterRepo` behind [`Flaky`], which fails every
//! save while its outage switch is on, can inject a fault for one character (unreachable,
//! contended, a save that never returns, a panic) and records every attempt. The writer waits (backoff, drain
//! deadline) on tokio's timer, so the outage tests run on paused tokio time, where a sleep elapses
//! only once every task is idle; the latency clock is a `ManualClock` (R-ARCH-8). Each snapshot
//! carries its version in `game_total_seconds`, so the attempts show which snapshot was written.
//! The tests run on the current-thread runtime, so the writer task logs into the test's
//! thread-local subscriber and records into its thread-local metrics recorder.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use glam::Vec3;
use metrics_exporter_prometheus::{PrometheusBuilder, PrometheusHandle, PrometheusRecorder};
use ro_db::{
    AccountRepo, Appearance, CharacterEntry, CharacterRepo, CharacterRow, CharacterSnapshot,
    CreateCharacterError, DbError, ItemDecrement, ItemRepo, ItemRepoError, ItemTxnRecord,
    MORPH_ARRAY_LEN, MemAccountRepo, MemCharacterRepo, NewCharacter, PasswordHash, PointDelta,
    PointPeriod,
};
use ro_game::persist::{
    PersistConfig, PersistFull, PersistHandle, PersistJob, WriterGone, spawn_writer,
};
use ro_game::world::SaveCommitted;
use ro_util::{AccountId, CharacterId, Clock, ManualClock};
use std::collections::HashMap;
use std::future::Future;
use std::io;
use std::num::{NonZeroU32, NonZeroU64, NonZeroUsize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

#[path = "persist/outage.rs"]
mod outage;

const START_MILLIS: i64 = 1_765_000_000_000;
const RETRY_INITIAL_MS: u64 = 500;
const RETRY_MAX_MS: u64 = 2_000;
const DRAIN_DEADLINE_S: u64 = 30;
/// The writer's bound for one job without an answer (G-P8-26): above every drain deadline and slow
/// save of these tests, so only the tests of the bound meet it.
const SAVE_LIMIT_S: u64 = 20;
/// A saved value no log line may print (R-SEC-1 spirit: "never values", spec 11.4).
const SECRET_EXPERIENCE: i64 = 987_654_321;

/// One save attempt the repository saw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Attempt {
    character: CharacterId,
    version: i32,
    ok: bool,
}

/// How long a save takes under [`Fault::Slow`].
const SLOW_SAVE: Duration = Duration::from_secs(4);

/// A fault [`Flaky`] injects into the saves of one character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fault {
    /// A connection error (`Failure::Unreachable`).
    Unreachable,
    /// An unexpected driver message (`Failure::Contended`).
    Contended,
    /// The save never returns (a database that stopped answering).
    Hang,
    /// Each save takes [`SLOW_SAVE`], then it is written (a slow database).
    Slow,
    /// The repository panics.
    Panic,
    /// An item transaction is applied, then its commit fails as if the connection broke before
    /// the answer arrived (Task 15 review C1). Once: the fault is gone after it fired, so a second
    /// run of the same transaction would succeed.
    CommitLost,
    /// A save is written, then its commit fails as if the connection broke before the answer
    /// arrived (K173 (1): its decrements must not be written twice). Once.
    SaveCommitLost,
    /// A save or an item transaction is written, then its answer never comes (the database's
    /// machine vanished after the commit, G-P8-26). Once.
    CommitHangs,
}

/// `MemCharacterRepo` with an outage switch: while `down` is set every save fails with a
/// connection error; `faults` injects a fault for single characters. Every save attempt is
/// recorded (`ok` = it reached the inner repository).
struct Flaky {
    inner: MemCharacterRepo,
    down: AtomicBool,
    faults: Mutex<HashMap<CharacterId, Fault>>,
    attempts: Mutex<Vec<Attempt>>,
    /// The decrements of every save that reached the inner repository, in order (K173 (1)).
    saved_decrements: Mutex<Vec<(CharacterId, Vec<ItemDecrement>)>>,
}

impl Flaky {
    fn set_down(&self, down: bool) {
        self.down.store(down, Ordering::SeqCst);
    }

    fn set_fault(&self, id: CharacterId, fault: Option<Fault>) {
        let mut faults = self.faults.lock().unwrap();
        match fault {
            Some(fault) => faults.insert(id, fault),
            None => faults.remove(&id),
        };
    }

    fn attempts_of(&self, id: CharacterId) -> usize {
        self.attempts().iter().filter(|a| a.character == id).count()
    }

    fn attempts(&self) -> Vec<Attempt> {
        self.attempts.lock().unwrap().clone()
    }

    fn written(&self) -> Vec<(CharacterId, i32)> {
        self.attempts()
            .into_iter()
            .filter(|a| a.ok)
            .map(|a| (a.character, a.version))
            .collect()
    }
}

impl CharacterRepo for Flaky {
    fn add_points(
        &self,
        character: CharacterId,
        points: &ro_db::PointDelta,
    ) -> impl Future<Output = Result<(), DbError>> + Send {
        self.inner.add_points(character, points)
    }

    fn end_detached_stay(
        &self,
        character: CharacterId,
        points: &ro_db::PointDelta,
        exit: Option<&ro_db::StayExit>,
    ) -> impl Future<Output = Result<(), DbError>> + Send {
        self.inner.end_detached_stay(character, points, exit)
    }

    fn list(
        &self,
        account: AccountId,
    ) -> impl Future<Output = Result<Vec<CharacterRow>, DbError>> + Send {
        self.inner.list(account)
    }

    fn equipped_items(
        &self,
        account: AccountId,
    ) -> impl Future<Output = Result<Vec<ro_db::EquippedItemRow>, DbError>> + Send {
        self.inner.equipped_items(account)
    }

    fn create(
        &self,
        new: &NewCharacter,
    ) -> impl Future<Output = Result<CharacterRow, CreateCharacterError>> + Send {
        self.inner.create(new)
    }

    fn load(
        &self,
        id: CharacterId,
    ) -> impl Future<Output = Result<Option<CharacterRow>, DbError>> + Send {
        self.inner.load(id)
    }

    fn punishments(
        &self,
        account: AccountId,
        character: Option<CharacterId>,
    ) -> impl Future<Output = Result<Vec<ro_db::moderation::PunishmentRow>, DbError>> + Send {
        self.inner.punishments(account, character)
    }

    fn load_entry(
        &self,
        id: CharacterId,
    ) -> impl Future<Output = Result<Option<CharacterEntry>, DbError>> + Send {
        self.inner.load_entry(id)
    }

    fn world_route(
        &self,
        id: CharacterId,
        fresh: &str,
    ) -> impl Future<Output = Result<String, DbError>> + Send {
        self.inner.world_route(id, fresh)
    }

    fn change_identity(
        &self,
        change: &ro_db::IdentityChange,
    ) -> impl Future<Output = Result<Vec<ro_db::CharacterIdentity>, ro_db::IdentityError>> + Send
    {
        self.inner.change_identity(change)
    }

    fn run_quest_job(
        &self,
        job: &ro_db::QuestJobRecord,
    ) -> impl Future<Output = Result<(), ro_db::QuestJobError>> + Send {
        self.inner.run_quest_job(job)
    }

    fn save_snapshot(
        &self,
        snapshot: &CharacterSnapshot,
    ) -> impl Future<Output = Result<ro_db::SaveReport, DbError>> + Send {
        let fault = if self.down.load(Ordering::SeqCst) {
            Some(Fault::Unreachable)
        } else {
            let mut faults = self.faults.lock().unwrap();
            let fault = faults
                .get(&snapshot.id)
                .copied()
                .filter(|fault| *fault != Fault::CommitLost);
            if matches!(fault, Some(Fault::SaveCommitLost | Fault::CommitHangs)) {
                faults.remove(&snapshot.id);
            }
            fault
        };
        let applies = matches!(
            fault,
            None | Some(Fault::SaveCommitLost | Fault::CommitHangs | Fault::Slow)
        );
        self.attempts.lock().unwrap().push(Attempt {
            character: snapshot.id,
            version: snapshot.game_total_seconds,
            ok: applies,
        });
        assert_ne!(fault, Some(Fault::Panic), "injected repository panic");
        if applies {
            self.saved_decrements
                .lock()
                .unwrap()
                .push((snapshot.id, snapshot.item_decrements.clone()));
        }
        // Written when its time is over: one that the drain deadline cuts off is not written.
        let slow = (fault == Some(Fault::Slow)).then(|| snapshot.clone());
        let save = (applies && slow.is_none()).then(|| self.inner.save_snapshot(snapshot));
        async move {
            if let Some(snapshot) = slow {
                tokio::time::sleep(SLOW_SAVE).await;
                return self.inner.save_snapshot(&snapshot).await;
            }
            match (save, fault) {
                (Some(save), Some(Fault::SaveCommitLost)) => {
                    save.await?;
                    Err(DbError::CommitUnknown(sqlx::Error::Io(io::Error::from(
                        io::ErrorKind::ConnectionReset,
                    ))))
                }
                (Some(save), Some(Fault::CommitHangs)) => {
                    save.await?;
                    std::future::pending().await
                }
                (Some(save), _) => save.await,
                (None, Some(Fault::Hang)) => std::future::pending().await,
                (None, Some(Fault::Contended)) => Err(DbError::Query(sqlx::Error::Protocol(
                    "test contention".to_owned(),
                ))),
                (None, _) => Err(DbError::Connect("test outage".to_owned())),
            }
        }
    }
}

/// The version an item transaction is recorded with in [`Flaky::attempts`]: this mark plus the
/// whole seconds of its `occurred_at`, so a test tells it from a save.
const ITEM_TXN_MARK: i32 = 1_000;

impl ItemRepo for Flaky {
    fn apply_txn(
        &self,
        txn: &ItemTxnRecord,
    ) -> impl Future<Output = Result<(), ItemRepoError>> + Send {
        let fault = if self.down.load(Ordering::SeqCst) {
            Some(Fault::Unreachable)
        } else {
            let mut faults = self.faults.lock().unwrap();
            let fault = faults.get(&txn.character).copied();
            if matches!(fault, Some(Fault::CommitLost | Fault::CommitHangs)) {
                faults.remove(&txn.character);
            }
            fault
        };
        let applies = matches!(
            fault,
            None | Some(Fault::CommitLost | Fault::CommitHangs | Fault::Slow)
        );
        self.attempts.lock().unwrap().push(Attempt {
            character: txn.character,
            version: ITEM_TXN_MARK + i32::try_from(txn.occurred_at.as_second()).unwrap(),
            ok: applies,
        });
        assert_ne!(fault, Some(Fault::Panic), "injected repository panic");
        let apply = applies.then(|| self.inner.apply_txn(txn));
        async move {
            match (apply, fault) {
                (Some(apply), Some(Fault::CommitLost)) => {
                    apply.await?;
                    Err(ItemRepoError::OutcomeUnknown(DbError::Query(
                        sqlx::Error::Io(io::Error::from(io::ErrorKind::ConnectionReset)),
                    )))
                }
                (Some(apply), Some(Fault::CommitHangs)) => {
                    apply.await?;
                    std::future::pending().await
                }
                (Some(apply), _) => apply.await,
                (None, Some(Fault::Hang)) => std::future::pending().await,
                (None, Some(Fault::Contended)) => Err(ItemRepoError::Db(DbError::Query(
                    sqlx::Error::Protocol("test contention".to_owned()),
                ))),
                (None, _) => Err(ItemRepoError::Db(DbError::Connect(
                    "test outage".to_owned(),
                ))),
            }
        }
    }
}

struct Fixture {
    repo: Arc<Flaky>,
    handle: PersistHandle,
    task: JoinHandle<()>,
    characters: Vec<CharacterId>,
}

const MAX_CONTENDED: u32 = 3;

fn config(capacity: usize, deadline_s: u64) -> PersistConfig {
    PersistConfig {
        queue_capacity: NonZeroUsize::new(capacity).unwrap(),
        retry_initial_ms: NonZeroU64::new(RETRY_INITIAL_MS).unwrap(),
        retry_max_ms: NonZeroU64::new(RETRY_MAX_MS).unwrap(),
        drain_deadline_s: NonZeroU64::new(deadline_s).unwrap(),
        max_contended_attempts: NonZeroU32::new(MAX_CONTENDED).unwrap(),
        save_interval_s: NonZeroU64::new(60).unwrap(),
        save_limit_s: NonZeroU64::new(SAVE_LIMIT_S).unwrap(),
    }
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

/// A repository with `count` characters (ids in creation order) and a writer on it.
async fn fixture(count: usize, cfg: PersistConfig) -> Fixture {
    let clock = Arc::new(ManualClock::new(START_MILLIS));
    let accounts = Arc::new(MemAccountRepo::new(clock.clone()));
    let inner = MemCharacterRepo::new(accounts.clone(), clock.clone());
    let hash =
        PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
            .unwrap();
    let mut characters = Vec::new();
    for n in 0..count {
        let account = accounts.create(&format!("acc{n}"), &hash).await.unwrap();
        let row = inner
            .create(&NewCharacter {
                account: account.id,
                name: format!("hero{n}"),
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
                zone_id: 7000,
                position: Vec3::new(100.0, -200.0, 300.0),
                rotation_yaw: 90.0,
                appearance: appearance(),
                start: ro_db::StartGrant::default(),
                guessed_fields: vec![],
            })
            .await
            .unwrap();
        characters.push(row.id);
    }
    let repo = Arc::new(Flaky {
        inner,
        down: AtomicBool::new(false),
        faults: Mutex::new(HashMap::new()),
        attempts: Mutex::new(Vec::new()),
        saved_decrements: Mutex::new(Vec::new()),
    });
    let (handle, task) = spawn_writer(repo.clone(), repo.clone(), cfg, clock as Arc<dyn Clock>);
    Fixture {
        repo,
        handle,
        task,
        characters,
    }
}

/// Snapshot `version` of `id` (the version is stored in `game_total_seconds`).
fn snapshot(id: CharacterId, version: i32) -> CharacterSnapshot {
    CharacterSnapshot {
        id,
        zone_id: 7000,
        channel: None,
        position: Vec3::new(
            1000.0 + f32::from(u16::try_from(version).unwrap()),
            0.0,
            0.0,
        ),
        rotation_yaw: 0.0,
        level: 1,
        experience: SECRET_EXPERIENCE,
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

fn final_save(id: CharacterId, version: i32) -> (PersistJob, oneshot::Receiver<SaveCommitted>) {
    let (done, rx) = oneshot::channel();
    (
        PersistJob::FinalSave {
            snapshot: snapshot(id, version),
            done,
        },
        rx,
    )
}

fn enqueue_final(
    handle: &PersistHandle,
    id: CharacterId,
    version: i32,
) -> oneshot::Receiver<SaveCommitted> {
    let (job, done) = final_save(id, version);
    handle.try_enqueue(job).unwrap();
    done
}

fn enqueue_snapshot(handle: &PersistHandle, id: CharacterId, version: i32) {
    handle
        .try_enqueue(PersistJob::Snapshot(snapshot(id, version)))
        .unwrap();
}

async fn stored_version(repo: &Flaky, id: CharacterId) -> i32 {
    repo.load(id).await.unwrap().unwrap().game_total_seconds
}

/// Lets the writer run until it is idle (paused time moves only when every task waits).
async fn settle() {
    tokio::time::sleep(Duration::from_millis(1)).await;
}

/// For every character, the versions of its attempts never go down: an older snapshot is never
/// written (or retried) after a newer one was attempted.
fn assert_per_character_order(attempts: &[Attempt]) {
    let mut last: Vec<(CharacterId, i32)> = Vec::new();
    for a in attempts {
        match last.iter_mut().find(|(c, _)| *c == a.character) {
            Some((_, v)) => {
                assert!(
                    a.version >= *v,
                    "older snapshot after a newer: {attempts:?}"
                );
                *v = a.version;
            }
            None => last.push((a.character, a.version)),
        }
    }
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

/// Installs a thread-local subscriber that captures every line (the writer runs on this thread).
fn capture_logs() -> (Captured, tracing::subscriber::DefaultGuard) {
    let captured = Captured::default();
    let writer = captured.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    (captured, tracing::subscriber::set_default(subscriber))
}

fn recorder() -> (PrometheusRecorder, PrometheusHandle) {
    let recorder = PrometheusBuilder::new().build_recorder();
    let handle = recorder.handle();
    (recorder, handle)
}

/// The lines of `logs` at `level` that contain `text`.
fn lines<'a>(logs: &'a str, level: &str, text: &str) -> Vec<&'a str> {
    logs.lines()
        .filter(|l| l.contains(level) && l.contains(text))
        .collect()
}

/// The value of the sample line `<series> <value>` of a Prometheus text rendering.
fn sample(rendered: &str, series: &str) -> Option<f64> {
    rendered.lines().find_map(|line| {
        let rest = line.strip_prefix(series)?;
        rest.strip_prefix(' ')?.trim().parse().ok()
    })
}

#[tokio::test(start_paused = true)]
async fn writes_survive_db_outage_and_keep_per_character_order() {
    // Review Focus 5.
    let (recorder, metrics) = recorder();
    let _metrics = metrics::set_default_local_recorder(&recorder);
    let f = fixture(2, config(64, DRAIN_DEADLINE_S)).await;
    let (a, b) = (f.characters[0], f.characters[1]);
    f.repo.set_down(true);

    enqueue_snapshot(&f.handle, a, 1);
    settle().await;
    enqueue_snapshot(&f.handle, a, 2);
    enqueue_snapshot(&f.handle, b, 1);
    let mut done = enqueue_final(&f.handle, a, 3);

    // Three seconds of outage. Attempts at 0 s (A1), 0.5 s (A3, the final save that replaced A2)
    // and 1.5 s (B1: a failing character goes to the back of the turn order); the next one is due
    // at 3.5 s (backoff 0.5 s doubling to 2 s).
    tokio::time::sleep(Duration::from_secs(3)).await;
    let during = f.repo.attempts();
    let tried: Vec<(CharacterId, i32, bool)> = during
        .iter()
        .map(|x| (x.character, x.version, x.ok))
        .collect();
    assert_eq!(tried, vec![(a, 1, false), (a, 3, false), (b, 1, false)]);
    assert!(matches!(
        done.try_recv(),
        Err(oneshot::error::TryRecvError::Empty)
    ));
    assert_eq!(stored_version(&f.repo, a).await, 0);

    f.repo.set_down(false);
    assert_eq!(done.await.unwrap(), SaveCommitted::Saved);
    assert_eq!(f.handle.clone().drain().await, Ok(0));
    f.task.await.unwrap();

    assert_eq!(stored_version(&f.repo, a).await, 3, "A3 (final) is stored");
    assert_eq!(stored_version(&f.repo, b).await, 1, "B1 is stored");
    let attempts = f.repo.attempts();
    assert_per_character_order(&attempts);
    assert_eq!(f.repo.written(), vec![(a, 3), (b, 1)], "{attempts:?}");
    let rendered = metrics.render();
    // A3 and B1 were each retried once (at 3.5 s).
    assert_eq!(
        sample(&rendered, "ro_persist_retries_total"),
        Some(2.0),
        "{rendered}"
    );
    assert_eq!(
        sample(&rendered, "ro_persist_failures_total{kind=\"unreachable\"}"),
        Some(3.0),
        "{rendered}"
    );
    // A3 and B1 are the only commits; the failed attempts are none.
    assert_eq!(
        sample(&rendered, "ro_db_transactions_total{kind=\"save\"}"),
        Some(2.0),
        "{rendered}"
    );
    assert!(
        sample(&rendered, "ro_persist_last_commit_timestamp_seconds").is_some(),
        "{rendered}"
    );
    assert_eq!(sample(&rendered, "ro_persist_queue_depth"), Some(0.0));
    assert!(
        rendered.contains("ro_persist_db_latency_seconds"),
        "{rendered}"
    );
}

#[tokio::test(start_paused = true)]
async fn snapshots_coalesce_but_final_save_is_never_skipped() {
    let f = fixture(2, config(64, DRAIN_DEADLINE_S)).await;
    let (a, b) = (f.characters[0], f.characters[1]);
    // Everything is queued before the writer runs (current-thread runtime, no await in between).
    enqueue_snapshot(&f.handle, a, 1);
    enqueue_snapshot(&f.handle, a, 2);
    let done3 = enqueue_final(&f.handle, a, 3);
    enqueue_snapshot(&f.handle, a, 4);
    enqueue_snapshot(&f.handle, b, 1);
    enqueue_snapshot(&f.handle, a, 5);
    let done6 = enqueue_final(&f.handle, a, 6);
    let done7 = enqueue_final(&f.handle, a, 7);
    enqueue_snapshot(&f.handle, b, 2);

    assert_eq!(f.handle.clone().drain().await, Ok(0));
    for done in [done3, done6, done7] {
        assert_eq!(done.await.unwrap(), SaveCommitted::Saved);
    }
    // A1, A2 coalesce and give way to the final A3; A4, A5 to the final A6; the finals A6 and A7 are
    // both written; B1, B2 coalesce.
    let written = f.repo.written();
    let of_a: Vec<i32> = written.iter().filter(|w| w.0 == a).map(|w| w.1).collect();
    let of_b: Vec<i32> = written.iter().filter(|w| w.0 == b).map(|w| w.1).collect();
    assert_eq!(of_a, vec![3, 6, 7], "{written:?}");
    assert_eq!(of_b, vec![2], "{written:?}");
    assert_eq!(stored_version(&f.repo, a).await, 7);
    assert_eq!(stored_version(&f.repo, b).await, 2);
}

/// Two potion stacks of `id` in inventory slots 0 (serial `base`, 20 pieces) and 1 (`base + 1`, 5
/// pieces), written straight into the inner repository.
async fn potion_stacks(repo: &Flaky, id: CharacterId, base: i64) {
    let create = |serial: i64, slot_number: i32, amount: i32| ro_db::ItemOpRecord::Create {
        at: ro_db::Place {
            container: 2,
            slot_number,
        },
        item: ro_db::NewItemRow {
            serial,
            item_id: 389_010_000,
            amount,
            duration: 0,
            remaining_rental_time: 0,
            expires_at: None,
            item_flag: 0,
            is_test_shop_item: false,
            runes: [ro_db::ItemRune::default(); 4],
        },
    };
    repo.inner
        .apply_txn(&ItemTxnRecord {
            bank_gold: None,
            seal_password: None,
            service: None,
            awake: None,
            animal: None,
            helper: None,
            carried: Vec::new(),
            character: id,
            ops: vec![create(base, 0, 20), create(base + 1, 1, 5)],
            gold: None,
            log: Vec::new(),
            counterpart: None,
            occurred_at: jiff::Timestamp::from_second(1_800_000_000).unwrap(),
            shop_order: None,
            skill_unlock: None,
            sign_in: None,
            bingo: None,
            reward: None,
            quest: None,
            recovery: None,
            broken_pool: None,
        })
        .await
        .unwrap();
}

fn take(serial: i64, slot_number: i32, by: i32) -> ItemDecrement {
    ItemDecrement {
        at: ro_db::Place {
            container: 2,
            slot_number,
        },
        serial,
        by,
    }
}

/// The stored pieces of `id`'s items: (serial, pieces).
fn stored_pieces(repo: &Flaky, id: CharacterId) -> Vec<(i64, i32)> {
    let mut items: Vec<(i64, i32)> = repo
        .inner
        .held_items(id)
        .iter()
        .map(|i| (i.serial, i.amount))
        .collect();
    items.sort_unstable();
    items
}

/// K173 (1), the database is unreachable while pieces used in memory wait: the snapshots that
/// replace each other in the queue (a coalesced one, a failed one a newer save supersedes, one a
/// final save drops) hand their decrements on, summed per stack, so the save that is written
/// carries one decrement per stack and nothing is lost or written twice.
#[tokio::test(start_paused = true)]
async fn replaced_snapshots_hand_their_decrements_on_one_per_stack() {
    let f = fixture(1, config(64, DRAIN_DEADLINE_S)).await;
    let a = f.characters[0];
    potion_stacks(&f.repo, a, 501).await;
    f.repo.set_down(true);
    let with = |version: i32, decrements: Vec<ItemDecrement>| {
        let mut s = snapshot(a, version);
        s.item_decrements = decrements;
        s
    };
    f.handle
        .try_enqueue(PersistJob::Snapshot(with(1, vec![take(501, 0, 1)])))
        .unwrap();
    settle().await;
    // A1 failed and waits for its retry: A2 supersedes it.
    f.handle
        .try_enqueue(PersistJob::Snapshot(with(
            2,
            vec![take(501, 0, 2), take(502, 1, 1)],
        )))
        .unwrap();
    // A3 coalesces with A2.
    f.handle
        .try_enqueue(PersistJob::Snapshot(with(3, vec![take(501, 0, 3)])))
        .unwrap();
    // The final save drops A3.
    let (done, committed) = oneshot::channel();
    f.handle
        .try_enqueue(PersistJob::FinalSave {
            snapshot: with(4, vec![take(502, 1, 2)]),
            done,
        })
        .unwrap();
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(
        f.repo.attempts().iter().any(|x| !x.ok),
        "vacuum guard: the outage was seen"
    );
    f.repo.set_down(false);
    assert_eq!(committed.await.unwrap(), SaveCommitted::Saved);
    assert_eq!(f.handle.clone().drain().await, Ok(0));
    let saved = f.repo.saved_decrements.lock().unwrap().clone();
    assert_eq!(saved.len(), 1, "one save written: {saved:?}");
    let mut written = saved[0].1.clone();
    written.sort_by_key(|d| d.serial);
    assert_eq!(written, [take(501, 0, 6), take(502, 1, 3)]);
    assert_eq!(stored_pieces(&f.repo, a), [(501, 14), (502, 2)]);
}

/// K173 (1), at most once: a save whose commit failed may have committed, so its retry carries no
/// decrement (the pieces are not taken twice; a decrement that did not commit is the rollback K173
/// accepts); the rest of the save is written again.
#[tokio::test(start_paused = true)]
async fn a_save_whose_commit_failed_is_retried_without_its_decrements() {
    let (captured, _logs) = capture_logs();
    let f = fixture(1, config(64, DRAIN_DEADLINE_S)).await;
    let a = f.characters[0];
    potion_stacks(&f.repo, a, 601).await;
    f.repo.set_fault(a, Some(Fault::SaveCommitLost));
    let mut s = snapshot(a, 7);
    s.item_decrements = vec![take(601, 0, 3)];
    let (done, committed) = oneshot::channel();
    f.handle
        .try_enqueue(PersistJob::FinalSave { snapshot: s, done })
        .unwrap();
    assert_eq!(committed.await.unwrap(), SaveCommitted::Saved);
    assert_eq!(f.handle.clone().drain().await, Ok(0));
    let saved = f.repo.saved_decrements.lock().unwrap().clone();
    assert_eq!(
        saved,
        [(a, vec![take(601, 0, 3)]), (a, Vec::new())],
        "the retry carries no decrement"
    );
    assert_eq!(stored_pieces(&f.repo, a), [(601, 17), (602, 5)]);
    assert_eq!(stored_version(&f.repo, a).await, 7);
    let logs = captured.text();
    assert_eq!(
        lines(&logs, "ERROR", "decrements are not written again").len(),
        1,
        "{logs}"
    );
}

/// K173 (1) for the points (Phase 6 Task 12, `strip_head_differences`): a save whose commit failed may have
/// committed, so its retry carries no points; the battle points are added once, not twice and not never.
#[tokio::test(start_paused = true)]
async fn a_save_whose_commit_failed_is_retried_without_its_points() {
    let f = fixture(1, config(64, DRAIN_DEADLINE_S)).await;
    let a = f.characters[0];
    let points = |row: CharacterRow| (row.loyalty, row.loyalty_monthly);
    let before = points(f.repo.load(a).await.unwrap().unwrap());
    f.repo.set_fault(a, Some(Fault::SaveCommitLost));
    let day = jiff::civil::date(2026, 12, 20);
    let period = PointPeriod::new(
        day,
        jiff::civil::date(2026, 12, 1),
        jiff::civil::date(2027, 1, 1),
    )
    .unwrap();
    let mut s = snapshot(a, 7);
    s.points = Some(PointDelta {
        battle_points: 5,
        battle_points_monthly: 2,
        ..PointDelta::none(period)
    });
    let (done, committed) = oneshot::channel();
    f.handle
        .try_enqueue(PersistJob::FinalSave { snapshot: s, done })
        .unwrap();
    assert_eq!(committed.await.unwrap(), SaveCommitted::Saved);
    assert_eq!(f.handle.clone().drain().await, Ok(0));
    let saves = f.repo.attempts().iter().filter(|x| x.ok).count();
    assert_eq!(saves, 2, "vacuum guard: the save was written twice");
    let after = points(f.repo.load(a).await.unwrap().unwrap());
    assert_eq!(after, (before.0 + 5, before.1 + 2));
    assert_eq!(stored_version(&f.repo, a).await, 7);
}

#[tokio::test(start_paused = true)]
async fn drain_waits_for_every_queued_job() {
    let f = fixture(3, config(64, DRAIN_DEADLINE_S)).await;
    f.repo.set_down(true);
    for (n, id) in f.characters.iter().enumerate() {
        enqueue_snapshot(&f.handle, *id, i32::try_from(n).unwrap() + 10);
    }
    let done = enqueue_final(&f.handle, f.characters[1], 20);
    // The database comes back after 2 s, well before the 30 s deadline.
    let repo = f.repo.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(2)).await;
        repo.set_down(false);
    });

    assert_eq!(f.handle.drain().await, Ok(0), "every job committed");
    f.task.await.unwrap();
    assert_eq!(done.await.unwrap(), SaveCommitted::Saved);
    assert_eq!(stored_version(&f.repo, f.characters[0]).await, 10);
    assert_eq!(stored_version(&f.repo, f.characters[1]).await, 20);
    assert_eq!(stored_version(&f.repo, f.characters[2]).await, 12);
    assert!(
        f.repo.attempts().iter().any(|a| !a.ok),
        "vacuum guard: the outage was seen"
    );
}

#[test]
fn try_enqueue_on_full_queue_returns_full_without_waiting() {
    let (recorder, metrics) = recorder();
    let (captured, _logs) = capture_logs();
    metrics::with_local_recorder(&recorder, || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let f = runtime.block_on(fixture(1, config(2, DRAIN_DEADLINE_S)));
        let id = f.characters[0];
        // The runtime is not driven here, so the writer takes nothing from the queue.
        let _entered = runtime.enter();
        enqueue_snapshot(&f.handle, id, 1);
        enqueue_snapshot(&f.handle, id, 2);
        let refused = f
            .handle
            .try_enqueue(PersistJob::Snapshot(snapshot(id, 3)))
            .unwrap_err();
        assert!(refused.is_full());
        let (job, mut done) = final_save(id, 4);
        let refused = f.handle.try_enqueue(job).unwrap_err();
        assert!(matches!(refused, PersistFull::Full(_)));
        // The refused final save comes back whole, its `done` still open: the instance offers it
        // again on the next tick instead of opening the barrier.
        match refused.into_job() {
            PersistJob::FinalSave { snapshot, done: tx } => {
                assert_eq!(snapshot.game_total_seconds, 4);
                assert!(matches!(
                    done.try_recv(),
                    Err(oneshot::error::TryRecvError::Empty)
                ));
                drop(tx);
            }
            PersistJob::Snapshot(_) | PersistJob::NoticedSnapshot { .. } => {
                panic!("the final save came back as a snapshot")
            }
            PersistJob::ItemTxn(_) => panic!("the final save came back as an item transaction"),
            PersistJob::Barrier { .. } => panic!("the final save came back as a fence"),
            PersistJob::Trade(_) => panic!("the final save came back as a trade"),
            PersistJob::Social(_) => panic!("the final save came back as a payment"),
            PersistJob::Quest(_) => panic!("the final save came back as a quest job"),
            PersistJob::DetachedPoints { .. } => panic!("no detached stay"),
        }
    });
    let rendered = metrics.render();
    assert_eq!(
        sample(&rendered, "ro_persist_rejected_total{reason=\"full\"}"),
        Some(2.0),
        "{rendered}"
    );
    assert_eq!(
        sample(&rendered, "ro_persist_queue_depth"),
        Some(2.0),
        "{rendered}"
    );
    let logs = captured.text();
    let refused = lines(&logs, "ERROR", "persistence queue is full");
    assert_eq!(refused.len(), 2, "{logs}");
    assert!(refused[0].contains("job=snapshot") && refused[1].contains("job=final_save"));
    assert!(!logs.contains(&SECRET_EXPERIENCE.to_string()), "{logs}");
}

/// G-P8-27 (P9-526): `queue_capacity` bounds the writer's own queues too, not only the channel. While the
/// database is down the writer waits between its attempts and takes what arrives, but no more than
/// `queue_capacity` jobs; the rest stay in the channel, which fills, and the next offer is refused. Final
/// saves are used because nothing coalesces them.
#[tokio::test(start_paused = true)]
async fn the_writer_takes_no_more_than_queue_capacity_jobs_into_its_own_queues() {
    let capacity = 4;
    let f = fixture(1, config(capacity, DRAIN_DEADLINE_S)).await;
    let id = f.characters[0];
    f.repo.set_down(true);
    let mut dones = Vec::new();
    let mut refused = None;
    for version in 1..=100 {
        let (job, done) = final_save(id, version);
        match f.handle.try_enqueue(job) {
            Ok(()) => dones.push(done),
            Err(full) => {
                refused = Some(full);
                break;
            }
        }
        // The writer takes what it may while it waits for its retry.
        settle().await;
    }
    let refused = refused.expect("a database that is down fills the queue");
    assert!(refused.is_full(), "{refused:?}");
    assert!(
        f.repo.attempts_of(id) > 0,
        "vacuum guard: the writer took the first job and tried it"
    );
    assert_eq!(
        dones.len(),
        2 * capacity,
        "the channel and the writer's queues hold `queue_capacity` jobs each"
    );
    // Nothing of what was taken is lost: once the database is back, every save is written.
    f.repo.set_down(false);
    assert_eq!(f.handle.drain().await, Ok(0));
    for done in dones {
        assert_eq!(done.await.unwrap(), SaveCommitted::Saved);
    }
}

#[tokio::test(start_paused = true)]
async fn failed_snapshot_is_not_retried_over_a_newer_one() {
    // K94 P10.
    let (captured, _logs) = capture_logs();
    let f = fixture(2, config(64, DRAIN_DEADLINE_S)).await;
    let (a, b) = (f.characters[0], f.characters[1]);
    f.repo.set_down(true);
    enqueue_snapshot(&f.handle, a, 1);
    enqueue_snapshot(&f.handle, b, 1);
    settle().await;
    assert_eq!(
        f.repo.attempts(),
        vec![Attempt {
            character: a,
            version: 1,
            ok: false
        }],
        "A1 failed and waits for its retry"
    );

    // During the backoff a newer snapshot of A and a final save of B arrive.
    enqueue_snapshot(&f.handle, a, 2);
    let done = enqueue_final(&f.handle, b, 2);
    f.repo.set_down(false);
    assert_eq!(f.handle.clone().drain().await, Ok(0));
    assert_eq!(done.await.unwrap(), SaveCommitted::Saved);

    let attempts = f.repo.attempts();
    assert_per_character_order(&attempts);
    assert_eq!(
        f.repo.written(),
        vec![(b, 2), (a, 2)],
        "A1 never retried, B1 gave way to the final B2: {attempts:?}"
    );
    assert_eq!(stored_version(&f.repo, a).await, 2);
    assert_eq!(stored_version(&f.repo, b).await, 2);
    let logs = captured.text();
    let dropped = lines(&logs, "WARN", "failed snapshot superseded");
    assert_eq!(dropped.len(), 1, "one failed retry was dropped: {logs}");
    assert!(
        dropped[0].contains(&format!("character_id={}", a.0)),
        "{logs}"
    );
    assert!(
        dropped[0].contains("dropped=\"snapshot\"") && dropped[0].contains("by=snapshot"),
        "{logs}"
    );
}

#[tokio::test(start_paused = true)]
async fn drain_stops_at_the_deadline_and_logs_every_unsaved_character() {
    // K94 P9, spec 11.4.
    let (captured, _logs) = capture_logs();
    let (recorder, metrics) = recorder();
    let _metrics = metrics::set_default_local_recorder(&recorder);
    let deadline_s = 5;
    let f = fixture(3, config(64, deadline_s)).await;
    let (a, b, c) = (f.characters[0], f.characters[1], f.characters[2]);
    f.repo.set_down(true);
    enqueue_snapshot(&f.handle, a, 1);
    let done = enqueue_final(&f.handle, b, 1);
    enqueue_snapshot(&f.handle, b, 2);
    enqueue_snapshot(&f.handle, c, 1);

    let started = tokio::time::Instant::now();
    assert_eq!(f.handle.drain().await, Ok(3), "three characters, four jobs");
    // Attempts at 0 (A), 0.5 (B), 1.5 (C) and 3.5 s (A); the next is due at 5.5 s, after the
    // deadline.
    assert_eq!(started.elapsed(), Duration::from_secs(deadline_s));
    f.task.await.unwrap();
    assert_eq!(done.await.unwrap(), SaveCommitted::Failed);
    assert_eq!(f.repo.attempts().len(), 4);

    let logs = captured.text();
    let unsaved = lines(&logs, "ERROR", "character not saved at shutdown");
    assert_eq!(unsaved.len(), 3, "one line per character: {logs}");
    for (id, jobs) in [(a, "snapshot"), (b, "final_save,snapshot"), (c, "snapshot")] {
        assert!(
            unsaved
                .iter()
                .any(|l| l.contains(&format!("character_id={} ", id.0))
                    && l.contains(&format!("jobs={jobs}"))),
            "{id:?} {jobs}: {logs}"
        );
    }
    assert!(
        !logs.contains(&SECRET_EXPERIENCE.to_string()),
        "never values: {logs}"
    );
    let rendered = metrics.render();
    assert_eq!(
        sample(&rendered, "ro_persist_unsaved_at_shutdown_total"),
        Some(3.0),
        "{rendered}"
    );
}

#[tokio::test(start_paused = true)]
async fn drain_deadline_bounds_a_save_that_never_returns_and_a_full_queue() {
    // Review I-1: the deadline is fixed when `drain` is called, the request does not travel through
    // the (full) job channel, and the save in flight is raced against it.
    let (captured, _logs) = capture_logs();
    let deadline_s = 7;
    let f = fixture(2, config(1, deadline_s)).await;
    let (a, b) = (f.characters[0], f.characters[1]);
    f.repo.set_fault(a, Some(Fault::Hang));
    let done = enqueue_final(&f.handle, a, 1);
    settle().await;
    assert_eq!(
        f.repo.attempts_of(a),
        1,
        "A's save is in flight and never returns"
    );
    // The channel (capacity 1) fills behind the hanging save.
    enqueue_snapshot(&f.handle, b, 1);
    assert!(
        f.handle
            .try_enqueue(PersistJob::Snapshot(snapshot(b, 2)))
            .unwrap_err()
            .is_full()
    );

    let started = tokio::time::Instant::now();
    assert_eq!(f.handle.drain().await, Ok(2));
    assert_eq!(started.elapsed(), Duration::from_secs(deadline_s));
    f.task.await.unwrap();
    assert_eq!(done.await.unwrap(), SaveCommitted::Failed);
    let logs = captured.text();
    let unsaved = lines(&logs, "ERROR", "character not saved at shutdown");
    assert_eq!(unsaved.len(), 2, "{logs}");
    assert!(unsaved.iter().any(|l| l.contains(&format!("character_id={} ", a.0))
        && l.contains("jobs=final_save")));
    assert!(
        unsaved
            .iter()
            .any(|l| l.contains(&format!("character_id={} ", b.0)) && l.contains("jobs=snapshot"))
    );
}

#[tokio::test(start_paused = true)]
async fn one_failing_character_does_not_stall_the_others() {
    // Review I-2: A's saves fail (unreachable, never capped); B's are committed meanwhile.
    let f = fixture(2, config(64, DRAIN_DEADLINE_S)).await;
    let (a, b) = (f.characters[0], f.characters[1]);
    f.repo.set_fault(a, Some(Fault::Unreachable));
    enqueue_snapshot(&f.handle, a, 1);
    enqueue_snapshot(&f.handle, b, 1);
    settle().await;
    let done = enqueue_final(&f.handle, b, 2);
    assert_eq!(
        done.await.unwrap(),
        SaveCommitted::Saved,
        "B is not stuck behind A"
    );
    assert_eq!(stored_version(&f.repo, b).await, 2);
    assert_eq!(stored_version(&f.repo, a).await, 0, "A still failing");
    // A failed at 0 s; at 0.5 s B's final save is committed first, then A is tried again (the
    // backoff restarts after a success) and fails; its next attempt is due at 1 s.
    settle().await;
    assert_eq!(f.repo.attempts_of(a), 2);

    f.repo.set_fault(a, None);
    assert_eq!(f.handle.clone().drain().await, Ok(0));
    assert_eq!(
        stored_version(&f.repo, a).await,
        1,
        "A's order kept, committed at last"
    );
    assert_per_character_order(&f.repo.attempts());
}

#[tokio::test(start_paused = true)]
async fn contended_failures_are_capped() {
    // Review I-2: a row-specific error is retried `max_contended_attempts` times, then dropped.
    let (captured, _logs) = capture_logs();
    let f = fixture(2, config(64, DRAIN_DEADLINE_S)).await;
    let (a, b) = (f.characters[0], f.characters[1]);
    f.repo.set_fault(a, Some(Fault::Contended));
    let done = enqueue_final(&f.handle, a, 1);
    enqueue_snapshot(&f.handle, b, 1);

    assert_eq!(f.handle.clone().drain().await, Ok(0));
    assert_eq!(done.await.unwrap(), SaveCommitted::Failed);
    assert_eq!(
        f.repo.attempts_of(a),
        usize::try_from(MAX_CONTENDED).unwrap()
    );
    assert_eq!(stored_version(&f.repo, b).await, 1);
    let logs = captured.text();
    assert_eq!(
        lines(&logs, "WARN", "save failed on a contended row, retrying").len(),
        usize::try_from(MAX_CONTENDED - 1).unwrap(),
        "{logs}"
    );
    let dropped = lines(&logs, "ERROR", "contended row too often and was dropped");
    assert_eq!(dropped.len(), 1, "{logs}");
    assert!(
        dropped[0].contains(&format!("attempts={MAX_CONTENDED}")),
        "{logs}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_job_dropped_at_the_contended_cap_leaves_no_backoff_for_the_next() {
    // G-Q-35: the job the cap dropped is gone, so no retry is due; the next job of another
    // character is written at once, not after a backoff meant for the dropped one.
    let f = fixture(2, config(64, DRAIN_DEADLINE_S)).await;
    let (a, b) = (f.characters[0], f.characters[1]);
    f.repo.set_fault(a, Some(Fault::Contended));
    let start = tokio::time::Instant::now();
    let done_a = enqueue_final(&f.handle, a, 1);
    assert_eq!(done_a.await.unwrap(), SaveCommitted::Failed);
    let dropped_at = tokio::time::Instant::now();
    // Vacuum guard: A was retried to the cap (backoff 500 ms, then 1000 ms) and dropped.
    assert_eq!(
        f.repo.attempts_of(a),
        usize::try_from(MAX_CONTENDED).unwrap()
    );
    assert_eq!(
        dropped_at - start,
        Duration::from_millis(RETRY_INITIAL_MS + 2 * RETRY_INITIAL_MS)
    );

    let done_b = enqueue_final(&f.handle, b, 1);
    assert_eq!(done_b.await.unwrap(), SaveCommitted::Saved);
    assert_eq!(
        tokio::time::Instant::now() - dropped_at,
        Duration::ZERO,
        "B waited for a backoff of the dropped job"
    );
    assert_eq!(stored_version(&f.repo, b).await, 1);
    assert_eq!(f.handle.clone().drain().await, Ok(0));
}

#[tokio::test(start_paused = true)]
async fn permanent_failure_is_dropped_not_retried() {
    // A save the database can never take (here: the character was deleted) is logged and dropped;
    // retrying it would block the character's queue (and a later final save) forever.
    let (captured, _logs) = capture_logs();
    let f = fixture(2, config(64, DRAIN_DEADLINE_S)).await;
    let (a, b) = (f.characters[0], f.characters[1]);
    assert!(f.repo.inner.delete(a));
    let done = enqueue_final(&f.handle, a, 1);
    enqueue_snapshot(&f.handle, a, 2);
    enqueue_snapshot(&f.handle, b, 1);

    assert_eq!(f.handle.clone().drain().await, Ok(0));
    assert_eq!(done.await.unwrap(), SaveCommitted::Failed);
    assert_eq!(f.repo.attempts_of(a), 2, "each job of A tried once");
    assert_eq!(stored_version(&f.repo, b).await, 1);
    let logs = captured.text();
    assert_eq!(
        lines(&logs, "ERROR", "save failed and was dropped").len(),
        2,
        "{logs}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_panicking_save_fails_one_job_not_the_queue() {
    // Review I-4: each repository call runs in its own task.
    let (captured, _logs) = capture_logs();
    let f = fixture(2, config(64, DRAIN_DEADLINE_S)).await;
    let (a, b) = (f.characters[0], f.characters[1]);
    f.repo.set_fault(a, Some(Fault::Panic));
    let done = enqueue_final(&f.handle, a, 1);
    enqueue_snapshot(&f.handle, b, 1);

    assert_eq!(f.handle.clone().drain().await, Ok(0));
    f.task.await.unwrap();
    assert_eq!(done.await.unwrap(), SaveCommitted::Failed);
    assert_eq!(stored_version(&f.repo, b).await, 1);
    let logs = captured.text();
    let failed = lines(&logs, "ERROR", "save task failed");
    assert_eq!(failed.len(), 1, "{logs}");
    assert!(failed[0].contains("panicked=true"), "{logs}");
}

#[tokio::test(start_paused = true)]
async fn a_writer_that_is_gone_is_an_error_not_a_clean_drain() {
    // Review I-4: the final saves it held report `Failed`, and `drain` says the writer is gone.
    let f = fixture(1, config(64, DRAIN_DEADLINE_S)).await;
    let a = f.characters[0];
    f.repo.set_down(true);
    let done = enqueue_final(&f.handle, a, 1);
    settle().await;
    assert_eq!(f.repo.attempts_of(a), 1, "the writer holds the final save");
    f.task.abort();
    assert!(f.task.await.unwrap_err().is_cancelled());
    assert_eq!(done.await.unwrap(), SaveCommitted::Failed);
    assert_eq!(f.handle.drain().await, Err(WriterGone));
}

#[tokio::test(start_paused = true)]
async fn dropping_every_handle_drains_and_stops_the_writer() {
    let f = fixture(2, config(64, DRAIN_DEADLINE_S)).await;
    let (a, b) = (f.characters[0], f.characters[1]);
    f.repo.set_down(true);
    enqueue_snapshot(&f.handle, a, 1);
    let done = enqueue_final(&f.handle, b, 2);
    settle().await;
    let repo = f.repo.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(1)).await;
        repo.set_down(false);
    });
    drop(f.handle);
    f.task.await.unwrap();
    assert_eq!(done.await.unwrap(), SaveCommitted::Saved);
    assert_eq!(stored_version(&f.repo, a).await, 1);
    assert_eq!(stored_version(&f.repo, b).await, 2);
}

#[tokio::test]
async fn enqueue_after_the_writer_stopped_is_refused() {
    let f = fixture(1, config(4, DRAIN_DEADLINE_S)).await;
    let id = f.characters[0];
    let late = f.handle.clone();
    assert_eq!(f.handle.drain().await, Ok(0));
    f.task.await.unwrap();
    assert!(matches!(
        late.try_enqueue(PersistJob::Snapshot(snapshot(id, 1))),
        Err(PersistFull::Stopped(_))
    ));
    assert!(matches!(
        late.enqueue(PersistJob::Snapshot(snapshot(id, 2))).await,
        Err(PersistFull::Stopped(_))
    ));
    assert_eq!(
        late.drain().await,
        Ok(0),
        "a later drain gets the same report"
    );
}

#[test]
fn default_config_holds_the_registered_guesses() {
    // docs/phase-1/guessed-values.md: queue 12 000 jobs (Phase 8 Task 11), retry 250 ms doubling to
    // 10 s, drain 30 s, 5 attempts on a contended row; docs/phase-8/guessed-values.md: 120 s for a job
    // without an answer (G-P8-26).
    let cfg = PersistConfig::default();
    assert_eq!(cfg.queue_capacity.get(), 12_000);
    assert_eq!(cfg.retry_initial_ms.get(), 250);
    assert_eq!(cfg.retry_max_ms.get(), 10_000);
    assert_eq!(cfg.drain_deadline_s.get(), 30);
    assert_eq!(cfg.max_contended_attempts.get(), 5);
    assert_eq!(cfg.save_limit_s.get(), 120);
    // The `[persistence]` section of the server configuration (TOML); a missing key takes its default.
    let parsed: PersistConfig = toml::from_str("drain_deadline_s = 12").unwrap();
    assert_eq!(parsed.drain_deadline_s.get(), 12);
    assert_eq!(parsed.queue_capacity.get(), 12_000);
    for refused in [
        "queue_capacity = 0",
        "retry_initial_ms = 0",
        "drain_deadline_s = 0",
        "max_contended_attempts = 0",
        "save_limit_s = 0",
        "retry_max_ms = 100",
        "retry_initial_ms = 20000",
        "bogus = 1",
    ] {
        assert!(
            toml::from_str::<PersistConfig>(refused).is_err(),
            "{refused} must be refused"
        );
    }
    let equal: PersistConfig =
        toml::from_str("retry_initial_ms = 500\nretry_max_ms = 500").unwrap();
    assert_eq!(equal.retry_max_ms.get(), 500);
}

/// An item transaction of `id` that changes its gold by `delta`; `mark` identifies it among the
/// repository's attempts ([`ITEM_TXN_MARK`] + `mark`).
fn item_job(
    id: CharacterId,
    mark: i32,
    delta: i64,
) -> (
    PersistJob,
    oneshot::Receiver<Result<(), ro_game::item::ItemTxnFailure>>,
) {
    let (done, reply) = oneshot::channel();
    let record = ItemTxnRecord {
        bank_gold: None,
        seal_password: None,
        service: None,
        awake: None,
        animal: None,
        helper: None,
        carried: Vec::new(),
        character: id,
        ops: Vec::new(),
        gold: Some(ro_db::GoldChange {
            delta: std::num::NonZeroI64::new(delta).unwrap(),
            cap: 1_000_000,
        }),
        log: Vec::new(),
        counterpart: None,
        occurred_at: jiff::Timestamp::from_second(i64::from(mark)).unwrap(),
        shop_order: None,
        skill_unlock: None,
        sign_in: None,
        bingo: None,
        reward: None,
        quest: None,
        recovery: None,
        broken_pool: None,
    };
    (
        PersistJob::ItemTxn(ro_game::persist::ItemTxnJob { record, done }),
        reply,
    )
}

/// Spec 11.4: a character's writes are applied in the order they were queued, and a transaction
/// is never coalesced, replaced or skipped. A save queued behind a transaction is written after
/// it, and a newer snapshot replaces only the snapshot right before it.
#[tokio::test(start_paused = true)]
async fn an_item_transaction_keeps_its_place_among_the_saves_of_its_character() {
    let f = fixture(1, config(64, DRAIN_DEADLINE_S)).await;
    let id = f.characters[0];
    assert!(!f.handle.is_degraded());
    // The database is down: the jobs pile up behind the first one.
    f.repo.set_down(true);
    enqueue_snapshot(&f.handle, id, 1);
    settle().await;
    assert!(
        f.handle.is_degraded(),
        "the outage is visible to the instances"
    );
    let (first, first_done) = item_job(id, 2, 5);
    f.handle.try_enqueue(first).unwrap();
    enqueue_snapshot(&f.handle, id, 3);
    enqueue_snapshot(&f.handle, id, 4);
    let (second, second_done) = item_job(id, 5, 5);
    f.handle.try_enqueue(second).unwrap();
    enqueue_snapshot(&f.handle, id, 6);

    f.repo.set_down(false);
    tokio::time::sleep(Duration::from_millis(RETRY_MAX_MS * 4)).await;
    assert!(!f.handle.is_degraded());
    // Snapshot 3 gave way to snapshot 4; nothing else moved, and neither transaction was
    // skipped or passed by a save.
    assert_eq!(
        f.repo.written(),
        [
            (id, 1),
            (id, ITEM_TXN_MARK + 2),
            (id, 4),
            (id, ITEM_TXN_MARK + 5),
            (id, 6)
        ]
    );
    assert_eq!(first_done.await.unwrap(), Ok(()));
    assert_eq!(second_done.await.unwrap(), Ok(()));
    // Both transactions were applied, and no save wrote the balance back.
    assert_eq!(f.repo.load(id).await.unwrap().unwrap().gold, 10);
}

/// A conflict is the database's answer, not a failure of the writer: it is reported to the
/// instance, never retried, and the character's later jobs go on.
#[tokio::test(start_paused = true)]
async fn a_refused_item_transaction_is_reported_and_not_retried() {
    let f = fixture(1, config(64, DRAIN_DEADLINE_S)).await;
    let id = f.characters[0];
    // The character carries no gold: paying 5 is refused by the conditional gold write.
    let (job, done) = item_job(id, 1, -5);
    f.handle.try_enqueue(job).unwrap();
    enqueue_snapshot(&f.handle, id, 2);
    tokio::time::sleep(Duration::from_millis(RETRY_MAX_MS * 4)).await;
    assert_eq!(
        done.await.unwrap(),
        Err(ro_game::item::ItemTxnFailure::Conflict)
    );
    assert_eq!(
        f.repo.attempts_of(id),
        2,
        "one attempt of the transaction, one of the snapshot"
    );
    assert_eq!(stored_version(&f.repo, id).await, 2);
    assert_eq!(f.repo.load(id).await.unwrap().unwrap().gold, 0);
    assert!(!f.handle.is_degraded(), "a refusal is not an outage");
}

/// Task 15 review C1: the commit of an item transaction failed after the database applied it
/// (the connection broke before the answer). Gold and decrements are relative, so a second run
/// would apply them twice: the writer never runs such a transaction again and answers that its
/// outcome is unknown. The balance ends applied once, never twice.
#[tokio::test(start_paused = true)]
async fn an_item_transaction_whose_commit_outcome_is_unknown_is_never_run_again() {
    let (logs, _logs) = capture_logs();
    let f = fixture(1, config(64, DRAIN_DEADLINE_S)).await;
    let id = f.characters[0];
    f.repo.set_fault(id, Some(Fault::CommitLost));
    let (job, done) = item_job(id, 1, 5);
    f.handle.try_enqueue(job).unwrap();
    enqueue_snapshot(&f.handle, id, 2);
    tokio::time::sleep(Duration::from_millis(RETRY_MAX_MS * 4)).await;
    assert_eq!(
        f.repo.load(id).await.unwrap().unwrap().gold,
        5,
        "the gain of 5 is applied once, never twice"
    );
    assert_eq!(
        done.await.unwrap(),
        Err(ro_game::item::ItemTxnFailure::OutcomeUnknown)
    );
    assert_eq!(
        f.repo.attempts_of(id),
        2,
        "one attempt of the transaction, one of the snapshot"
    );
    assert_eq!(
        stored_version(&f.repo, id).await,
        2,
        "the character's later jobs go on"
    );
    assert_eq!(
        lines(&logs.text(), "ERROR", "outcome is unknown").len(),
        1,
        "{}",
        logs.text()
    );
}

/// The task that ran an item transaction failed: whether it committed is unknown, so it is
/// answered as such and never run again (Task 15 review C1).
#[tokio::test(start_paused = true)]
async fn an_item_transaction_whose_task_panics_has_an_unknown_outcome() {
    let f = fixture(1, config(64, DRAIN_DEADLINE_S)).await;
    let id = f.characters[0];
    f.repo.set_fault(id, Some(Fault::Panic));
    let (job, done) = item_job(id, 1, 5);
    f.handle.try_enqueue(job).unwrap();
    tokio::time::sleep(Duration::from_millis(RETRY_MAX_MS * 4)).await;
    assert_eq!(
        done.await.unwrap(),
        Err(ro_game::item::ItemTxnFailure::OutcomeUnknown)
    );
    assert_eq!(f.repo.attempts_of(id), 1);
}

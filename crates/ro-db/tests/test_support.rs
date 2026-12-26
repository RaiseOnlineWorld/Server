#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]
//! The test-database helper (K100, K130): rollback mode really rolls back, pool databases come back
//! in the baseline state, leases are exclusive and end with the handle, template databases are
//! built once and cloned per test, and the sweep removes only what it may. The sweep's decisions
//! are tested on an in-memory catalog (deterministic, no `CREATE`/`DROP DATABASE`); one test runs
//! it on the server. These tests touch only databases and rows they create, plus pool database
//! `SLOT`, which only they lease by number.

use ro_db::test_support::{
    CLONE_STALE_SECS, HEAVY_LOCK_CLASS, KeyHasher, POOL_LOCK_CLASS, POOL_SIZE, QUEUE_LOCK_CLASS,
    SweepCatalog, SweepOutcome, TEMPLATE_GRACE_SECS, TEMPLATE_LOCK_CLASS, TX_LOCK_CLASS, TestDb,
    admin_options, current_fingerprint, drop_database, outer_transaction_ended, pool_lease_key,
    pool_name, sweep_stale_report, sweep_with, template_lock_key, template_name, tx_lock_key,
    tx_name,
};
use ro_db::{PoolSettings, SchemaStatus, schema_versions_match};
use sqlx::{ConnectOptions, Connection, PgPool};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::mpsc;

/// The pool database these tests lease by number (the others lease from 0 upwards).
const SLOT: u32 = POOL_SIZE - 1;

async fn database_exists(name: &str) -> bool {
    let mut conn = admin_options().connect().await.unwrap();
    let found: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_database WHERE datname = $1)")
            .bind(name)
            .fetch_one(&mut conn)
            .await
            .unwrap();
    let _ = conn.close().await;
    found
}

async fn admin_exec(sql: String) {
    let mut conn = admin_options().connect().await.unwrap();
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .execute(&mut conn)
        .await
        .unwrap();
    let _ = conn.close().await;
}

/// Whether the lease session `pid` still exists or still holds the lease of pool database `n`.
/// (Other tests of this binary wait for the same database, so the lease itself may already be
/// taken again when this runs.)
async fn lease_session_lives(pid: i32, n: u32) -> bool {
    let (class, key) = pool_lease_key(n);
    let mut conn = admin_options().connect().await.unwrap();
    let lives: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE pid = $1) \
             OR EXISTS (SELECT 1 FROM pg_locks WHERE pid = $1 AND locktype = 'advisory' AND classid = $2::int::oid AND objid = $3::int::oid)",
    )
    .bind(pid)
    .bind(class)
    .bind(key)
    .fetch_one(&mut conn)
    .await
    .unwrap();
    let _ = conn.close().await;
    lives
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn unique_key(tag: &str) -> String {
    format!("ro-test-{tag}-{}-{}", std::process::id(), now())
}

async fn setting(pool: &PgPool, key: &str) -> Option<String> {
    sqlx::query_scalar("SELECT value FROM game.server_settings WHERE key = $1")
        .bind(key)
        .fetch_optional(pool)
        .await
        .unwrap()
}

async fn put_setting(pool: &PgPool, key: &str) {
    sqlx::query("INSERT INTO game.server_settings (key, value) VALUES ($1, 'x')")
        .bind(key)
        .execute(pool)
        .await
        .unwrap();
}

async fn count(pool: &PgPool, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(pool).await.unwrap()
}

// ---------------------------------------------------------------- rollback mode

#[tokio::test]
async fn rollback_mode_undoes_everything_the_test_wrote_also_its_commits() {
    let key = unique_key("tx");
    let committed = unique_key("tx-committed");
    let db = TestDb::tx().await;
    assert!(db.name().starts_with("rizeonline_tx_"), "{}", db.name());
    put_setting(db.pool(), &key).await;
    // Code under test that commits its own transaction gets a savepoint.
    let mut inner = db.pool().begin().await.unwrap();
    sqlx::query("INSERT INTO game.server_settings (key, value) VALUES ($1, 'x')")
        .bind(&committed)
        .execute(&mut *inner)
        .await
        .unwrap();
    inner.commit().await.unwrap();
    // vacuum guard: both rows are visible inside the test
    assert!(setting(db.pool(), &key).await.is_some());
    assert!(setting(db.pool(), &committed).await.is_some());
    drop(db);

    let next = TestDb::tx().await;
    assert_eq!(setting(next.pool(), &key).await, None);
    assert_eq!(setting(next.pool(), &committed).await, None);
    // the shared database is migrated
    assert_eq!(
        schema_versions_match(next.pool()).await.unwrap(),
        SchemaStatus::UpToDate
    );
}

#[tokio::test]
async fn rollback_mode_tests_do_not_see_each_other() {
    let key = unique_key("tx-private");
    let a = TestDb::tx().await;
    let b = TestDb::tx().await;
    assert_eq!(a.name(), b.name(), "one shared database");
    put_setting(a.pool(), &key).await;
    assert!(setting(a.pool(), &key).await.is_some(), "vacuum guard");
    assert_eq!(setting(b.pool(), &key).await, None);
}

#[tokio::test]
async fn a_rolled_back_inner_transaction_keeps_the_rest_of_the_test() {
    let kept = unique_key("tx-kept");
    let dropped = unique_key("tx-dropped");
    let db = TestDb::tx().await;
    put_setting(db.pool(), &kept).await;
    let mut inner = db.pool().begin().await.unwrap();
    sqlx::query("INSERT INTO game.server_settings (key, value) VALUES ($1, 'x')")
        .bind(&dropped)
        .execute(&mut *inner)
        .await
        .unwrap();
    inner.rollback().await.unwrap();
    assert!(setting(db.pool(), &kept).await.is_some());
    assert_eq!(setting(db.pool(), &dropped).await, None);
}

#[tokio::test]
async fn a_raw_commit_leaves_the_outer_transaction_and_drop_can_see_it() {
    // What TestDb's Drop checks to catch a test that committed in rollback mode (the shared
    // database is then marked invalid and rebuilt). Nothing is written here, and the transaction
    // is opened again before the end, so this test does not trigger that.
    let db = TestDb::tx().await;
    let backend: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(db.pool())
        .await
        .unwrap();
    let state_of = || async {
        let mut conn = admin_options().connect().await.unwrap();
        let state: Option<String> =
            sqlx::query_scalar("SELECT state FROM pg_stat_activity WHERE pid = $1")
                .bind(backend)
                .fetch_one(&mut conn)
                .await
                .unwrap();
        let _ = conn.close().await;
        state
    };
    // vacuum guard: inside the outer transaction
    assert!(!outer_transaction_ended(state_of().await.as_deref()));
    sqlx::raw_sql("COMMIT").execute(db.pool()).await.unwrap();
    assert!(outer_transaction_ended(state_of().await.as_deref()));
    sqlx::raw_sql("BEGIN").execute(db.pool()).await.unwrap();
    assert!(!outer_transaction_ended(state_of().await.as_deref()));
}

/// How many advisory locks of `class` session `pid` holds.
async fn advisory_locks_of(pid: i32, class: i32) -> i64 {
    let mut conn = admin_options().connect().await.unwrap();
    let held: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_locks WHERE pid = $1 AND locktype = 'advisory' AND granted \
             AND classid = $2::int::oid AND objsubid = 2",
    )
    .bind(pid)
    .bind(class)
    .fetch_one(&mut conn)
    .await
    .unwrap();
    let _ = conn.close().await;
    held
}

#[tokio::test]
async fn an_empty_lease_gives_its_heavy_slot_back_and_keeps_the_database() {
    let mut db = TestDb::pooled_empty().await;
    let session = db.lease_session().unwrap();
    assert_eq!(
        advisory_locks_of(session, HEAVY_LOCK_CLASS).await,
        1,
        "vacuum guard: an empty lease holds a heavy slot"
    );
    assert_eq!(advisory_locks_of(session, POOL_LOCK_CLASS).await, 1);
    db.release_heavy_slot().await;
    assert_eq!(advisory_locks_of(session, HEAVY_LOCK_CLASS).await, 0);
    assert_eq!(
        advisory_locks_of(session, POOL_LOCK_CLASS).await,
        1,
        "the lease itself stays"
    );
    // a second call has nothing left to give back
    db.release_heavy_slot().await;
    assert_eq!(advisory_locks_of(session, POOL_LOCK_CLASS).await, 1);
}

#[test]
fn a_second_heavy_request_while_holding_an_empty_lease_panics_instead_of_waiting() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    // `tx()` first: its first use in a new migration set needs a heavy slot itself.
    drop(rt.block_on(TestDb::tx()));
    let empty = rt.block_on(TestDb::pooled_empty());
    let second = std::panic::catch_unwind(|| {
        let own = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        own.block_on(TestDb::pooled_empty())
    });
    let message = match second {
        Ok(_) => panic!("a second pooled_empty lease must not be granted to the same process"),
        Err(payload) => payload
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| payload.downcast_ref::<&str>().map(|s| (*s).to_owned()))
            .unwrap_or_default(),
    };
    assert!(message.contains("would wait"), "{message}");
    drop(empty);
    // released with the lease
    drop(rt.block_on(TestDb::pooled_empty()));
}

#[test]
fn rollback_mode_has_no_url_for_other_sessions() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let db = rt.block_on(TestDb::tx());
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| db.url().len()));
    assert!(outcome.is_err());
    drop(db);
}

// ---------------------------------------------------------------- pool databases

#[tokio::test]
async fn test_pools_are_small_unless_a_test_opts_in() {
    // Postgres has a fixed connection limit shared by every concurrent CI run (docs/tools/ci.md).
    // One lease at a time: a test that holds a lease and waits for a second one can wait for
    // another test that does the same (pool of 4, K109); `concurrent_leases_get_different_databases`
    // covers two leases.
    let db = TestDb::pooled().await;
    assert_eq!(db.pool().options().get_max_connections(), 4);
    drop(db);
    let settings = PoolSettings {
        max_connections: 7,
        ..PoolSettings::default()
    };
    let big = TestDb::pooled_with(&settings).await;
    assert_eq!(big.pool().options().get_max_connections(), 7);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn a_queued_lease_that_waits_longer_gets_the_next_free_database_first() {
    // A queue key of this test only (not the set's lease queue): the queue is shared by nobody else.
    let queue_key =
        i32::from_be_bytes((0x4000_0000 | (std::process::id() & 0x3FFF_FFFF)).to_be_bytes());
    let order = std::sync::Arc::new(std::sync::Mutex::new(Vec::<&'static str>::new()));
    let holder = TestDb::pooled_slot(SLOT, false).await;
    let waiter = |who: &'static str| {
        let order = order.clone();
        tokio::spawn(async move {
            let db = TestDb::pooled_slot_queued(SLOT, queue_key).await;
            order.lock().unwrap().push(who);
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            drop(db);
        })
    };
    let first = waiter("first");
    // the first waiter has waited long (an unqueued poller would pause its longest by now)
    tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    let second = waiter("second");
    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    assert!(
        order.lock().unwrap().is_empty(),
        "vacuum guard: nobody gets the held database"
    );
    // What makes the order certain rather than likely (G-Q-51): the first waiter holds the queue
    // while it polls, and the second is blocked on the queue, so it cannot poll at all until the
    // first has its lease. Without the queue both would poll and either could win the handoff.
    assert_eq!(
        queue_lock_holders(queue_key).await,
        (1, 1),
        "one waiter holds the lease queue, the other waits for it"
    );
    drop(holder);
    first.await.unwrap();
    second.await.unwrap();
    assert_eq!(*order.lock().unwrap(), vec!["first", "second"]);
}

/// The sessions on lease queue `key`: (granted, waiting).
async fn queue_lock_holders(key: i32) -> (i64, i64) {
    let mut conn = admin_options().connect().await.unwrap();
    let counts: (i64, i64) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE granted), count(*) FILTER (WHERE NOT granted) FROM pg_locks \
             WHERE locktype = 'advisory' AND classid = $1::int::oid AND objid = $2::int::oid AND objsubid = 2",
    )
    .bind(QUEUE_LOCK_CLASS)
    .bind(key)
    .fetch_one(&mut conn)
    .await
    .unwrap();
    let _ = conn.close().await;
    counts
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_queued_lease_gives_up_at_its_wait_limit_while_still_in_the_queue() {
    // A queue key of this test only, other than the fairness test's.
    let queue_key =
        i32::from_be_bytes((0x2000_0000 | (std::process::id() & 0x1FFF_FFFF)).to_be_bytes());
    // Another session holds the queue for the whole test: the lease never gets past the queue.
    let mut holder = admin_options().connect().await.unwrap();
    sqlx::query("SELECT pg_advisory_lock($1, $2)")
        .bind(QUEUE_LOCK_CLASS)
        .bind(queue_key)
        .execute(&mut holder)
        .await
        .unwrap();
    assert_eq!(
        queue_lock_holders(queue_key).await,
        (1, 0),
        "vacuum guard: the queue is held"
    );
    let limit = std::time::Duration::from_secs(2);
    let started = std::time::Instant::now();
    let outcome = tokio::spawn(TestDb::pooled_slot_queued_within(SLOT, queue_key, limit)).await;
    let waited = started.elapsed();
    let message = match outcome {
        Ok(_) => panic!("the lease must not be granted while the queue is held"),
        Err(e) => {
            let payload = e.into_panic();
            payload
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| payload.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                .unwrap_or_default()
        }
    };
    assert_eq!(
        message,
        "cannot enter the lease queue: waited 2 s in the lease queue; it did not move"
    );
    assert!(
        waited >= limit,
        "gave up after {waited:?}, before the limit"
    );
    // the waiter left the queue with its session; the holder is alone again
    assert_eq!(queue_lock_holders(queue_key).await, (1, 0));
    let _ = holder.close().await;
}

#[tokio::test]
async fn a_pool_database_is_migrated_with_only_the_migrations_rows() {
    let db = TestDb::pooled().await;
    assert!(db.name().starts_with("rizeonline_pool_"), "{}", db.name());
    assert_eq!(
        schema_versions_match(db.pool()).await.unwrap(),
        SchemaStatus::UpToDate
    );
    // the seed rows of the migrations are there (vacuum guard), nothing else
    assert!(count(db.pool(), "SELECT count(*) FROM game.server_settings").await > 0);
    assert_eq!(
        count(db.pool(), "SELECT count(*) FROM content.build_info").await,
        0
    );
    // and another session sees the same database through the URL
    let other = ro_db::connect(db.url()).await.unwrap();
    assert!(count(&other, "SELECT count(*) FROM game.server_settings").await > 0);
    other.close().await;
}

#[tokio::test]
async fn a_lease_restores_rows_and_sequences_the_last_test_changed() {
    let key = unique_key("pool");
    let first = TestDb::pooled_slot(SLOT, false).await;
    let seeds = count(first.pool(), "SELECT count(*) FROM game.server_settings").await;
    assert!(
        seeds > 0,
        "vacuum guard: the migrations seed server_settings"
    );
    let sequence: String = sqlx::query_scalar(
        "SELECT quote_ident(schemaname) || '.' || quote_ident(sequencename) FROM pg_sequences WHERE schemaname = 'game' ORDER BY 1 LIMIT 1",
    )
    .fetch_one(first.pool())
    .await
    .unwrap();
    let next_before: i64 = sqlx::query_scalar("SELECT nextval($1::regclass)")
        .bind(&sequence)
        .fetch_one(first.pool())
        .await
        .unwrap();
    for _ in 0..5 {
        sqlx::query("SELECT nextval($1::regclass)")
            .bind(&sequence)
            .execute(first.pool())
            .await
            .unwrap();
    }
    put_setting(first.pool(), &key).await;
    sqlx::query("DELETE FROM game.server_settings WHERE key <> $1")
        .bind(&key)
        .execute(first.pool())
        .await
        .unwrap();
    assert_eq!(
        count(first.pool(), "SELECT count(*) FROM game.server_settings").await,
        1
    );
    let name = first.name().to_owned();
    let session = first.lease_session().unwrap();
    drop(first);
    assert!(
        !lease_session_lives(session, SLOT).await,
        "the lease ends with the handle"
    );

    let second = TestDb::pooled_slot(SLOT, false).await;
    assert_eq!(second.name(), name);
    assert_eq!(setting(second.pool(), &key).await, None);
    assert_eq!(
        count(second.pool(), "SELECT count(*) FROM game.server_settings").await,
        seeds
    );
    let next_after: i64 = sqlx::query_scalar("SELECT nextval($1::regclass)")
        .bind(&sequence)
        .fetch_one(second.pool())
        .await
        .unwrap();
    assert_eq!(
        next_after, next_before,
        "{sequence} is back where the migrations left it"
    );
}

#[tokio::test]
async fn a_lease_rebuilds_the_schema_the_last_test_changed() {
    let first = TestDb::pooled_slot(SLOT, false).await;
    sqlx::query("DROP TABLE game.server_settings")
        .execute(first.pool())
        .await
        .unwrap();
    sqlx::query("CREATE TABLE content.ro_test_extra (id int)")
        .execute(first.pool())
        .await
        .unwrap();
    drop(first);

    let second = TestDb::pooled_slot(SLOT, false).await;
    let exists = |table: &'static str| {
        let pool = second.pool().clone();
        async move {
            sqlx::query_scalar::<_, bool>("SELECT to_regclass($1) IS NOT NULL")
                .bind(table)
                .fetch_one(&pool)
                .await
                .unwrap()
        }
    };
    assert!(exists("game.server_settings").await);
    assert!(!exists("content.ro_test_extra").await);
    assert_eq!(
        schema_versions_match(second.pool()).await.unwrap(),
        SchemaStatus::UpToDate
    );
}

#[tokio::test]
async fn an_empty_pool_database_has_no_schemas_and_is_migrated_again_afterwards() {
    let empty = TestDb::pooled_slot(SLOT, true).await;
    let schemas = count(
        empty.pool(),
        "SELECT count(*) FROM pg_namespace WHERE nspname IN ('content', 'game')",
    )
    .await;
    assert_eq!(schemas, 0);
    assert_eq!(
        schema_versions_match(empty.pool()).await.unwrap(),
        SchemaStatus::Behind
    );
    drop(empty);
    let again = TestDb::pooled_slot(SLOT, false).await;
    assert_eq!(
        schema_versions_match(again.pool()).await.unwrap(),
        SchemaStatus::UpToDate
    );
}

#[test]
fn the_lease_ends_when_the_test_panics() {
    let (tx, rx) = mpsc::channel();
    let outcome = std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async move {
            let db = TestDb::pooled_slot(SLOT, false).await;
            tx.send((db.name().to_owned(), db.lease_session().unwrap()))
                .unwrap();
            panic!("simulated test failure");
        });
    })
    .join();
    assert!(
        outcome.is_err(),
        "vacuum guard: the inner test must have panicked"
    );
    let (name, session) = rx.recv().unwrap();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    assert!(
        !rt.block_on(lease_session_lives(session, SLOT)),
        "{name} is still leased"
    );
    assert!(
        rt.block_on(database_exists(&name)),
        "pool databases are never dropped"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn concurrent_leases_get_different_databases() {
    // Two, not more: the pool has POOL_SIZE (4) databases, and two runs of this test at once must
    // still find enough of them (a test holding several leases waits for the others, K109).
    // Both hold their lease until both have one (a barrier, not a sleep: under load the second
    // lease can take longer than any fixed pause, and the first would hand its database on).
    // Joined in the order they end (Task 29 review M-11): if one fails before the barrier, its
    // error ends the test at once, and dropping the set aborts the one waiting at the barrier.
    let both = std::sync::Arc::new(tokio::sync::Barrier::new(2));
    let mut tasks = tokio::task::JoinSet::new();
    for _ in 0..2 {
        let both = std::sync::Arc::clone(&both);
        tasks.spawn(async move {
            let db = TestDb::pooled().await;
            let status = schema_versions_match(db.pool()).await.unwrap();
            both.wait().await;
            (db.name().to_owned(), status)
        });
    }
    let mut names = Vec::new();
    while let Some(joined) = tasks.join_next().await {
        let (name, status) = joined.unwrap();
        assert_eq!(status, SchemaStatus::UpToDate, "{name}");
        names.push(name);
    }
    names.sort();
    names.dedup();
    assert_eq!(names.len(), 2, "each lease gets its own database");
}

// ---------------------------------------------------------------- sweep

/// An in-memory server for [`sweep_with`]: the databases with their marks, the locks other sessions
/// hold, the sessions connected to each database, and what was dropped.
#[derive(Default)]
struct Catalog {
    databases: BTreeMap<String, Option<String>>,
    held_elsewhere: BTreeSet<(i32, i32)>,
    held_by_sweep: BTreeSet<(i32, i32)>,
    sessions: BTreeMap<String, Vec<String>>,
    dropped: Vec<String>,
}

impl Catalog {
    fn with(databases: &[(&str, Option<String>)]) -> Self {
        Self {
            databases: databases
                .iter()
                .map(|(n, c)| ((*n).to_owned(), c.clone()))
                .collect(),
            ..Self::default()
        }
    }

    fn exists(&self, name: &str) -> bool {
        self.databases.contains_key(name)
    }
}

impl SweepCatalog for Catalog {
    async fn databases(&mut self) -> Result<Vec<(String, Option<String>)>, String> {
        Ok(self
            .databases
            .iter()
            .map(|(n, c)| (n.clone(), c.clone()))
            .collect())
    }

    async fn try_lock(&mut self, class: i32, key: i32) -> Result<bool, String> {
        let free = !self.held_elsewhere.contains(&(class, key));
        Ok(free && self.held_by_sweep.insert((class, key)))
    }

    async fn unlock(&mut self, class: i32, key: i32) -> Result<(), String> {
        assert!(
            self.held_by_sweep.remove(&(class, key)),
            "unlock of a lock not held"
        );
        Ok(())
    }

    async fn sessions(&mut self, name: &str) -> Result<Vec<String>, String> {
        Ok(self.sessions.get(name).cloned().unwrap_or_default())
    }

    async fn drop_database(&mut self, name: &str, force: bool) -> Result<(), String> {
        if !force && self.sessions.get(name).is_some_and(|s| !s.is_empty()) {
            return Err(format!("database {name} is being accessed by other users"));
        }
        self.databases.remove(name);
        self.dropped.push(name.to_owned());
        Ok(())
    }
}

const MINUTE: u64 = 60;
const HOUR: u64 = 3600;
/// The pretended clock of the in-memory sweeps.
const NOW: u64 = 1_800_000_000;
/// A migration set that is the "current" one of the in-memory sweeps.
const CURRENT: &str = "0123456789abcdef";

fn used(at: u64) -> Option<String> {
    Some(format!("ro-test last used {at}"))
}

fn everything(_: &str) -> bool {
    true
}

#[tokio::test]
async fn sweep_removes_only_stale_databases_that_the_test_owns_and_none_in_use() {
    // Old-scheme databases: one created 25 h ago, one 23 h ago, one with the prefix but not a
    // generated form. Two rollback databases of other migration sets, both unused for 25 hours;
    // `in_use` is protected by its lock, which another session holds, `unused` is not.
    let old = format!("rizeonline_test_{}_44_1000001", NOW - 25 * HOUR);
    let recent = format!("rizeonline_test_{}_44_2000001", NOW - 23 * HOUR);
    let foreign = "rizeonline_test_keep_44_1".to_owned();
    let unused_fp = "ffffffff00000044";
    let in_use_fp = "fffffffe00000044";
    let unused = tx_name(unused_fp);
    let in_use = tx_name(in_use_fp);
    let mut catalog = Catalog::with(&[
        (&old, None),
        (&recent, None),
        (&foreign, None),
        (&unused, used(NOW - 25 * HOUR)),
        (&in_use, used(NOW - 25 * HOUR)),
    ]);
    catalog
        .held_elsewhere
        .insert((TX_LOCK_CLASS, tx_lock_key(in_use_fp)));
    let mine = |name: &str| {
        name == old || name == recent || name == foreign || name == unused || name == in_use
    };

    let report = sweep_with(&mut catalog, NOW, CURRENT, &mine).await;

    let dropped: Vec<&String> = report
        .iter()
        .filter(|(_, o)| *o == SweepOutcome::Dropped)
        .map(|(n, _)| n)
        .collect();
    assert!(
        dropped.iter().all(|d| **d == old || **d == unused),
        "{dropped:?}"
    );
    // vacuum guard: `old` is stale only by the pretended clock, so this sweep dropped it
    assert!(dropped.contains(&&old), "{dropped:?}");
    let left: Vec<bool> = [&old, &recent, &foreign, &unused, &in_use]
        .iter()
        .map(|n| catalog.exists(n))
        .collect();
    assert_eq!(left, vec![false, true, true, false, true]);
    assert!(
        report.contains(&(in_use.clone(), SweepOutcome::Locked)),
        "{report:?}"
    );
    assert!(catalog.held_by_sweep.is_empty(), "every lock released");
}

#[tokio::test]
async fn sweep_keeps_another_set_used_within_half_an_hour_and_a_rollback_database_in_use() {
    // Two rollback databases of other migration sets: `recent` used 10 minutes ago, `old` 31
    // minutes ago (K109 as amended: the grace is 30 minutes). A session is connected to `old`
    // first, then an autovacuum worker, then nobody.
    let recent = tx_name("dddddddd00000044");
    let old = tx_name("eeeeeeee00000044");
    let mut catalog = Catalog::with(&[
        (&recent, used(NOW - 10 * MINUTE)),
        (&old, used(NOW - 31 * MINUTE)),
    ]);
    let mine = |n: &str| n == recent || n == old;
    catalog
        .sessions
        .insert(old.clone(), vec!["client backend".to_owned()]);

    let while_connected = sweep_with(&mut catalog, NOW, CURRENT, &mine).await;
    let kept = [catalog.exists(&recent), catalog.exists(&old)];
    assert_eq!(
        while_connected,
        [(
            old.clone(),
            SweepOutcome::InUse(vec!["client backend".to_owned()])
        )]
    );
    assert_eq!(kept, [true, true], "used 10 min ago / in use");

    catalog
        .sessions
        .insert(old.clone(), vec!["autovacuum worker".to_owned()]);
    let with_autovacuum = sweep_with(&mut catalog, NOW, CURRENT, &mine).await;
    assert_eq!(
        with_autovacuum,
        [(
            old.clone(),
            SweepOutcome::InUse(vec!["autovacuum worker".to_owned()])
        )],
        "kept for a moment, never cut off"
    );

    catalog.sessions.remove(&old);
    let after = sweep_with(&mut catalog, NOW, CURRENT, &mine).await;
    assert_eq!(after, [(old.clone(), SweepOutcome::Dropped)]);
    assert!(!catalog.exists(&old), "31 min ago, nobody connected");
    assert!(catalog.exists(&recent), "used 10 min ago");
    // a set's newest mark counts: a pool database of the `recent` set used 31 minutes ago stays
    let pool_of_recent = pool_name("dddddddd00000044", 1);
    catalog
        .databases
        .insert(pool_of_recent.clone(), used(NOW - 31 * MINUTE));
    let both = mine_or(&pool_of_recent, &recent);
    assert!(
        sweep_with(&mut catalog, NOW, CURRENT, &both)
            .await
            .is_empty()
    );
}

fn mine_or<'a>(a: &'a str, b: &'a str) -> impl Fn(&str) -> bool + Sync + 'a {
    move |n: &str| n == a || n == b
}

/// K130: a template database of the current migration set goes once it was not used for two hours,
/// one of another set after half an hour, only while the sweep holds its lock and never before its
/// first mark; a clone goes once a killed test can have left it (two hours).
#[tokio::test]
async fn sweep_drops_unused_templates_and_clones_a_killed_test_left() {
    let key = |n: u64| format!("{n:016x}");
    let stale = template_name(CURRENT, &key(1));
    let fresh = template_name(CURRENT, &key(2));
    let building = template_name(CURRENT, &key(3));
    let unmarked = template_name(CURRENT, &key(4));
    let other_set = template_name("aaaaaaaaaaaaaaaa", &key(5));
    let current_half_hour = template_name(CURRENT, &key(6));
    let old_clone = format!(
        "rizeonline_snap_{}_{}_44_0",
        key(1),
        NOW - CLONE_STALE_SECS - 1
    );
    let young_clone = format!("rizeonline_snap_{}_{}_44_1", key(2), NOW - HOUR);
    let mut catalog = Catalog::with(&[
        (&stale, used(NOW - TEMPLATE_GRACE_SECS - 1)),
        (&fresh, used(NOW - 10 * MINUTE)),
        (
            &building,
            Some(format!("ro-test building since {}", NOW - 3 * HOUR)),
        ),
        (&unmarked, None),
        (&other_set, used(NOW - 31 * MINUTE)),
        (&current_half_hour, used(NOW - 31 * MINUTE)),
        (&old_clone, None),
        (&young_clone, None),
    ]);
    // a build in progress holds its template's lock
    catalog
        .held_elsewhere
        .insert((TEMPLATE_LOCK_CLASS, template_lock_key(&key(3))));

    let report = sweep_with(&mut catalog, NOW, CURRENT, &everything).await;
    let outcome = |name: &str| {
        report
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, o)| o.clone())
    };
    assert_eq!(outcome(&stale), Some(SweepOutcome::Dropped));
    assert_eq!(outcome(&other_set), Some(SweepOutcome::Dropped));
    assert_eq!(outcome(&building), Some(SweepOutcome::Locked));
    assert_eq!(outcome(&old_clone), Some(SweepOutcome::Dropped));
    assert_eq!(outcome(&fresh), None, "used 10 min ago");
    assert_eq!(
        outcome(&current_half_hour),
        None,
        "the current set's template is kept for two hours"
    );
    assert_eq!(outcome(&unmarked), None, "being created");
    assert_eq!(outcome(&young_clone), None, "a test may still use it");
    assert_eq!(report.len(), 4, "{report:?}");
    assert!(catalog.held_by_sweep.is_empty(), "every lock released");
}

/// Holds the creation lock of rollback database `fingerprint` on a session of its own.
async fn hold_tx_lock(fingerprint: &str) -> sqlx::PgConnection {
    let mut conn = admin_options().connect().await.unwrap();
    sqlx::query("SELECT pg_advisory_lock($1, $2)")
        .bind(TX_LOCK_CLASS)
        .bind(tx_lock_key(fingerprint))
        .execute(&mut conn)
        .await
        .unwrap();
    conn
}

/// Waits until the server has ended every session connected to database `name` (a closed client
/// connection's backend exits a moment later); fails after 30 s.
async fn wait_until_no_session_on(name: &str) {
    let mut conn = admin_options().connect().await.unwrap();
    let started = std::time::Instant::now();
    loop {
        let sessions: i64 =
            sqlx::query_scalar("SELECT count(*) FROM pg_stat_activity WHERE datname = $1")
                .bind(name)
                .fetch_one(&mut conn)
                .await
                .unwrap();
        if sessions == 0 {
            break;
        }
        assert!(
            started.elapsed() < std::time::Duration::from_secs(30),
            "{name} still has {sessions} sessions"
        );
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let _ = conn.close().await;
}

/// The sweep on the server: it lists the database, keeps it while another session holds its lock
/// or is connected to it, and drops it once neither is true. One database (one `DROP DATABASE`):
/// the decisions themselves are the in-memory tests above. Its fingerprint starts with this
/// process id, so no concurrent test process shares its lock, and it is marked used now while this
/// test sweeps with a clock half an hour ahead: the sweeps of concurrent test processes (real
/// clock) never plan it, so they neither lock it nor drop it under this test.
#[tokio::test]
async fn the_server_sweep_honours_locks_and_sessions_and_drops() {
    let fingerprint = format!("{:08x}c0c0c0c0", std::process::id());
    let name = tx_name(&fingerprint);
    let mine = |n: &str| n == name;
    let guard = hold_tx_lock(&fingerprint).await;
    admin_exec(format!("CREATE DATABASE \"{name}\"")).await;
    admin_exec(format!(
        "COMMENT ON DATABASE \"{name}\" IS 'ro-test last used {}'",
        now()
    ))
    .await;
    // This test's clock: 31 minutes after the mark.
    let ahead = || now() + 31 * 60;

    let locked = sweep_stale_report(&admin_options(), ahead(), &mine).await;
    let session = admin_options().database(&name).connect().await.unwrap();
    guard.close().await.unwrap();
    let connected = sweep_stale_report(&admin_options(), ahead(), &mine).await;
    session.close().await.unwrap();
    // Gone once nobody is connected. An autovacuum worker may connect to the new database at any
    // moment (it then appears next to the test's session, or keeps it a round longer, or makes the
    // drop without FORCE fail): such rounds are retried, at most 60 s; anything else ends the loop.
    let autovacuum_only = |kinds: &[String]| kinds.iter().all(|k| k == "autovacuum worker");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    let mut rounds = Vec::new();
    let dropped = loop {
        wait_until_no_session_on(&name).await;
        let report = sweep_stale_report(&admin_options(), ahead(), &mine).await;
        let done = report == [(name.clone(), SweepOutcome::Dropped)];
        let transient = match &report[..] {
            [(_, SweepOutcome::InUse(kinds))] => autovacuum_only(kinds),
            [(_, SweepOutcome::Failed(e))] => e.contains("being accessed by other users"),
            _ => false,
        };
        rounds.push(report);
        if done || !transient || std::time::Instant::now() >= deadline {
            break done;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    };
    let left = database_exists(&name).await;
    // explicit cleanup first, so a failed assertion below does not leak
    admin_exec(format!("DROP DATABASE IF EXISTS \"{name}\" WITH (FORCE)")).await;

    assert_eq!(locked, [(name.clone(), SweepOutcome::Locked)]);
    match &connected[..] {
        [(n, SweepOutcome::InUse(kinds))] if *n == name => {
            assert!(kinds.contains(&"client backend".to_owned()), "{kinds:?}");
            let others: Vec<String> = kinds
                .iter()
                .filter(|k| *k != "client backend")
                .cloned()
                .collect();
            assert!(autovacuum_only(&others), "{kinds:?}");
        }
        other => panic!("kept for the connected session: {other:?}"),
    }
    assert!(dropped, "{rounds:?}");
    assert!(!left);
}

// ---------------------------------------------------------------- template databases (K130)

/// A template key unique to this process and `tag`.
fn test_key(tag: &str) -> String {
    let mut hash = KeyHasher::new();
    hash.feed(tag.as_bytes());
    hash.feed(&std::process::id().to_le_bytes());
    hash.feed(&now().to_le_bytes());
    hash.finish()
}

/// Whether template `name` exists, and whether it is marked a template (the ready mark).
async fn template_state(name: &str) -> Option<bool> {
    let mut conn = admin_options().connect().await.unwrap();
    let state: Option<bool> =
        sqlx::query_scalar("SELECT datistemplate FROM pg_database WHERE datname = $1")
            .bind(name)
            .fetch_optional(&mut conn)
            .await
            .unwrap();
    let _ = conn.close().await;
    state
}

/// The fill of the template tests: one row in a table of its own, the payload names the filler.
async fn fill_marker(pool: PgPool, payload: String) -> Result<String, String> {
    sqlx::raw_sql(
        "CREATE TABLE game.ro_template_marker (filled_by text NOT NULL); \
         INSERT INTO game.ro_template_marker VALUES ('fill')",
    )
    .execute(&pool)
    .await
    .map_err(|e| e.to_string())?;
    Ok(payload)
}

/// Clones the ready template `template` of `key` twice (its fill must not run again) and returns
/// the payload, the marker rows of the first clone, those of the second after the first wrote one,
/// whether the template takes connections, and whether the first clone is left once its handle went.
async fn clone_twice(key: &str, template: &str) -> (String, i64, i64, bool, bool) {
    let (first, payload) =
        TestDb::from_template(key, |_| async { Err("built again".to_owned()) }).await;
    let first_name = first.name().to_owned();
    let rows = count(first.pool(), "SELECT count(*) FROM game.ro_template_marker").await;
    sqlx::query("INSERT INTO game.ro_template_marker VALUES ('test')")
        .execute(first.pool())
        .await
        .unwrap();
    let (second, _) = TestDb::from_template(key, |_| async { Err("built again".to_owned()) }).await;
    let second_rows = count(
        second.pool(),
        "SELECT count(*) FROM game.ro_template_marker",
    )
    .await;
    let mut conn = admin_options().connect().await.unwrap();
    let allows: bool =
        sqlx::query_scalar("SELECT datallowconn FROM pg_database WHERE datname = $1")
            .bind(template)
            .fetch_one(&mut conn)
            .await
            .unwrap();
    let _ = conn.close().await;
    drop(first);
    let first_left = database_exists(&first_name).await;
    drop(second);
    (payload, rows, second_rows, allows, first_left)
}

/// A build whose fill fails leaves no ready template; the next caller builds it again.
#[test]
fn a_failed_import_leaves_no_ready_template() {
    let key = test_key("failed");
    let template = template_name(&current_fingerprint(), &key);
    let thread_key = key.clone();
    let failed = std::thread::spawn(move || {
        tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(async move {
                let _ = TestDb::from_template(&thread_key, |pool| async move {
                    fill_marker(pool, String::new()).await?;
                    Err("the import failed".to_owned())
                })
                .await;
            });
    })
    .join();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let after_failure = runtime.block_on(template_state(&template));
    let (payload, rows) = runtime.block_on(async {
        let (db, payload) =
            TestDb::from_template(&key, |pool| fill_marker(pool, "second".to_owned())).await;
        let rows = count(db.pool(), "SELECT count(*) FROM game.ro_template_marker").await;
        (payload, rows)
    });
    runtime
        .block_on(drop_database(&admin_options(), &template))
        .unwrap();

    assert!(failed.is_err(), "a failed build fails the test");
    assert_ne!(
        after_failure,
        Some(true),
        "no ready template after a failure"
    );
    assert_eq!(payload, "second", "built again");
    assert_eq!(rows, 1);
}

/// Review I2: a fill that panics leaves its database behind unmarked (not ready); the next caller
/// drops that leftover (`template_ready`) and builds again, and only that build marks the database
/// a template.
#[test]
fn a_panicking_fill_leaves_an_unready_database_that_the_next_build_replaces() {
    let key = test_key("panicked");
    let template = template_name(&current_fingerprint(), &key);
    let thread_key = key.clone();
    let panicked = std::thread::spawn(move || {
        tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(async move {
                let _ = TestDb::from_template(&thread_key, |pool| async move {
                    fill_marker(pool, "left behind".to_owned()).await?;
                    panic!("the import panicked");
                })
                .await;
            });
    })
    .join();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let after_panic = runtime.block_on(template_state(&template));
    let (payload, rows) = runtime.block_on(async {
        let (db, payload) =
            TestDb::from_template(&key, |pool| fill_marker(pool, "rebuilt".to_owned())).await;
        let rows = count(db.pool(), "SELECT count(*) FROM game.ro_template_marker").await;
        (payload, rows)
    });
    let ready = runtime.block_on(template_state(&template));
    runtime
        .block_on(drop_database(&admin_options(), &template))
        .unwrap();

    assert!(panicked.is_err(), "the panic reaches the test");
    assert_eq!(after_panic, Some(false), "left behind, not ready");
    assert_eq!(payload, "rebuilt", "built again");
    assert_eq!(rows, 1, "a fresh build: the leftover went");
    assert_eq!(ready, Some(true), "ready only after the complete build");
}

/// Environment of the child processes of [`two_processes_build_one_template`]: the key they clone.
const HELPER_KEY: &str = "RO_TEST_TEMPLATE_HELPER_KEY";

/// The `application_name` of the two child processes' sessions (their `RO_TEST_DB_URL` carries it),
/// so the builder can see the other child wait for the template lock.
fn child_application(key: &str) -> String {
    format!("ro-template-{key}")
}

/// The builder's fill waits (at most 60 s) until a session of the other child polls the template
/// lock: its last statement is the lock attempt and it is idle between attempts. Fails if it never
/// does, so the test always has the two processes contend (review M3).
async fn wait_for_the_other_child(pool: &PgPool, key: &str) -> Result<(), String> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    loop {
        let polling: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_stat_activity WHERE application_name = $1 \
             AND query = 'SELECT pg_try_advisory_lock($1, $2)' AND state = 'idle'",
        )
        .bind(child_application(key))
        .fetch_one(pool)
        .await
        .map_err(|e| e.to_string())?;
        if polling > 0 {
            return Ok(());
        }
        if std::time::Instant::now() >= deadline {
            return Err("the other process never waited for the template lock".to_owned());
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
}

/// The child part of [`two_processes_build_one_template`]: clones the template of `key` (the
/// builder's fill waits until it sees the other child wait for the template lock, so the two
/// processes always contend) and prints whether its fill ran and the payload.
#[allow(clippy::print_stdout, reason = "the parent process reads it")]
fn clone_as_child(key: &str) {
    let filled = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = filled.clone();
    tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(async move {
            let (db, payload) = TestDb::from_template(key, |pool| async move {
                flag.store(true, std::sync::atomic::Ordering::SeqCst);
                wait_for_the_other_child(&pool, key).await?;
                fill_marker(pool, format!("built by {}", std::process::id())).await
            })
            .await;
            println!(
                "helper filled={} payload={payload}",
                filled.load(std::sync::atomic::Ordering::SeqCst)
            );
            drop(db);
        });
}

/// K130: two concurrent processes that need the same template build it once; both get clones of
/// that one build, and so does this process twice more (a clone is a copy and its own, and goes
/// with its handle). The test starts itself twice as the two processes (with [`HELPER_KEY`] set).
#[test]
fn two_processes_build_one_template() {
    if let Ok(key) = std::env::var(HELPER_KEY) {
        clone_as_child(&key);
        return;
    }
    let key = test_key("processes");
    let template = template_name(&current_fingerprint(), &key);
    // The children's sessions carry an application name of their own (see clone_as_child).
    let _ = admin_options(); // loads a .env into the environment
    let url = std::env::var("RO_TEST_DB_URL").unwrap();
    let separator = if url.contains('?') { '&' } else { '?' };
    let child_url = format!(
        "{url}{separator}application_name={}",
        child_application(&key)
    );
    let spawn = || {
        std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "two_processes_build_one_template", "--nocapture"])
            .env(HELPER_KEY, &key)
            .env("RO_TEST_DB_URL", &child_url)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap()
    };
    let children = [spawn(), spawn()];
    let outputs: Vec<std::process::Output> = children
        .into_iter()
        .map(|c| c.wait_with_output().unwrap())
        .collect();
    // The same template, cloned twice more by this process: a clone is a copy of the one build.
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let all_succeeded = outputs.iter().all(|o| o.status.success());
    let clones = all_succeeded.then(|| runtime.block_on(clone_twice(&key, &template)));
    runtime
        .block_on(drop_database(&admin_options(), &template))
        .unwrap();

    let lines: Vec<String> = outputs
        .iter()
        .map(|o| {
            let out = String::from_utf8_lossy(&o.stdout).into_owned();
            assert!(
                o.status.success(),
                "{out} {}",
                String::from_utf8_lossy(&o.stderr)
            );
            out.lines()
                .find(|l| l.starts_with("helper "))
                .unwrap_or_else(|| panic!("no helper line: {out}"))
                .to_owned()
        })
        .collect();
    let filled = lines.iter().filter(|l| l.contains("filled=true")).count();
    assert_eq!(filled, 1, "one build: {lines:?}");
    let payloads: BTreeSet<&str> = lines
        .iter()
        .map(|l| l.split_once("payload=").unwrap().1)
        .collect();
    assert_eq!(
        payloads.len(),
        1,
        "both clones are of that build: {lines:?}"
    );
    // A clone holds what the fill wrote and the build's payload, is the test's own (a second clone
    // does not see the first one's writes) and goes with its handle; the template takes no
    // connections.
    let (payload, rows, second_rows, allows, first_left) = clones.unwrap();
    assert!(payloads.contains(payload.as_str()), "{payload}");
    assert_eq!(rows, 1);
    assert_eq!(second_rows, 1, "the first clone's write is its own");
    assert!(!allows, "a ready template takes no connections");
    assert!(!first_left, "the clone goes with its handle");
}

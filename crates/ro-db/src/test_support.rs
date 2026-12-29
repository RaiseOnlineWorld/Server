//! Test databases (feature `test-support`, off by default), the way Laravel's `RefreshDatabase`
//! works (decision K100). No test creates or drops a database: every `DROP DATABASE` makes
//! PostgreSQL run an immediate checkpoint of the whole cluster, which was the main load of the test
//! runs.
//!
//! Two kinds of [`TestDb`], both on the server named by `RO_TEST_DB_URL`:
//!
//! - [`TestDb::tx`] (rollback mode): one persistent, migrated database `rizeonline_tx_<fingerprint>`
//!   shared by every test. The test's pool holds ONE connection that opened a transaction before
//!   the test got it; code under test that calls `pool.begin()` gets a savepoint, its `commit` only
//!   releases the savepoint, and the outer transaction is rolled back when the `TestDb` is dropped
//!   (its session is ended). For tests whose code neither needs real commits nor other sessions:
//!   - no `migrate_all`, no import, no advisory or table locks, no `SET TRANSACTION`, no second pool
//!     or URL;
//!   - no raw `COMMIT`/`END`/`ROLLBACK` (e.g. a `"BEGIN; ...; COMMIT;"` batch through
//!     `sqlx::raw_sql`): it ends the outer transaction and would commit into the shared database.
//!     `Drop` detects it (the session is `idle` instead of `idle in transaction`), marks the
//!     database invalid so the next `TestDb::tx()` drops and rebuilds it, and fails the test;
//!   - a statement that is expected to fail aborts the outer transaction, so it is allowed only
//!     inside a `pool.begin()` of the code under test (rolled back to its savepoint) or as the
//!     test's last database statement (as `repo_account.rs` `readable_password_cannot_be_stored`
//!     does); `PgAccountRepo::create`, a plain `INSERT`, is not wrapped, so a test that expects its
//!     unique violation and goes on needs a pooled database;
//!   - sequences are not transactional: identity values the test draws are not rolled back, so a
//!     rollback-mode test never asserts absolute ids;
//!   - tests that insert the same unique key wait for each other's rollback (one shared database).
//! - [`TestDb::pooled`] / [`TestDb::pooled_empty`]: a leased database of a small pool
//!   `rizeonline_pool_<fingerprint>_<n>` (`n < POOL_SIZE`) that is never dropped. Its lease is a
//!   session advisory lock on the admin database, so the queue slots and the nextest processes never
//!   share one; a lease polls all databases with a growing pause (never a blocking wait on one).
//!   At the start of a lease the database is put back into the baseline state: if a test changed
//!   its schema (event triggers, enabled also in replica mode, record any DDL outside temporary
//!   schemas) the `content` and `game` schemas are dropped and migrated again; if it only changed
//!   data, the tables that hold rows are truncated (`RESTART IDENTITY CASCADE`) and the rows and
//!   sequence values the migrations left are restored from a snapshot taken right after migrating.
//!   A `pooled_empty` lease just drops the two schemas (the next lease rebuilds), for tests of the
//!   migrations and of the boot.
//!
//! Heavy slots: building or dropping the schema holds thousands of locks in one transaction (the
//! baseline about 2,000, dropping it about 4,000) and Postgres has one lock table for all sessions,
//! so such work (a rebuild, the first `TestDb::tx()` of a migration set, every `pooled_empty`
//! lease for its whole life, or until it calls [`TestDb::release_heavy_slot`] once its schema work
//! is over) needs one of [`HEAVY_SLOTS`] server-wide slots, taken by polling. A
//! process that holds a slot for a `pooled_empty` lease and asks for another one would wait for
//! itself; that panics instead. So a test takes `TestDb::tx()`/`pooled()` before `pooled_empty()`
//! and holds one `pooled_empty()` at a time. A DB test that still hangs is killed by nextest
//! (`slow-timeout` of the `db-tests` group in `.config/nextest.toml`).
//!
//! The fingerprint (a hash of the embedded migration set) keys both kinds, so branches with
//! different migrations never share a database. The role in `RO_TEST_DB_URL` must be a superuser
//! (event triggers, `session_replication_role`); without that a pool database is rebuilt at every
//! lease (slower, still correct; a warning is printed once per process).
//!
//! `RO_TEST_DB_URL` is read from the environment, falling back to a `.env` found by searching
//! upwards from the working directory (real environment variables win). If it is missing the test
//! FAILS with a message; it is never skipped (R-TEST-2). The database named in the URL
//! (`rizeonline_test`) must exist; it is only used for `CREATE DATABASE`, the leases and the sweep.
//!
//! Cleanup: the first `TestDb` of a process sweeps once (one `pg_database` scan): databases of the
//! per-test scheme used before K100 (`rizeonline_test_<secs>_<pid>_<n>`, `rizeonline_tmpl_…`,
//! `rizeonline_trash_…`) older than 24 hours, and the rollback and pool databases of other
//! migration sets not used for [`OTHER_SET_GRACE_SECS`] (30 minutes, K109 as amended; the mark is
//! refreshed on every use), each only while the sweep holds its lock: the lease of a pool
//! database, the creation lock of a rollback database. A rollback database is also kept while any
//! session is connected to it and is dropped without `FORCE`: [`TestDb::tx`] connects its pool
//! while it holds the creation lock, so a rollback database in use by a test of another branch
//! never goes away under it. Only names matching the generated patterns exactly are ever dropped.
//!
//! Lease queue: a pool lease (not [`TestDb::pooled_slot`]) first takes the set's lease queue lock
//! ([`QUEUE_LOCK_CLASS`]) with a blocking wait, so concurrent runs of the same migration set are
//! served in order instead of the most frequent poller winning every free database. The queue, the
//! pool database and the heavy slot of one lease share one wait limit (`POLL_LIMIT_SECS`).
//!
//! Snapshot templates (decision K130, amending K100/K109): a test that needs a database filled by
//! an expensive step (the import of the real build snapshot) takes [`TestDb::from_template`]. The
//! first such test of a migration set and template key builds the template database
//! `rizeonline_tpl_<fingerprint>_<key>` once (migrated, then filled by the caller's step, under the
//! template's advisory lock, [`TEMPLATE_LOCK_CLASS`], so concurrent processes build it once); every
//! test then gets its own clone `rizeonline_snap_<key>_<secs>_<pid>_<n>` (`CREATE DATABASE ...
//! TEMPLATE`, seconds), dropped when the handle goes. The build marks the database a template
//! (`IS_TEMPLATE`) as its very last step, which is the ready mark: a failed or interrupted build
//! never looks ready and is dropped and built again by the next test. A template takes no
//! connections once ready. The sweep drops a template of the current migration set unused for
//! [`TEMPLATE_GRACE_SECS`] and one of another set unused for [`OTHER_SET_GRACE_SECS`] (only while it
//! holds its lock), and a clone a killed test left behind once it is [`CLONE_STALE_SECS`] old.
//!
//! The sweep's server side is the [`SweepCatalog`] trait: [`sweep_stale_report`] runs [`sweep_with`]
//! on the server, the tests of this module run it on an in-memory catalog (deterministic, no
//! `CREATE`/`DROP DATABASE`).
#![allow(
    clippy::panic,
    reason = "a test helper must fail loudly, never skip (R-TEST-2)"
)]

use std::future::Future;
use std::str::FromStr;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{ConnectOptions, Connection, PgConnection, PgPool};

use crate::migrate::{MigrationId, embedded_migrations};
use crate::{PoolSettings, connect_with, migrate_all};

const LEGACY_PREFIX: &str = "rizeonline_test_";
const LEGACY_TEMPLATE_PREFIX: &str = "rizeonline_tmpl_";
const LEGACY_TRASH_PREFIX: &str = "rizeonline_trash_";
const TX_PREFIX: &str = "rizeonline_tx_";
const POOL_PREFIX: &str = "rizeonline_pool_";
const TEMPLATE_PREFIX: &str = "rizeonline_tpl_";
const CLONE_PREFIX: &str = "rizeonline_snap_";
/// Hex digits of a migration-set fingerprint (a 64-bit hash).
const FINGERPRINT_LEN: usize = 16;
/// Pool size of a [`TestDb`]. Small on purpose: nextest runs many DB tests at once (and several CI
/// runs side by side), and Postgres has a fixed `max_connections`. A test that needs more passes
/// explicit options to [`TestDb::pooled_with`].
pub const TEST_POOL_MAX_CONNECTIONS: u32 = 4;
/// Databases in the pool per migration set (decision K109: one rollback database plus a small pool).
/// One nextest run has at most 4 DB tests at once (`db-tests` group in `.config/nextest.toml`), one
/// lease each; concurrent runs of the same migration set wait for a free database (leases poll).
/// Prefer [`TestDb::tx`] wherever a test needs no commit.
pub const POOL_SIZE: u32 = 4;
/// Advisory lock classes on the admin database (two-key form): the lease of a pool database, and
/// the creation of a rollback database.
pub const POOL_LOCK_CLASS: i32 = 0x524F_504C; // "ROPL"
pub const TX_LOCK_CLASS: i32 = 0x524F_5458; // "ROTX"
/// Advisory lock class of the lease queue of a migration set (key [`lease_queue_key`]): a pool lease
/// waits for it with a blocking lock (Postgres grants it in request order), polls the pool databases
/// while it holds it and releases it once it has one, so waiting leases are served first come, first
/// served (K109: a pool of 4 shared by three queue slots).
pub const QUEUE_LOCK_CLASS: i32 = 0x524F_5051; // "ROPQ"
/// Advisory lock class of the heavy slots ([`lease_heavy`]).
pub const HEAVY_LOCK_CLASS: i32 = 0x524F_4844; // "ROHD"
/// Advisory lock class of a template database (key [`template_lock_key`]): held while the template
/// is built, while a clone of it is created and while the sweep drops it (K130).
pub const TEMPLATE_LOCK_CLASS: i32 = 0x524F_5450; // "ROTP"
/// How many schema builds or drops (thousands of locks each) may run at once on the server.
pub const HEAVY_SLOTS: i32 = 2;
/// Databases of the old per-test scheme created longer ago than this are swept.
const STALE_AFTER_SECS: u64 = 24 * 60 * 60;
/// Decision K109 (amended 2026-12-09): the databases of another migration set are swept once the
/// set was not used for this long (the newest last-use mark of its databases). Two branches with
/// different migrations that run at the same time therefore never drop each other's databases,
/// and an unused set is gone after half an hour at the latest. The mark is refreshed on every
/// `TestDb::tx()` and every lease ([`mark_used`]).
pub const OTHER_SET_GRACE_SECS: u64 = 30 * 60;
/// Decision K130 (controller ruling 2026-12-11): a template database of the current migration set
/// not used for this long is swept, so consecutive CI runs reuse it; a template of another set goes
/// after [`OTHER_SET_GRACE_SECS`]. Its key names the test binary, so a rebuilt binary leaves the
/// template of the old one unused; the mark is refreshed on every clone.
pub const TEMPLATE_GRACE_SECS: u64 = 2 * 60 * 60;
/// A clone that a killed test left behind is swept once it is this old (nextest ends a DB test
/// after 40 minutes, so no live test has a clone this old).
pub const CLONE_STALE_SECS: u64 = 2 * 60 * 60;
/// Clones this process created, for unique clone names.
static CLONES: AtomicU32 = AtomicU32::new(0);
/// Set by the first `TestDb` of the process, which runs the sweep.
static SWEPT: AtomicBool = AtomicBool::new(false);
/// Set while a `pooled_empty` lease of this process holds a heavy slot: any further heavy request
/// of the process would wait for itself, so it panics instead.
static EMPTY_LEASE_HELD: AtomicBool = AtomicBool::new(false);
/// The "not a superuser" warning is printed once per process.
static UNTRACKED_REPORTED: AtomicBool = AtomicBool::new(false);
/// Back-off of the polling lock waits (first and longest pause), and how long they wait at most.
/// The longest pause is short: a waiter that polls rarely loses every free database to newcomers
/// (pool leases are queued as well, [`QUEUE_LOCK_CLASS`]). The limit bounds all the waits of one
/// pool lease together (the lease queue, the pool database, the heavy slot; [`WaitLimit`]), so a
/// long wait ends with its message before nextest's 40-minute kill (`.config/nextest.toml`).
const POLL_FIRST_MS: u64 = 50;
const POLL_LONGEST_MS: u64 = 200;
const POLL_LIMIT_SECS: u64 = 30 * 60;
/// `lock_not_available`: the SQLSTATE of a lock wait cut by `lock_timeout`.
const LOCK_NOT_AVAILABLE: &str = "55P03";

// ---------------------------------------------------------------- names and fingerprint

/// `<digits>_<digits>_<digits>`.
fn three_numbers(rest: &str) -> bool {
    let parts: Vec<&str> = rest.split('_').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

fn is_fingerprint(text: &str) -> bool {
    text.len() == FINGERPRINT_LEN
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// `true` for the names of the per-test scheme used before K100: `rizeonline_test_<d>_<d>_<d>`.
pub fn is_generated_name(name: &str) -> bool {
    name.strip_prefix(LEGACY_PREFIX).is_some_and(three_numbers)
}

/// Creation time of a database of the old scheme (test, trash or template name), if it is one.
fn legacy_created_at(name: &str) -> Option<u64> {
    let secs = if let Some(rest) = name
        .strip_prefix(LEGACY_PREFIX)
        .or_else(|| name.strip_prefix(LEGACY_TRASH_PREFIX))
    {
        if !three_numbers(rest) {
            return None;
        }
        rest.split('_').next()?
    } else {
        let (fingerprint, secs) = name.strip_prefix(LEGACY_TEMPLATE_PREFIX)?.split_once('_')?;
        if !is_fingerprint(fingerprint) || !secs.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        secs
    };
    secs.parse().ok()
}

/// `rizeonline_tx_<fingerprint>`.
pub fn tx_name(fingerprint: &str) -> String {
    format!("{TX_PREFIX}{fingerprint}")
}

/// `rizeonline_pool_<fingerprint>_<n>`.
pub fn pool_name(fingerprint: &str, n: u32) -> String {
    format!("{POOL_PREFIX}{fingerprint}_{n}")
}

/// The fingerprint in a rollback or pool database name; `None` for every other name.
fn fingerprint_of(name: &str) -> Option<&str> {
    if let Some(fingerprint) = name.strip_prefix(TX_PREFIX) {
        return is_fingerprint(fingerprint).then_some(fingerprint);
    }
    let (fingerprint, n) = name.strip_prefix(POOL_PREFIX)?.split_once('_')?;
    (is_fingerprint(fingerprint) && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        .then_some(fingerprint)
}

/// `rizeonline_tpl_<fingerprint>_<key>`: the template database of key `key` (16 hex digits, see
/// [`KeyHasher`]) for migration set `fingerprint` (K130).
pub fn template_name(fingerprint: &str, key: &str) -> String {
    format!("{TEMPLATE_PREFIX}{fingerprint}_{key}")
}

/// The fingerprint and the key in a template name.
fn template_parts(name: &str) -> Option<(&str, &str)> {
    let (fingerprint, key) = name.strip_prefix(TEMPLATE_PREFIX)?.split_once('_')?;
    (is_fingerprint(fingerprint) && is_fingerprint(key)).then_some((fingerprint, key))
}

/// `rizeonline_snap_<key>_<created secs>_<pid>_<n>`: a clone of a template (K130).
fn clone_name(key: &str, created: u64, pid: u32, n: u32) -> String {
    format!("{CLONE_PREFIX}{key}_{created}_{pid}_{n}")
}

/// Creation time of a clone, from its name.
fn clone_created_at(name: &str) -> Option<u64> {
    let (key, rest) = name.strip_prefix(CLONE_PREFIX)?.split_once('_')?;
    if !is_fingerprint(key) || !three_numbers(rest) {
        return None;
    }
    rest.split('_').next()?.parse().ok()
}

/// Second key of the lock (class [`TEMPLATE_LOCK_CLASS`]) of the template of key `key`: its 64 bits
/// folded into 32 (two keys that fold alike only share a lock: more waiting, never a wrong result).
pub fn template_lock_key(key: &str) -> i32 {
    let bits = u64::from_str_radix(key, 16).unwrap_or(0);
    let folded = (bits >> 32) ^ (bits & u64::from(u32::MAX));
    i32::from_be_bytes(u32::try_from(folded).unwrap_or(0).to_be_bytes())
}

/// `true` for every name this module ever generated (old scheme, rollback, pool, template and clone
/// databases).
pub fn is_droppable_name(name: &str) -> bool {
    legacy_created_at(name).is_some()
        || fingerprint_of(name).is_some()
        || template_parts(name).is_some()
        || clone_created_at(name).is_some()
}

/// FNV-1a (64 bit) over length-prefixed fields, so that no two different field lists feed the same
/// bytes. Stable across Rust releases, unlike `DefaultHasher`. Keys the migration sets and the
/// template databases ([`TestDb::from_template`]).
#[derive(Debug, Clone)]
pub struct KeyHasher(u64);

impl Default for KeyHasher {
    fn default() -> Self {
        Self::new()
    }
}

impl KeyHasher {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;

    pub fn new() -> Self {
        Self(Self::OFFSET)
    }

    /// Feeds one field (its length first).
    pub fn feed(&mut self, bytes: &[u8]) {
        let len = u64::try_from(bytes.len()).unwrap_or(u64::MAX).to_le_bytes();
        for b in len.iter().chain(bytes) {
            self.0 ^= u64::from(*b);
            self.0 = self.0.wrapping_mul(Self::PRIME);
        }
    }

    /// The hash as 16 lowercase hex digits.
    pub fn finish(&self) -> String {
        format!("{:016x}", self.0)
    }
}

/// [`KeyHasher`] over every field of every migration.
fn fingerprint(migrations: &[MigrationId]) -> String {
    let mut hash = KeyHasher::new();
    for (schema, version, description, checksum) in migrations {
        hash.feed(schema.as_bytes());
        hash.feed(&version.to_le_bytes()[..]);
        hash.feed(description.as_bytes());
        hash.feed(checksum);
    }
    hash.finish()
}

/// Fingerprint of the migration set embedded in this build.
pub fn current_fingerprint() -> String {
    static FINGERPRINT: OnceLock<String> = OnceLock::new();
    FINGERPRINT
        .get_or_init(|| fingerprint(&embedded_migrations()))
        .clone()
}

/// Second advisory-lock key for `class`: the first 32 bits of the fingerprint plus `n`. Two
/// fingerprints that share those bits only share locks (more waiting, never a wrong result).
fn lock_key(fingerprint: &str, n: u32) -> i32 {
    let high = fingerprint
        .get(..8)
        .and_then(|h| u32::from_str_radix(h, 16).ok())
        .unwrap_or(0);
    i32::from_be_bytes(high.wrapping_add(n).to_be_bytes())
}

/// The advisory lock `(class, key)` that leases pool database `n` of the current migration set.
pub fn pool_lease_key(n: u32) -> (i32, i32) {
    (POOL_LOCK_CLASS, lock_key(&current_fingerprint(), n))
}

/// The lease queue key (class [`QUEUE_LOCK_CLASS`]) of the current migration set.
pub fn lease_queue_key() -> i32 {
    lock_key(&current_fingerprint(), 0)
}

/// Second key of the creation lock (class [`TX_LOCK_CLASS`]) of rollback database `fingerprint`;
/// the sweep drops a rollback database only while it holds this lock.
pub fn tx_lock_key(fingerprint: &str) -> i32 {
    lock_key(fingerprint, 0)
}

/// What a database's last-use mark says, from its `COMMENT ON DATABASE` text.
fn last_used(comment: Option<&str>) -> Option<u64> {
    comment?.strip_prefix("ro-test last used ")?.parse().ok()
}

/// The age mark of a database for the sweep: its last use, or when its building started (a
/// database is marked "building" right after `CREATE DATABASE`, before it is migrated).
fn marked_at(comment: Option<&str>) -> Option<u64> {
    let comment = comment?;
    last_used(Some(comment)).or_else(|| {
        comment
            .strip_prefix("ro-test building since ")?
            .parse()
            .ok()
    })
}

/// Creates a database and marks it as being built at once; an unmarked database is never swept, so
/// a database another branch is creating right now is safe.
async fn create_marked(conn: &mut PgConnection, name: &str) -> Result<(), String> {
    // The name is generated (lowercase hex, digits, underscores), so quoting it is sufficient.
    exec(conn, format!("CREATE DATABASE \"{name}\"")).await?;
    exec(
        conn,
        format!(
            "COMMENT ON DATABASE \"{name}\" IS 'ro-test building since {}'",
            now_secs()
        ),
    )
    .await?;
    exec(
        conn,
        format!("ALTER DATABASE \"{name}\" SET synchronous_commit = off"),
    )
    .await
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

// ---------------------------------------------------------------- connection

/// Pure part of the `RO_TEST_DB_URL` lookup: absent or blank is an error, never a skip.
pub fn test_db_url_from(value: Option<String>) -> Result<String, String> {
    match value {
        Some(url) if !url.trim().is_empty() => Ok(url),
        _ => Err(concat!(
            "RO_TEST_DB_URL is not set. DB tests never skip. Copy .env.example to .env and fill in the ",
            "password (or export RO_TEST_DB_URL), and make sure the database in it exists."
        )
        .to_owned()),
    }
}

fn base_url() -> String {
    static DOTENV: OnceLock<()> = OnceLock::new();
    // A missing .env is fine: the variable may come from the real environment.
    DOTENV.get_or_init(|| {
        let _ = dotenvy::dotenv();
    });
    match test_db_url_from(std::env::var("RO_TEST_DB_URL").ok()) {
        Ok(url) => url,
        Err(message) => panic!("{message}"),
    }
}

/// Connection options of the server in `RO_TEST_DB_URL` (database `rizeonline_test`), used for
/// `CREATE DATABASE`, the leases and the sweep. Panics if the variable is missing.
pub fn admin_options() -> PgConnectOptions {
    match PgConnectOptions::from_str(&base_url()) {
        Ok(options) => options,
        Err(_) => panic!("RO_TEST_DB_URL is not a valid postgres URL"),
    }
}

/// `url` with its database name replaced. The result contains the password: do not log it.
fn with_database(url: &str, database: &str) -> String {
    let (base, query) = match url.split_once('?') {
        Some((b, q)) => (b, Some(q)),
        None => (url, None),
    };
    let authority_start = base.find("://").map_or(0, |i| i + 3);
    let cut = base[authority_start..]
        .find('/')
        .map_or(base.len(), |i| authority_start + i);
    let mut out = format!("{}/{database}", &base[..cut]);
    if let Some(q) = query {
        out.push('?');
        out.push_str(q);
    }
    out
}

async fn admin_connect(admin: &PgConnectOptions) -> PgConnection {
    match admin.connect().await {
        Ok(conn) => conn,
        // The message is sqlx's connect error, which carries no password.
        Err(e) => panic!("cannot connect to the server in RO_TEST_DB_URL: {e}"),
    }
}

async fn connect_url(url: &str) -> Result<PgConnection, String> {
    let options =
        PgConnectOptions::from_str(url).map_err(|_| "invalid test database URL".to_owned())?;
    options
        .connect()
        .await
        .map_err(|e| format!("cannot connect to a test database: {e}"))
}

/// Runs one statement on a connection; the error names the statement (no secrets in it).
async fn exec(conn: &mut PgConnection, sql: String) -> Result<(), String> {
    // runtime: test support (K81)
    sqlx::query(sqlx::AssertSqlSafe(sql.clone()))
        .execute(&mut *conn)
        .await
        .map(|_| ())
        .map_err(|e| format!("{sql}: {e}"))
}

async fn lock(
    conn: &mut PgConnection,
    sql: &'static str,
    class: i32,
    key: i32,
) -> Result<(), String> {
    // runtime: test support (K81)
    sqlx::query(sql)
        .bind(class)
        .bind(key)
        .execute(&mut *conn)
        .await
        .map(|_| ())
        .map_err(|e| format!("advisory lock ({sql}): {e}"))
}

async fn try_lock(conn: &mut PgConnection, class: i32, key: i32) -> Result<bool, String> {
    // runtime: test support (K81)
    sqlx::query_scalar::<_, bool>("SELECT pg_try_advisory_lock($1, $2)")
        .bind(class)
        .bind(key)
        .fetch_one(&mut *conn)
        .await
        .map_err(|e| format!("advisory lock: {e}"))
}

/// The end of one bounded wait, or of several waits that share one limit (the waits of a pool
/// lease, [`POLL_LIMIT_SECS`] together).
#[derive(Debug, Clone, Copy)]
struct WaitLimit {
    deadline: std::time::Instant,
    secs: u64,
}

impl WaitLimit {
    fn new(limit: std::time::Duration) -> Self {
        let now = std::time::Instant::now();
        Self {
            deadline: now.checked_add(limit).unwrap_or(now),
            secs: limit.as_secs(),
        }
    }

    /// [`POLL_LIMIT_SECS`] from now.
    fn standard() -> Self {
        Self::new(std::time::Duration::from_secs(POLL_LIMIT_SECS))
    }

    fn remaining(&self) -> std::time::Duration {
        self.deadline
            .saturating_duration_since(std::time::Instant::now())
    }
}

/// Takes the first free of `keys` (two-key advisory locks of `class`), polling all of them with a
/// growing pause instead of waiting on one fixed key (a fixed key may be held by this very
/// process). Returns the index of the key taken; fails once `limit` has passed.
async fn poll_lock(
    conn: &mut PgConnection,
    class: i32,
    keys: &[i32],
    what: &str,
    limit: &WaitLimit,
) -> Result<usize, String> {
    let mut pause = POLL_FIRST_MS;
    loop {
        for (i, key) in keys.iter().enumerate() {
            if try_lock(conn, class, *key).await? {
                return Ok(i);
            }
        }
        let remaining = limit.remaining();
        if remaining.is_zero() {
            return Err(format!(
                "{what}: every one still taken at the end of the {} s limit",
                limit.secs
            ));
        }
        tokio::time::sleep(std::time::Duration::from_millis(pause).min(remaining)).await;
        pause = (pause * 2).min(POLL_LONGEST_MS);
    }
}

/// Enters the lease queue `(QUEUE_LOCK_CLASS, key)`: a blocking wait, so Postgres grants it in
/// request order, cut by `lock_timeout` at the end of `limit` (G-Q-51: a blocking wait alone is not
/// bounded by the poll limit). The session's `lock_timeout` is back at 0 (none) afterwards, since
/// the lease keeps the session.
async fn enter_queue(conn: &mut PgConnection, key: i32, limit: &WaitLimit) -> Result<(), String> {
    // 0 would mean "no timeout": at least 1 ms.
    let timeout_ms = limit.remaining().as_millis().max(1);
    exec(conn, format!("SET lock_timeout = {timeout_ms}")).await?;
    // runtime: test support (K81)
    let entered = sqlx::query("SELECT pg_advisory_lock($1, $2)")
        .bind(QUEUE_LOCK_CLASS)
        .bind(key)
        .execute(&mut *conn)
        .await;
    let reset = exec(conn, "SET lock_timeout = 0".to_owned()).await;
    match entered {
        Ok(_) => reset,
        Err(sqlx::Error::Database(e)) if e.code().as_deref() == Some(LOCK_NOT_AVAILABLE) => {
            Err(format!(
                "waited {} s in the lease queue; it did not move",
                limit.secs
            ))
        }
        Err(e) => Err(format!("advisory lock (lease queue): {e}")),
    }
}

async fn database_exists(conn: &mut PgConnection, name: &str) -> Result<bool, String> {
    // runtime: test support (K81)
    sqlx::query_scalar::<_, bool>("SELECT EXISTS (SELECT 1 FROM pg_database WHERE datname = $1)")
        .bind(name)
        .fetch_one(&mut *conn)
        .await
        .map_err(|e| format!("cannot look up database {name}: {e}"))
}

/// The `COMMENT ON DATABASE` text of `name` (`None`: none, or no such database).
async fn comment_of(conn: &mut PgConnection, name: &str) -> Result<Option<String>, String> {
    // runtime: test support (K81)
    sqlx::query_scalar::<_, Option<String>>(
        "SELECT shobj_description(oid, 'pg_database') FROM pg_database WHERE datname = $1",
    )
    .bind(name)
    .fetch_optional(&mut *conn)
    .await
    .map(Option::flatten)
    .map_err(|e| format!("cannot read the mark of {name}: {e}"))
}

/// The last-use mark of `name` (`None`: no mark, or no such database).
async fn mark_of(conn: &mut PgConnection, name: &str) -> Result<Option<u64>, String> {
    Ok(last_used(comment_of(conn, name).await?.as_deref()))
}

/// Whether a rollback-mode session left its outer transaction, from its `pg_stat_activity.state`:
/// `idle` means no transaction is open any more (a raw `COMMIT`/`END`, or a `ROLLBACK`), so what the
/// test wrote before may be committed. Inside the transaction the state is `idle in transaction`
/// (or `... (aborted)`, or `active` while a statement runs).
pub fn outer_transaction_ended(state: Option<&str>) -> bool {
    state == Some("idle")
}

/// Mark of a rollback database whose outer transaction a test committed (a raw `COMMIT`/`END`).
const INVALID_MARK: &str = "ro-test invalid: a test committed in rollback mode";

/// Writes the last-use mark of `name` (the sweep of another migration set keeps a database used
/// within [`OTHER_SET_GRACE_SECS`]). Called on every use, always under the lock that serialises
/// the uses of `name` (creation lock of a rollback database, lease of a pool database): concurrent
/// `COMMENT ON DATABASE`s of one database fail with "tuple concurrently updated".
async fn mark_used(conn: &mut PgConnection, name: &str) -> Result<(), String> {
    let now = now_secs();
    // The name is generated (lowercase hex, digits, underscores), so quoting it is sufficient.
    exec(
        conn,
        format!("COMMENT ON DATABASE \"{name}\" IS 'ro-test last used {now}'"),
    )
    .await
}

// ---------------------------------------------------------------- sweep

/// Drops a database this module generated (any scheme). Refuses every other name. Errors are
/// returned, not hidden.
pub async fn drop_database(admin: &PgConnectOptions, name: &str) -> Result<(), String> {
    drop_generated(admin, name, true).await
}

/// Drops generated database `name` on a connection of its own: `force` ends its sessions first;
/// without it a connected session makes the drop fail. A template is unmarked first, unless it is
/// invalid ([`drop_statements`]).
async fn drop_generated(admin: &PgConnectOptions, name: &str, force: bool) -> Result<(), String> {
    if !is_droppable_name(name) {
        return Err(format!(
            "refusing to drop `{name}`: not a generated test database name"
        ));
    }
    let mut conn = admin
        .connect()
        .await
        .map_err(|e| format!("cannot connect to drop {name}: {e}"))?;
    let template = name.starts_with(LEGACY_TEMPLATE_PREFIX) || name.starts_with(TEMPLATE_PREFIX);
    let mut result = Ok(());
    let mut invalid = false;
    if template {
        match is_invalid(&mut conn, name).await {
            Ok(found) => invalid = found,
            Err(e) => result = Err(e),
        }
    }
    if result.is_ok() {
        for sql in drop_statements(name, template, invalid, force) {
            result = exec(&mut conn, sql).await;
            if result.is_err() {
                break;
            }
        }
    }
    let _ = conn.close().await;
    result
}

/// Whether database `name` is invalid: a `DROP DATABASE` that was cut off leaves it with
/// `datconnlimit = -2`. A missing database is not invalid.
async fn is_invalid(conn: &mut PgConnection, name: &str) -> Result<bool, String> {
    // runtime: test support (K81)
    sqlx::query_scalar::<_, bool>("SELECT datconnlimit = -2 FROM pg_database WHERE datname = $1")
        .bind(name)
        .fetch_optional(&mut *conn)
        .await
        .map(|found| found.unwrap_or(false))
        .map_err(|e| format!("validity of {name}: {e}"))
}

/// The statements that drop generated database `name`, in order. A template is unmarked first,
/// as Postgres drops no template; an invalid one is not, as Postgres alters no invalid database
/// ("cannot alter invalid database") but drops it, and the drop that left it invalid had already
/// unmarked it.
fn drop_statements(name: &str, template: bool, invalid: bool, force: bool) -> Vec<String> {
    let mut statements = Vec::with_capacity(2);
    if template && !invalid {
        statements.push(format!("ALTER DATABASE \"{name}\" WITH IS_TEMPLATE false"));
    }
    let with = if force { " WITH (FORCE)" } else { "" };
    statements.push(format!("DROP DATABASE IF EXISTS \"{name}\"{with}"));
    statements
}

/// The pool index in a pool database name (`None` for a rollback database).
fn pool_index_of(name: &str) -> Option<u32> {
    name.strip_prefix(POOL_PREFIX)?
        .split_once('_')?
        .1
        .parse()
        .ok()
}

/// The databases the sweep drops, from `(name, comment)` rows:
/// - an old-scheme database (per-test, template, trash) created more than 24 hours ago;
/// - a clone of a template created more than [`CLONE_STALE_SECS`] ago (K130);
/// - a template database whose mark is older than [`TEMPLATE_GRACE_SECS`] (current migration set)
///   or [`OTHER_SET_GRACE_SECS`] (another set); an unmarked one is never dropped (K130);
/// - a rollback or pool database of another migration set, when its set was last used more than
///   [`OTHER_SET_GRACE_SECS`] ago (K109). A set's last use is the newest mark of its databases. An
///   unmarked database is being created right now (or a crash hit the moment between CREATE and
///   COMMENT; remove such a database by hand) and is never dropped; it does not count for its set
///   either.
fn sweep_plan(rows: &[(String, Option<String>)], current: &str, now: u64) -> Vec<String> {
    let mut plan = Vec::new();
    let mut sets: Vec<(String, u64)> = Vec::new();
    for (name, comment) in rows {
        if let Some(created) = legacy_created_at(name) {
            if now.saturating_sub(created) > STALE_AFTER_SECS {
                plan.push(name.clone());
            }
        } else if let Some(created) = clone_created_at(name) {
            if now.saturating_sub(created) > CLONE_STALE_SECS {
                plan.push(name.clone());
            }
        } else if let Some((fingerprint, _)) = template_parts(name) {
            let grace = if fingerprint == current {
                TEMPLATE_GRACE_SECS
            } else {
                OTHER_SET_GRACE_SECS
            };
            if marked_at(comment.as_deref()).is_some_and(|mark| now.saturating_sub(mark) > grace) {
                plan.push(name.clone());
            }
        } else if let (Some(fingerprint), Some(mark)) =
            (fingerprint_of(name), marked_at(comment.as_deref()))
            && fingerprint != current
        {
            match sets.iter_mut().find(|(f, _)| f == fingerprint) {
                Some((_, newest)) => *newest = (*newest).max(mark),
                None => sets.push((fingerprint.to_owned(), mark)),
            }
        }
    }
    let dropped_sets: Vec<&str> = sets
        .iter()
        .filter(|(_, newest)| now.saturating_sub(*newest) > OTHER_SET_GRACE_SECS)
        .map(|(f, _)| f.as_str())
        .collect();
    for (name, comment) in rows {
        if marked_at(comment.as_deref()).is_some()
            && fingerprint_of(name).is_some_and(|f| dropped_sets.contains(&f))
        {
            plan.push(name.clone());
        }
    }
    plan
}

/// What a sweep did with one database of its plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SweepOutcome {
    /// Dropped.
    Dropped,
    /// Kept: another session holds its lock (a test using it, or a concurrent sweep looking at it).
    Locked,
    /// Kept: sessions are connected to it; their `backend_type`s (`client backend`, `autovacuum
    /// worker`, ...).
    InUse(Vec<String>),
    /// Kept: a statement failed (the message, which also goes to stderr).
    Failed(String),
}

/// The server side of the sweep: the databases, their locks and sessions, and the drop. The server
/// implementation runs on the admin database; the tests of this module drive [`sweep_with`] with an
/// in-memory catalog (K130: deterministic, no `CREATE`/`DROP DATABASE`, no wait for the server).
pub trait SweepCatalog {
    /// `(name, comment)` of every database whose name starts with `rizeonline_`.
    fn databases(
        &mut self,
    ) -> impl Future<Output = Result<Vec<(String, Option<String>)>, String>> + Send;
    /// Takes the two-key advisory lock `(class, key)` if it is free.
    fn try_lock(
        &mut self,
        class: i32,
        key: i32,
    ) -> impl Future<Output = Result<bool, String>> + Send;
    /// Releases a lock [`SweepCatalog::try_lock`] took.
    fn unlock(&mut self, class: i32, key: i32) -> impl Future<Output = Result<(), String>> + Send;
    /// The `backend_type` of every session connected to database `name`.
    fn sessions(&mut self, name: &str) -> impl Future<Output = Result<Vec<String>, String>> + Send;
    /// Drops generated database `name`: `force` ends its sessions first; without it a session that
    /// is connected makes the drop fail.
    fn drop_database(
        &mut self,
        name: &str,
        force: bool,
    ) -> impl Future<Output = Result<(), String>> + Send;
}

/// [`SweepCatalog`] of the server in `RO_TEST_DB_URL`: the locks are taken on one admin session,
/// each drop runs on a connection of its own.
struct ServerCatalog {
    admin: PgConnectOptions,
    conn: PgConnection,
}

impl SweepCatalog for ServerCatalog {
    async fn databases(&mut self) -> Result<Vec<(String, Option<String>)>, String> {
        // runtime: test support (K81)
        sqlx::query_as(
            r"SELECT datname, shobj_description(oid, 'pg_database') FROM pg_database WHERE datname LIKE 'rizeonline\_%'",
        )
        .fetch_all(&mut self.conn)
        .await
        .map_err(|e| format!("cannot list the databases: {e}"))
    }

    async fn try_lock(&mut self, class: i32, key: i32) -> Result<bool, String> {
        try_lock(&mut self.conn, class, key).await
    }

    async fn unlock(&mut self, class: i32, key: i32) -> Result<(), String> {
        lock(
            &mut self.conn,
            "SELECT pg_advisory_unlock($1, $2)",
            class,
            key,
        )
        .await
    }

    async fn sessions(&mut self, name: &str) -> Result<Vec<String>, String> {
        // runtime: test support (K81)
        sqlx::query_scalar(
            "SELECT coalesce(backend_type, '') FROM pg_stat_activity WHERE datname = $1 ORDER BY 1",
        )
        .bind(name)
        .fetch_all(&mut self.conn)
        .await
        .map_err(|e| format!("sessions of {name}: {e}"))
    }

    async fn drop_database(&mut self, name: &str, force: bool) -> Result<(), String> {
        drop_generated(&self.admin, name, force).await
    }
}

/// The lock the sweep holds while it drops `name`: the creation lock of a rollback database, the
/// lease of a pool database, the lock of a template; `None` for the old scheme and for clones.
fn sweep_lock_of(name: &str) -> Option<(i32, i32)> {
    if let Some((_, key)) = template_parts(name) {
        return Some((TEMPLATE_LOCK_CLASS, template_lock_key(key)));
    }
    fingerprint_of(name).map(|f| match pool_index_of(name) {
        Some(n) => (POOL_LOCK_CLASS, lock_key(f, n)),
        None => (TX_LOCK_CLASS, lock_key(f, 0)),
    })
}

/// The sweep on `catalog` at time `now` for migration set `current`: drops the databases of
/// [`sweep_plan`] made from the rows `filter` accepts, each only while it holds its lock
/// ([`sweep_lock_of`]), so one in use is kept. A rollback database is dropped only while no session
/// is connected to it and never with `FORCE`, so a session that connected after the check makes the
/// drop fail instead of being cut off (a test of a branch whose `TestDb::tx` predates the lock-held
/// connect). Returns the outcome of every database of the plan, in plan order; failures also go to
/// stderr.
pub async fn sweep_with<C: SweepCatalog>(
    catalog: &mut C,
    now: u64,
    current: &str,
    filter: &(dyn Fn(&str) -> bool + Sync),
) -> Vec<(String, SweepOutcome)> {
    let rows: Vec<(String, Option<String>)> = match catalog.databases().await {
        Ok(rows) => rows.into_iter().filter(|(name, _)| filter(name)).collect(),
        Err(e) => {
            eprintln!("test-support sweep: {e}");
            return Vec::new();
        }
    };
    let mut outcomes = Vec::new();
    for name in sweep_plan(&rows, current, now) {
        let lock_of = sweep_lock_of(&name);
        if let Some((class, key)) = lock_of {
            match catalog.try_lock(class, key).await {
                Ok(true) => {}
                Ok(false) => {
                    outcomes.push((name, SweepOutcome::Locked)); // in use: kept
                    continue;
                }
                Err(e) => {
                    eprintln!("test-support sweep: {e}");
                    outcomes.push((name, SweepOutcome::Failed(e)));
                    continue;
                }
            }
        }
        let rollback = fingerprint_of(&name).is_some() && pool_index_of(&name).is_none();
        let outcome = if rollback {
            match catalog.sessions(&name).await {
                Ok(sessions) if !sessions.is_empty() => Ok(Some(sessions)),
                Ok(_) => catalog.drop_database(&name, false).await.map(|()| None),
                Err(e) => Err(e),
            }
        } else {
            catalog.drop_database(&name, true).await.map(|()| None)
        };
        let outcome = match outcome {
            Ok(None) => SweepOutcome::Dropped,
            Ok(Some(sessions)) => SweepOutcome::InUse(sessions), // a session is connected: kept
            Err(e) => {
                eprintln!("test-support sweep: {e}");
                SweepOutcome::Failed(e)
            }
        };
        if let Some((class, key)) = lock_of
            && let Err(e) = catalog.unlock(class, key).await
        {
            eprintln!("test-support sweep: {e}");
        }
        outcomes.push((name, outcome));
    }
    outcomes
}

/// Drops the databases of [`sweep_plan`] for which `filter` is true (the plan is made from those
/// rows only), on the server ([`sweep_with`]). The first `TestDb` of a process passes a filter that
/// accepts everything. Returns the names that were dropped; failures go to stderr.
pub async fn sweep_stale_where(
    admin: &PgConnectOptions,
    now: u64,
    filter: &(dyn Fn(&str) -> bool + Sync),
) -> Vec<String> {
    sweep_stale_report(admin, now, filter)
        .await
        .into_iter()
        .filter(|(_, outcome)| *outcome == SweepOutcome::Dropped)
        .map(|(name, _)| name)
        .collect()
}

/// [`sweep_stale_where`] with the outcome of every database of the plan, in plan order.
pub async fn sweep_stale_report(
    admin: &PgConnectOptions,
    now: u64,
    filter: &(dyn Fn(&str) -> bool + Sync),
) -> Vec<(String, SweepOutcome)> {
    let Ok(conn) = admin.connect().await else {
        return Vec::new();
    };
    let mut catalog = ServerCatalog {
        admin: admin.clone(),
        conn,
    };
    let outcomes = sweep_with(&mut catalog, now, &current_fingerprint(), filter).await;
    let _ = catalog.conn.close().await;
    outcomes
}

async fn sweep_once(admin: &PgConnectOptions) {
    if !SWEPT.swap(true, Ordering::AcqRel) {
        sweep_stale_where(admin, now_secs(), &|_| true).await;
    }
}

// ---------------------------------------------------------------- pool databases

/// SQL of the schema `ro_test` in every pool database: the state of the database and the event
/// triggers that mark it schema-dirty on any DDL outside temporary schemas.
const POOL_STATE_SQL: &str = r"
CREATE SCHEMA IF NOT EXISTS ro_test;
CREATE TABLE IF NOT EXISTS ro_test.state (
    id           smallint PRIMARY KEY CHECK (id = 1),
    built        boolean NOT NULL DEFAULT false,
    schema_dirty boolean NOT NULL DEFAULT true,
    data_dirty   boolean NOT NULL DEFAULT true,
    format       integer NOT NULL DEFAULT 0
);
INSERT INTO ro_test.state (id) VALUES (1) ON CONFLICT (id) DO NOTHING;
CREATE TABLE IF NOT EXISTS ro_test.reset (
    ord  integer PRIMARY KEY,
    kind text NOT NULL CHECK (kind IN ('probe', 'seeded', 'insert', 'sequence')),
    stmt text NOT NULL
);
-- Both run with the rights of the test login that installed them (SECURITY DEFINER): DDL made under
-- another role (`SET ROLE`, the role tests) must still mark the database, and that role has no right on
-- ro_test.
CREATE OR REPLACE FUNCTION ro_test.ddl_end() RETURNS event_trigger LANGUAGE plpgsql
    SECURITY DEFINER SET search_path = pg_catalog AS $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_event_trigger_ddl_commands()
               WHERE schema_name IS NULL OR (schema_name NOT LIKE 'pg\_temp%' AND schema_name <> 'ro_test')) THEN
        UPDATE ro_test.state SET schema_dirty = true;
    END IF;
END $$;
CREATE OR REPLACE FUNCTION ro_test.dropped() RETURNS event_trigger LANGUAGE plpgsql
    SECURITY DEFINER SET search_path = pg_catalog AS $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_event_trigger_dropped_objects()
               WHERE NOT is_temporary AND (schema_name IS NULL OR schema_name <> 'ro_test')) THEN
        UPDATE ro_test.state SET schema_dirty = true;
    END IF;
END $$;
";

/// Version of the snapshot that `ro_test.reset` holds; a pool database with another version is
/// rebuilt (raise it whenever [`snapshot`] changes what it records).
const SNAPSHOT_FORMAT: i32 = 2;

/// Version of the `ro_test` schema of a pool database (tables and functions of
/// [`POOL_STATE_SQL`]); a pool database with another version gets `ro_test` installed again and is
/// rebuilt. Raise it whenever `POOL_STATE_SQL` changes.
const STATE_LAYOUT: i32 = 4;

/// State of a pool database at the start of a lease.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PoolState {
    built: bool,
    schema_dirty: bool,
    data_dirty: bool,
    tracked: bool,
    /// The snapshot was taken by this version of [`snapshot`].
    current_format: bool,
}

/// What a lease does before the test gets the database.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ResetAction {
    /// Drop `content`, `game` and the seed snapshot, migrate, snapshot again.
    Rebuild,
    /// Truncate both schemas and restore the snapshot.
    Restore,
    /// Already in the baseline state.
    Nothing,
}

fn reset_action(state: PoolState) -> ResetAction {
    if !state.built || !state.tracked || !state.current_format || state.schema_dirty {
        ResetAction::Rebuild
    } else if state.data_dirty {
        ResetAction::Restore
    } else {
        ResetAction::Nothing
    }
}

/// Installs `ro_test` and the event triggers unless they exist (installing is DDL, which would
/// mark the database schema-dirty); `false` when the triggers cannot be created (the role is no
/// superuser), then every lease rebuilds.
async fn install_state(conn: &mut PgConnection) -> Result<bool, String> {
    // runtime: test support (K81)
    let (layout, triggers): (Option<String>, i64) = sqlx::query_as(
        "SELECT (SELECT obj_description(oid, 'pg_namespace') FROM pg_namespace WHERE nspname = 'ro_test'),                 (SELECT count(*) FROM pg_event_trigger WHERE evtname IN ('ro_test_ddl_end', 'ro_test_dropped'))",
    )
    .fetch_one(&mut *conn)
    .await
    .map_err(|e| format!("cannot read ro_test: {e}"))?;
    let current = format!("ro-test layout {STATE_LAYOUT}");
    if layout.as_deref() == Some(current.as_str()) && triggers == 2 {
        return Ok(true);
    }
    // Another layout (or none): install from scratch. The event triggers go first, so none of
    // them runs while its function is dropped.
    exec(
        conn,
        "DROP EVENT TRIGGER IF EXISTS ro_test_ddl_end".to_owned(),
    )
    .await?;
    exec(
        conn,
        "DROP EVENT TRIGGER IF EXISTS ro_test_dropped".to_owned(),
    )
    .await?;
    exec(conn, "DROP SCHEMA IF EXISTS ro_test CASCADE".to_owned()).await?;
    // runtime: test support (K81)
    sqlx::raw_sql(POOL_STATE_SQL)
        .execute(&mut *conn)
        .await
        .map_err(|e| format!("cannot install ro_test: {e}"))?;
    // A fresh install always rebuilds (built = false); half-installed triggers are replaced.
    exec(
        conn,
        "DROP EVENT TRIGGER IF EXISTS ro_test_ddl_end".to_owned(),
    )
    .await?;
    exec(
        conn,
        "DROP EVENT TRIGGER IF EXISTS ro_test_dropped".to_owned(),
    )
    .await?;
    exec(conn, "UPDATE ro_test.state SET built = false".to_owned()).await?;
    exec(conn, format!("COMMENT ON SCHEMA ro_test IS '{current}'")).await?;
    let created = async {
        exec(
            conn,
            "CREATE EVENT TRIGGER ro_test_ddl_end ON ddl_command_end EXECUTE FUNCTION ro_test.ddl_end()"
                .to_owned(),
        )
        .await?;
        exec(
            conn,
            "CREATE EVENT TRIGGER ro_test_dropped ON sql_drop EXECUTE FUNCTION ro_test.dropped()"
                .to_owned(),
        )
        .await?;
        // Also in replica mode (`session_replication_role = replica`), which a test may use.
        exec(
            conn,
            "ALTER EVENT TRIGGER ro_test_ddl_end ENABLE ALWAYS".to_owned(),
        )
        .await?;
        exec(
            conn,
            "ALTER EVENT TRIGGER ro_test_dropped ENABLE ALWAYS".to_owned(),
        )
        .await
    }
    .await;
    if let Err(e) = &created
        && !UNTRACKED_REPORTED.swap(true, Ordering::AcqRel)
    {
        eprintln!(
            "test-support: no event triggers in the pool databases ({e}); the role in \
             RO_TEST_DB_URL is probably no superuser, so every lease rebuilds its database (slower)"
        );
    }
    Ok(created.is_ok())
}

async fn read_state(conn: &mut PgConnection, tracked: bool) -> Result<PoolState, String> {
    // runtime: test support (K81)
    let (built, schema_dirty, data_dirty, format): (bool, bool, bool, i32) = sqlx::query_as(
        "SELECT built, schema_dirty, data_dirty, format FROM ro_test.state WHERE id = 1",
    )
    .fetch_one(&mut *conn)
    .await
    .map_err(|e| format!("cannot read ro_test.state: {e}"))?;
    Ok(PoolState {
        built,
        schema_dirty,
        data_dirty,
        tracked,
        current_format: format == SNAPSHOT_FORMAT,
    })
}

/// Drops every schema a test can have left behind: `content`, `game`, the seed snapshot and any
/// schema a test created itself (a leftover `CREATE SCHEMA` made the next lease of the database
/// fail with "schema ... already exists"). Keeps `public`, the pool state `ro_test` and the system
/// schemas.
const DROP_TEST_SCHEMAS: &str = "DO $$ DECLARE s text; BEGIN \
    FOR s IN SELECT nspname FROM pg_namespace \
        WHERE nspname NOT IN ('public', 'ro_test', 'information_schema') \
          AND nspname NOT LIKE 'pg\\_%' \
    LOOP EXECUTE format('DROP SCHEMA %I CASCADE', s); END LOOP; END $$";

/// Drops the test schemas ([`DROP_TEST_SCHEMAS`]), migrates them again and snapshots what the
/// migrations wrote. The caller holds a heavy slot ([`lease_heavy`]): both steps take thousands of locks in one transaction.
async fn rebuild(conn: &mut PgConnection, url: &str) -> Result<(), String> {
    exec(conn, DROP_TEST_SCHEMAS.to_owned()).await?;
    let settings = PoolSettings {
        max_connections: 1,
        ..PoolSettings::default()
    };
    let pool = connect_with(url, &settings)
        .await
        .map_err(|e| format!("cannot connect to a pool database: {e}"))?;
    let migrated = migrate_all(&pool).await;
    pool.close().await;
    migrated.map_err(|e| format!("migrate_all failed on a pool database: {e}"))?;
    snapshot(conn).await
}

/// Records how to restore a freshly migrated pool database in `ro_test.reset`: one `probe` query
/// that names the tables holding rows, the `seeded` tables (rows written by the migrations, kept in
/// `ro_test_seed`), their `insert` statements, and a `sequence` statement per sequence.
async fn snapshot(conn: &mut PgConnection) -> Result<(), String> {
    exec(conn, "CREATE SCHEMA ro_test_seed".to_owned()).await?;
    exec(conn, "DELETE FROM ro_test.reset".to_owned()).await?;
    // runtime: test support (K81)
    let tables: Vec<(String, String, String)> = sqlx::query_as(
        r"SELECT n.nspname, c.relname,
                 string_agg(quote_ident(a.attname), ', ' ORDER BY a.attnum)
          FROM pg_class c
          JOIN pg_namespace n ON n.oid = c.relnamespace
          JOIN pg_attribute a ON a.attrelid = c.oid AND a.attnum > 0 AND NOT a.attisdropped AND a.attgenerated = ''
          WHERE n.nspname IN ('content', 'game') AND c.relkind IN ('r', 'p') AND NOT c.relispartition
          GROUP BY n.nspname, c.relname
          ORDER BY n.nspname, c.relname",
    )
    .fetch_all(&mut *conn)
    .await
    .map_err(|e| format!("cannot list the tables of a pool database: {e}"))?;
    if tables.is_empty() {
        return Err("a migrated pool database has no tables".to_owned());
    }
    let mut rows: Vec<(&str, String)> = Vec::new();
    let mut probe = Vec::new();
    for (i, (schema, table, columns)) in tables.iter().enumerate() {
        let qualified = format!("{}.{}", quote(schema), quote(table));
        probe.push(format!(
            "SELECT {} WHERE EXISTS (SELECT 1 FROM {qualified})",
            literal(&qualified)
        ));
        // runtime: test support (K81)
        let has_rows: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT EXISTS (SELECT 1 FROM {qualified})"
        )))
        .fetch_one(&mut *conn)
        .await
        .map_err(|e| format!("cannot read {qualified}: {e}"))?;
        if !has_rows {
            continue;
        }
        let seed = format!("ro_test_seed.t{i}");
        exec(
            conn,
            format!("CREATE TABLE {seed} AS SELECT {columns} FROM {qualified}"),
        )
        .await?;
        rows.push(("seeded", qualified.clone()));
        rows.push((
            "insert",
            format!(
                "INSERT INTO {qualified} ({columns}) OVERRIDING SYSTEM VALUE SELECT {columns} FROM {seed}"
            ),
        ));
    }
    rows.insert(0, ("probe", probe.join(" UNION ALL ")));
    // runtime: test support (K81)
    let sequences: Vec<String> = sqlx::query_scalar(
        r"SELECT format('SELECT setval(%L, %s, %s)', quote_ident(schemaname) || '.' || quote_ident(sequencename),
                        coalesce(last_value, start_value),
                        CASE WHEN last_value IS NULL THEN 'false' ELSE 'true' END)
          FROM pg_sequences WHERE schemaname IN ('content', 'game') ORDER BY 1",
    )
    .fetch_all(&mut *conn)
    .await
    .map_err(|e| format!("cannot read the sequences of a pool database: {e}"))?;
    rows.extend(sequences.into_iter().map(|stmt| ("sequence", stmt)));
    for (ord, (kind, stmt)) in rows.iter().enumerate() {
        // runtime: test support (K81)
        sqlx::query("INSERT INTO ro_test.reset (ord, kind, stmt) VALUES ($1, $2, $3)")
            .bind(i32::try_from(ord).unwrap_or(i32::MAX))
            .bind(kind)
            .bind(stmt)
            .execute(&mut *conn)
            .await
            .map_err(|e| format!("cannot record a reset statement: {e}"))?;
    }
    Ok(())
}

fn quote(identifier: &str) -> String {
    format!("\"{}\"", identifier.replace('"', "\"\""))
}

fn literal(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// Puts the snapshot back in one transaction: truncates only the tables that hold rows now plus the
/// seeded ones (few locks; truncating all 179 tables takes about 1,000), restores the seed rows
/// with foreign-key triggers off (`session_replication_role = replica`, superuser) and every
/// sequence (a sequence can have moved in a table that is empty again).
async fn restore(conn: &mut PgConnection) -> Result<(), String> {
    // runtime: test support (K81)
    let recorded: Vec<(String, String)> =
        sqlx::query_as("SELECT kind, stmt FROM ro_test.reset ORDER BY ord")
            .fetch_all(&mut *conn)
            .await
            .map_err(|e| format!("cannot read ro_test.reset: {e}"))?;
    let of = |kind: &str| -> Vec<String> {
        recorded
            .iter()
            .filter(|(k, _)| k == kind)
            .map(|(_, stmt)| stmt.clone())
            .collect()
    };
    let Some(probe) = of("probe").into_iter().next() else {
        return Err("ro_test.reset has no probe".to_owned());
    };
    // Outside the restore transaction: the probe reads all tables, and its locks would otherwise be
    // held until the commit (no test session is left at this point, so the result stays true).
    // runtime: test support (K81)
    let mut tables: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(probe))
        .fetch_all(&mut *conn)
        .await
        .map_err(|e| format!("cannot probe a pool database: {e}"))?;
    let mut tx = conn
        .begin()
        .await
        .map_err(|e| format!("cannot begin the restore: {e}"))?;
    tables.extend(of("seeded"));
    tables.sort();
    tables.dedup();
    if !tables.is_empty() {
        exec(
            &mut tx,
            format!("TRUNCATE {} RESTART IDENTITY CASCADE", tables.join(", ")),
        )
        .await?;
    }
    exec(
        &mut tx,
        "SET LOCAL session_replication_role = replica".to_owned(),
    )
    .await?;
    for stmt in of("insert").into_iter().chain(of("sequence")) {
        exec(&mut tx, stmt).await?;
    }
    tx.commit()
        .await
        .map_err(|e| format!("cannot commit the restore: {e}"))
}

/// Takes one of the [`HEAVY_SLOTS`] server-wide slots for work that holds thousands of locks in
/// one transaction (building the schema from the baseline, dropping it). Postgres has one lock
/// table for all sessions (`max_locks_per_transaction` x connections; 128 x 100 on the development
/// server), and a few such transactions at once exhaust it ("out of shared memory"). Released with
/// [`release_heavy`] or when the session ends. Panics when this process already holds a slot for a
/// `pooled_empty` lease: waiting would wait for itself.
async fn lease_heavy(conn: &mut PgConnection, limit: &WaitLimit) -> Result<i32, String> {
    if EMPTY_LEASE_HELD.load(Ordering::Acquire) {
        panic!(
            "this process already holds a heavy slot for a TestDb::pooled_empty() lease and asked \
             for another (a schema build, an empty lease or the first TestDb::tx()); that would wait \
             for itself. Take TestDb::tx()/pooled() before pooled_empty(), and hold one \
             pooled_empty() at a time."
        );
    }
    let slots: Vec<i32> = (0..HEAVY_SLOTS).collect();
    let taken = poll_lock(conn, HEAVY_LOCK_CLASS, &slots, "a heavy slot", limit).await?;
    Ok(slots.get(taken).copied().unwrap_or(0))
}

async fn release_heavy(conn: &mut PgConnection, slot: i32) -> Result<(), String> {
    lock(
        conn,
        "SELECT pg_advisory_unlock($1, $2)",
        HEAVY_LOCK_CLASS,
        slot,
    )
    .await
}

/// Prepares a pool database for a `pooled_empty` lease: no rebuild first, the schemas are just
/// dropped (the caller holds the lease's heavy slot) and the next lease rebuilds.
async fn prepare_empty_pool_database(url: &str) -> Result<(), String> {
    let mut conn = connect_url(url).await?;
    let result = async {
        install_state(&mut conn).await?;
        exec(&mut conn, DROP_TEST_SCHEMAS.to_owned()).await?;
        exec(
            &mut conn,
            "UPDATE ro_test.state SET built = false, schema_dirty = true, data_dirty = true"
                .to_owned(),
        )
        .await
    }
    .await;
    let _ = conn.close().await;
    result
}

/// Brings the pool database at `url` into the baseline state and marks it data-dirty for the test.
/// `admin` is the lease session (admin database), where a rebuild takes its heavy slot within the
/// lease's `limit`.
async fn prepare_pool_database(
    url: &str,
    admin: &mut PgConnection,
    limit: &WaitLimit,
) -> Result<(), String> {
    let mut conn = connect_url(url).await?;
    let result = async {
        let tracked = install_state(&mut conn).await?;
        let state = read_state(&mut conn, tracked).await?;
        match reset_action(state) {
            ResetAction::Rebuild => {
                let slot = lease_heavy(admin, limit).await?;
                let rebuilt = rebuild(&mut conn, url).await;
                let released = release_heavy(admin, slot).await;
                rebuilt?;
                released?;
                exec(
                    &mut conn,
                    format!(
                        "UPDATE ro_test.state SET built = true, schema_dirty = false, format = {SNAPSHOT_FORMAT}"
                    ),
                )
                .await?;
            }
            ResetAction::Restore => restore(&mut conn).await?,
            ResetAction::Nothing => {}
        }
        exec(
            &mut conn,
            "UPDATE ro_test.state SET schema_dirty = false, data_dirty = true".to_owned(),
        )
        .await
    }
    .await;
    let _ = conn.close().await;
    result
}

// ---------------------------------------------------------------- template databases (K130)

/// Whether template `name` exists and is ready (marked `IS_TEMPLATE`, the last step of its build).
/// A template database left by a failed or interrupted build is dropped here; the caller holds the
/// template's lock.
async fn template_ready(conn: &mut PgConnection, name: &str) -> Result<bool, String> {
    // runtime: test support (K81)
    let state: Option<bool> =
        sqlx::query_scalar("SELECT datistemplate FROM pg_database WHERE datname = $1")
            .bind(name)
            .fetch_optional(&mut *conn)
            .await
            .map_err(|e| format!("cannot look up template {name}: {e}"))?;
    match state {
        Some(true) => Ok(true),
        Some(false) => {
            exec(
                conn,
                format!("DROP DATABASE IF EXISTS \"{name}\" WITH (FORCE)"),
            )
            .await?;
            Ok(false)
        }
        None => Ok(false),
    }
}

/// Ends every session connected to database `name` (waiting up to 5 s for each).
async fn end_sessions(conn: &mut PgConnection, name: &str) -> Result<(), String> {
    // runtime: test support (K81)
    sqlx::query(
        "SELECT pg_terminate_backend(pid, 5000) FROM pg_stat_activity \
         WHERE datname = $1 AND pid <> pg_backend_pid()",
    )
    .bind(name)
    .execute(&mut *conn)
    .await
    .map(|_| ())
    .map_err(|e| format!("cannot end the sessions of {name}: {e}"))
}

/// Builds template `name` (the caller holds its lock): creates and migrates it (in a heavy slot,
/// the migration takes thousands of locks), runs `fill` on it and stores its payload in
/// `ro_test_template.payload`, then closes it to connections and marks it a template, the ready
/// mark, last. On any failure the half-built database is dropped; a panic in `fill` leaves it
/// unmarked, and the next build drops it ([`template_ready`]).
async fn build_template<F, Fut>(
    conn: &mut PgConnection,
    base: &str,
    name: &str,
    fill: F,
) -> Result<(), String>
where
    F: FnOnce(PgPool) -> Fut,
    Fut: Future<Output = Result<String, String>>,
{
    create_marked(conn, name).await?;
    let url = with_database(base, name);
    let slot = lease_heavy(conn, &WaitLimit::standard()).await?;
    let migrated = async {
        let settings = PoolSettings {
            max_connections: 1,
            ..PoolSettings::default()
        };
        let pool = connect_with(&url, &settings)
            .await
            .map_err(|e| format!("cannot connect to template {name}: {e}"))?;
        let migrated = migrate_all(&pool).await;
        pool.close().await;
        migrated.map_err(|e| format!("migrate_all failed on template {name}: {e}"))
    }
    .await;
    let released = release_heavy(conn, slot).await;
    let filled = match (migrated, released) {
        (Err(e), _) | (Ok(()), Err(e)) => Err(e),
        (Ok(()), Ok(())) => match connect_with(&url, &small_pool()).await {
            Err(e) => Err(format!("cannot connect to template {name}: {e}")),
            Ok(pool) => {
                let stored = match fill(pool.clone()).await {
                    Ok(payload) => store_payload(&pool, &payload).await,
                    Err(e) => Err(format!("filling template {name} failed: {e}")),
                };
                pool.close().await;
                stored
            }
        },
    };
    if let Err(e) = filled {
        let _ = exec(
            conn,
            format!("DROP DATABASE IF EXISTS \"{name}\" WITH (FORCE)"),
        )
        .await;
        return Err(e);
    }
    exec(
        conn,
        format!("ALTER DATABASE \"{name}\" WITH ALLOW_CONNECTIONS false"),
    )
    .await?;
    // `CREATE DATABASE ... TEMPLATE` refuses a template with sessions.
    end_sessions(conn, name).await?;
    exec(
        conn,
        format!("ALTER DATABASE \"{name}\" WITH IS_TEMPLATE true"),
    )
    .await
}

/// Stores the payload of a template build in the template itself (every clone carries it).
async fn store_payload(pool: &PgPool, payload: &str) -> Result<(), String> {
    // runtime: test support (K81)
    sqlx::raw_sql(
        "CREATE SCHEMA ro_test_template; \
         CREATE TABLE ro_test_template.payload (payload text NOT NULL)",
    )
    .execute(pool)
    .await
    .map_err(|e| format!("cannot create the template payload table: {e}"))?;
    // runtime: test support (K81)
    sqlx::query("INSERT INTO ro_test_template.payload (payload) VALUES ($1)")
        .bind(payload)
        .execute(pool)
        .await
        .map(|_| ())
        .map_err(|e| format!("cannot store the template payload: {e}"))
}

// ---------------------------------------------------------------- TestDb

/// How a [`TestDb`] ends.
#[derive(Debug)]
enum Kind {
    /// Rollback mode: the backend whose transaction is rolled back by ending it.
    Tx { backend: i32 },
    /// A leased pool database: the admin session holding the lease (and, for an empty lease, the
    /// process's heavy slot until [`TestDb::release_heavy_slot`]).
    Pooled {
        lease_backend: i32,
        heavy_slot: Option<i32>,
    },
    /// A clone of a template database: dropped with the handle (K130).
    Cloned,
}

/// A database for one test, see the module documentation.
pub struct TestDb {
    pool: PgPool,
    name: String,
    url: String,
    kind: Kind,
    admin: PgConnectOptions,
    /// The admin session that holds a pool lease; used again only by
    /// [`TestDb::release_heavy_slot`], inside the test (its runtime is the test's). The lease ends
    /// by ending this session on the server.
    lease: Option<PgConnection>,
}

impl std::fmt::Debug for TestDb {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TestDb")
            .field("name", &self.name)
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}

fn small_pool() -> PoolSettings {
    PoolSettings {
        max_connections: TEST_POOL_MAX_CONNECTIONS,
        ..PoolSettings::default()
    }
}

/// The pool of a rollback-mode test on `url`: one connection, opened now and kept for the test's
/// life, inside the outer transaction.
async fn rollback_pool(url: &str, name: &str) -> Result<PgPool, String> {
    let options =
        PgConnectOptions::from_str(url).map_err(|_| "invalid test database URL".to_owned())?;
    PgPoolOptions::new()
        .max_connections(1)
        .min_connections(1)
        .idle_timeout(None)
        .max_lifetime(None)
        .acquire_timeout(PoolSettings::default().acquire_timeout)
        .after_connect(|conn, _meta| {
            Box::pin(async move {
                // The outer transaction of the test: `begin` raises sqlx's transaction depth
                // of this connection, so code under test gets savepoints. The guard is
                // forgotten: nothing may commit or roll back the outer transaction but the end
                // of the session.
                let outer = conn.begin().await?;
                std::mem::forget(outer);
                Ok(())
            })
        })
        .connect_with(options)
        .await
        .map_err(|e| format!("cannot connect to the rollback database {name}: {e}"))
}

async fn backend_of(pool: &PgPool) -> i32 {
    // runtime: test support (K81)
    match sqlx::query_scalar::<_, i32>("SELECT pg_backend_pid()")
        .fetch_one(pool)
        .await
    {
        Ok(pid) => pid,
        Err(e) => panic!("cannot read the backend of a test pool: {e}"),
    }
}

impl TestDb {
    /// Rollback mode: the shared migrated database, inside a transaction that is rolled back when
    /// the value is dropped. See the module documentation for what such a test must not do.
    pub async fn tx() -> Self {
        let base = base_url();
        let admin = admin_options();
        sweep_once(&admin).await;
        let fingerprint = current_fingerprint();
        let name = tx_name(&fingerprint);
        let mut conn = admin_connect(&admin).await;
        let ready = async {
            lock(
                &mut conn,
                "SELECT pg_advisory_lock($1, $2)",
                TX_LOCK_CLASS,
                lock_key(&fingerprint, 0),
            )
            .await?;
            let result = async {
                // A test committed in rollback mode: its rows would stay forever, so the database
                // is dropped and built again (other rollback tests running now fail with it; the
                // run is red anyway, the committing test panicked).
                if comment_of(&mut conn, &name).await?.as_deref() == Some(INVALID_MARK) {
                    exec(
                        &mut conn,
                        format!("DROP DATABASE IF EXISTS \"{name}\" WITH (FORCE)"),
                    )
                    .await?;
                }
                // The mark is written only after a successful migrate, and the name fixes the
                // migration set: a marked database is ready.
                if mark_of(&mut conn, &name).await?.is_none() {
                    if !database_exists(&mut conn, &name).await? {
                        create_marked(&mut conn, &name).await?;
                    }
                    let url = with_database(&base, &name);
                    let pool = connect_with(
                        &url,
                        &PoolSettings {
                            max_connections: 1,
                            ..PoolSettings::default()
                        },
                    )
                    .await
                    .map_err(|e| format!("cannot connect to {name}: {e}"))?;
                    let slot = lease_heavy(&mut conn, &WaitLimit::standard()).await?;
                    let migrated = migrate_all(&pool).await;
                    pool.close().await;
                    release_heavy(&mut conn, slot).await?;
                    migrated.map_err(|e| format!("migrate_all failed on {name}: {e}"))?;
                }
                mark_used(&mut conn, &name).await?;
                // Connected while the creation lock is held: the sweep drops a rollback database
                // only under this lock and only while no session is connected to it, so the
                // database stays until this test ends.
                rollback_pool(&with_database(&base, &name), &name).await
            }
            .await;
            let unlocked = lock(
                &mut conn,
                "SELECT pg_advisory_unlock($1, $2)",
                TX_LOCK_CLASS,
                lock_key(&fingerprint, 0),
            )
            .await;
            result.and_then(|pool| unlocked.map(|()| pool))
        }
        .await;
        let _ = conn.close().await;
        let pool = match ready {
            Ok(pool) => pool,
            Err(e) => panic!("cannot prepare the rollback database {name}: {e}"),
        };
        let url = with_database(&base, &name);
        let backend = backend_of(&pool).await;
        Self {
            pool,
            name,
            url,
            kind: Kind::Tx { backend },
            admin,
            lease: None,
        }
    }

    /// A leased pool database in the baseline state (migrated, only the migrations' rows).
    pub async fn pooled() -> Self {
        Self::lease(&small_pool(), false).await
    }

    /// Like [`TestDb::pooled`] with explicit pool options.
    pub async fn pooled_with(settings: &PoolSettings) -> Self {
        Self::lease(settings, false).await
    }

    /// A leased pool database without the `content` and `game` schemas (nothing migrated).
    pub async fn pooled_empty() -> Self {
        Self::lease(&small_pool(), true).await
    }

    /// Like [`TestDb::pooled_empty`] with explicit pool options.
    pub async fn pooled_empty_with(settings: &PoolSettings) -> Self {
        Self::lease(settings, true).await
    }

    /// Leases pool database `n` (waiting for it), for the tests of this module, which must see one
    /// database across two leases. Not through the lease queue: a test waiting for one fixed
    /// database must not hold up every other lease of the set.
    pub async fn pooled_slot(n: u32, empty: bool) -> Self {
        Self::lease_inner(&small_pool(), empty, Some(n), None, WaitLimit::standard()).await
    }

    /// Leases pool database `n` through the lease queue `(QUEUE_LOCK_CLASS, queue_key)`, for the
    /// queue test of this module, which uses a queue key of its own (not [`lease_queue_key`]).
    pub async fn pooled_slot_queued(n: u32, queue_key: i32) -> Self {
        Self::lease_inner(
            &small_pool(),
            false,
            Some(n),
            Some(queue_key),
            WaitLimit::standard(),
        )
        .await
    }

    /// [`Self::pooled_slot_queued`] with `limit` for all the waits of the lease instead of
    /// [`POLL_LIMIT_SECS`], for the test that the wait in the queue is bounded too. Panics when the
    /// limit passes.
    pub async fn pooled_slot_queued_within(
        n: u32,
        queue_key: i32,
        limit: std::time::Duration,
    ) -> Self {
        Self::lease_inner(
            &small_pool(),
            false,
            Some(n),
            Some(queue_key),
            WaitLimit::new(limit),
        )
        .await
    }

    /// A clone of the template database of key `key` (16 lowercase hex digits, [`KeyHasher`]) for
    /// the current migration set, and the payload its build stored (K130). The first caller of a
    /// key builds the template: a migrated database on which `fill` runs (the import of the build
    /// snapshot), under the template's lock, so concurrent processes build it once and wait for it.
    /// The clone is the test's own and is dropped with the handle. Panics when the build or the
    /// clone fails (the build leaves no template that looks ready).
    pub async fn from_template<F, Fut>(key: &str, fill: F) -> (Self, String)
    where
        F: FnOnce(PgPool) -> Fut,
        Fut: Future<Output = Result<String, String>>,
    {
        assert!(
            is_fingerprint(key),
            "a template key is 16 lowercase hex digits (KeyHasher), not `{key}`"
        );
        let base = base_url();
        let admin = admin_options();
        sweep_once(&admin).await;
        let template = template_name(&current_fingerprint(), key);
        let lock_id = template_lock_key(key);
        let mut conn = admin_connect(&admin).await;
        if let Err(e) = poll_lock(
            &mut conn,
            TEMPLATE_LOCK_CLASS,
            &[lock_id],
            "a template",
            &WaitLimit::standard(),
        )
        .await
        {
            panic!("cannot lock template {template}: {e}");
        }
        let cloned = async {
            if !template_ready(&mut conn, &template).await? {
                build_template(&mut conn, &base, &template, fill).await?;
            }
            mark_used(&mut conn, &template).await?;
            let n = CLONES.fetch_add(1, Ordering::Relaxed);
            let name = clone_name(key, now_secs(), std::process::id(), n);
            exec(
                &mut conn,
                format!("CREATE DATABASE \"{name}\" TEMPLATE \"{template}\""),
            )
            .await?;
            Ok::<String, String>(name)
        }
        .await;
        // Released either way; a panic ends the session, which releases it too.
        let unlocked = lock(
            &mut conn,
            "SELECT pg_advisory_unlock($1, $2)",
            TEMPLATE_LOCK_CLASS,
            lock_id,
        )
        .await;
        let _ = conn.close().await;
        let name = match cloned {
            Ok(name) => name,
            Err(e) => panic!("cannot clone template {template}: {e}"),
        };
        if let Err(e) = unlocked {
            // Closing the session above released the lock anyway; the clone is good.
            eprintln!("test-support: cannot unlock template {template}: {e}");
        }
        let url = with_database(&base, &name);
        let pool = match connect_with(&url, &small_pool()).await {
            Ok(pool) => pool,
            Err(e) => {
                // The clone is this test's alone: drop it rather than leave it to the sweep.
                if let Err(dropped) = drop_generated(&admin, &name, true).await {
                    eprintln!("test-support: cannot drop the clone {name}: {dropped}");
                }
                panic!("cannot connect to the clone {name}: {e}")
            }
        };
        let db = Self {
            pool,
            name,
            url,
            kind: Kind::Cloned,
            admin,
            lease: None,
        };
        // runtime: test support (K81)
        let payload: String =
            match sqlx::query_scalar("SELECT payload FROM ro_test_template.payload")
                .fetch_one(db.pool())
                .await
            {
                Ok(payload) => payload,
                Err(e) => panic!("cannot read the payload of the clone {}: {e}", db.name),
            };
        (db, payload)
    }

    async fn lease(settings: &PoolSettings, empty: bool) -> Self {
        Self::lease_inner(
            settings,
            empty,
            None,
            Some(lease_queue_key()),
            WaitLimit::standard(),
        )
        .await
    }

    /// `limit` bounds the lease's waits together: the queue, the pool database, the heavy slot.
    async fn lease_inner(
        settings: &PoolSettings,
        empty: bool,
        slot: Option<u32>,
        queue: Option<i32>,
        limit: WaitLimit,
    ) -> Self {
        let base = base_url();
        let admin = admin_options();
        sweep_once(&admin).await;
        let fingerprint = current_fingerprint();
        let mut conn = admin_connect(&admin).await;
        // The databases to try, in order: the requested one only, or all of them. Polling (never a
        // blocking wait on one key) cannot wait for a lease this process holds itself.
        let candidates: Vec<u32> = match slot {
            Some(n) => vec![n],
            None => (0..POOL_SIZE).collect(),
        };
        let keys: Vec<i32> = candidates
            .iter()
            .map(|n| lock_key(&fingerprint, *n))
            .collect();
        // In the queue (a blocking wait, granted in request order) while polling: waiting leases
        // are served first come, first served. A panic below ends the session and leaves the queue.
        if let Some(key) = queue
            && let Err(e) = enter_queue(&mut conn, key, &limit).await
        {
            panic!("cannot enter the lease queue: {e}");
        }
        let n = match poll_lock(&mut conn, POOL_LOCK_CLASS, &keys, "a pool database", &limit).await
        {
            Ok(i) => candidates.get(i).copied().unwrap_or(0),
            Err(e) => panic!("cannot lease a pool database: {e}"),
        };
        if let Some(key) = queue
            && let Err(e) = lock(
                &mut conn,
                "SELECT pg_advisory_unlock($1, $2)",
                QUEUE_LOCK_CLASS,
                key,
            )
            .await
        {
            panic!("cannot leave the lease queue: {e}");
        }
        let name = pool_name(&fingerprint, n);
        let url = with_database(&base, &name);
        let prepared = async {
            if !database_exists(&mut conn, &name).await? {
                create_marked(&mut conn, &name).await?;
            }
            mark_used(&mut conn, &name).await?;
            if empty {
                // Held until the lease ends or the test gives it back: the test builds the schema
                // itself (thousands of locks).
                let slot = lease_heavy(&mut conn, &limit).await?;
                EMPTY_LEASE_HELD.store(true, Ordering::Release);
                prepare_empty_pool_database(&url).await?;
                Ok::<Option<i32>, String>(Some(slot))
            } else {
                prepare_pool_database(&url, &mut conn, &limit).await?;
                Ok(None)
            }
        }
        .await;
        let heavy_slot = match prepared {
            Ok(slot) => slot,
            Err(e) => panic!("cannot prepare the pool database {name}: {e}"),
        };
        // runtime: test support (K81)
        let lease_backend: i32 = match sqlx::query_scalar("SELECT pg_backend_pid()")
            .fetch_one(&mut conn)
            .await
        {
            Ok(pid) => pid,
            Err(e) => panic!("cannot read the lease session: {e}"),
        };
        let pool = match connect_with(&url, settings).await {
            Ok(pool) => pool,
            Err(e) => panic!("cannot connect to the pool database {name}: {e}"),
        };
        Self {
            pool,
            name,
            url,
            kind: Kind::Pooled {
                lease_backend,
                heavy_slot,
            },
            admin,
            lease: Some(conn),
        }
    }

    /// Gives the heavy slot of a `pooled_empty` lease back before the lease ends (G-Q-52). The
    /// slot exists for the thousands of locks of building or dropping a schema; a test whose own
    /// schema work is over (its migration returned, no transaction of it open) calls this so the
    /// rest of its run does not keep one of the `HEAVY_SLOTS` server-wide slots from other runs.
    /// Afterwards the test must not build or drop a schema on this database again. Does nothing
    /// for any other lease or a second time. Panics when the slot cannot be unlocked.
    pub async fn release_heavy_slot(&mut self) {
        let Kind::Pooled {
            heavy_slot: Some(slot),
            ..
        } = self.kind
        else {
            return;
        };
        let Some(conn) = self.lease.as_mut() else {
            return;
        };
        if let Err(e) = release_heavy(conn, slot).await {
            panic!("cannot give the heavy slot of {} back: {e}", self.name);
        }
        if let Kind::Pooled { heavy_slot, .. } = &mut self.kind {
            *heavy_slot = None;
        }
        EMPTY_LEASE_HELD.store(false, Ordering::Release);
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// Backend process id of the admin session that holds a pool lease (`None` in rollback
    /// mode), for the tests of this module: the lease ends when that session ends.
    pub fn lease_session(&self) -> Option<i32> {
        match self.kind {
            Kind::Pooled { lease_backend, .. } => Some(lease_backend),
            Kind::Tx { .. } | Kind::Cloned => None,
        }
    }

    /// Connection URL of a pooled database, for code under test that takes a URL. Contains the
    /// password: never log or print it. Panics in rollback mode: another session would not see the
    /// test's uncommitted rows.
    pub fn url(&self) -> &str {
        match self.kind {
            Kind::Pooled { .. } | Kind::Cloned => &self.url,
            Kind::Tx { .. } => {
                panic!("a rollback-mode TestDb has no URL for other sessions; use TestDb::pooled()")
            }
        }
    }
}

impl Drop for TestDb {
    fn drop(&mut self) {
        // Runs on its own thread and runtime: Drop may execute inside a runtime or while a test
        // panics, and the test's connections belong to the test's runtime. Ending sessions on the
        // server rolls back the rollback-mode transaction and releases a lease; only a clone of a
        // template is dropped (K130).
        let admin = self.admin.clone();
        let name = self.name.clone();
        let (tx_backend, lease_backend, holds_heavy) = match self.kind {
            Kind::Tx { backend } => (Some(backend), None, false),
            Kind::Pooled {
                lease_backend,
                heavy_slot,
            } => (None, Some(lease_backend), heavy_slot.is_some()),
            Kind::Cloned => (None, None, false),
        };
        let clone = matches!(self.kind, Kind::Cloned);
        let handle = std::thread::spawn(move || {
            let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                return false;
            };
            rt.block_on(async {
                let Ok(mut conn) = admin.connect().await else {
                    eprintln!("test-support: cannot connect to end the sessions of {name}");
                    return false;
                };
                let mut committed = false;
                if let Some(backend) = tx_backend {
                    // Still inside the outer transaction, unless the test sent a raw COMMIT/END.
                    // runtime: test support (K81)
                    let state: Option<Option<String>> =
                        sqlx::query_scalar("SELECT state FROM pg_stat_activity WHERE pid = $1")
                            .bind(backend)
                            .fetch_optional(&mut conn)
                            .await
                            .unwrap_or(None);
                    if outer_transaction_ended(state.flatten().as_deref()) {
                        committed = true;
                        let marked = exec(
                            &mut conn,
                            format!("COMMENT ON DATABASE \"{name}\" IS '{INVALID_MARK}'"),
                        )
                        .await;
                        if let Err(e) = marked {
                            eprintln!("test-support: cannot mark {name} invalid: {e}");
                        }
                    }
                }
                // The database's sessions first (pooled), the lease session last, so the next
                // lease never meets a session of this test.
                // runtime: test support (K81)
                let ended = sqlx::query(
                    "SELECT pg_terminate_backend(pid, 5000) FROM pg_stat_activity \
                     WHERE pid <> pg_backend_pid() AND (pid = $1 OR ($2 AND datname = $3 AND pid <> $4))",
                )
                .bind(tx_backend.unwrap_or(0))
                .bind(lease_backend.is_some() || clone)
                .bind(&name)
                .bind(lease_backend.unwrap_or(0))
                .execute(&mut conn)
                .await;
                if let Err(e) = ended {
                    eprintln!("test-support: cannot end the sessions of {name}: {e}");
                }
                if clone {
                    let dropped = exec(
                        &mut conn,
                        format!("DROP DATABASE IF EXISTS \"{name}\" WITH (FORCE)"),
                    )
                    .await;
                    if let Err(e) = dropped {
                        eprintln!("test-support: cannot drop the clone {name}: {e}");
                    }
                }
                if let Some(lease) = lease_backend {
                    // runtime: test support (K81)
                    let ended = sqlx::query("SELECT pg_terminate_backend($1, 5000)")
                        .bind(lease)
                        .execute(&mut conn)
                        .await;
                    if let Err(e) = ended {
                        eprintln!("test-support: cannot end the lease of {name}: {e}");
                    }
                }
                let _ = conn.close().await;
                committed
            })
        });
        let committed = handle.join().unwrap_or(false);
        if holds_heavy {
            EMPTY_LEASE_HELD.store(false, Ordering::Release);
        }
        if committed && !std::thread::panicking() {
            panic!(
                "the test committed its rollback-mode transaction (a raw COMMIT or END): its rows \
                 stayed in {}. The database is marked invalid and is rebuilt by the next \
                 TestDb::tx(). Code that commits needs TestDb::pooled().",
                self.name
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_invalid_template_is_dropped_without_the_alter_postgres_refuses() {
        let name = "rizeonline_tpl_0123456789abcdef_0123456789abcdef";
        assert_eq!(
            drop_statements(name, true, false, true),
            [
                format!("ALTER DATABASE \"{name}\" WITH IS_TEMPLATE false"),
                format!("DROP DATABASE IF EXISTS \"{name}\" WITH (FORCE)"),
            ]
        );
        assert_eq!(
            drop_statements(name, true, true, true),
            [format!("DROP DATABASE IF EXISTS \"{name}\" WITH (FORCE)")]
        );
        let pool = "rizeonline_pool_0123456789abcdef_7";
        assert_eq!(
            drop_statements(pool, false, false, false),
            [format!("DROP DATABASE IF EXISTS \"{pool}\"")]
        );
        assert_eq!(
            drop_statements(pool, false, true, false),
            [format!("DROP DATABASE IF EXISTS \"{pool}\"")]
        );
    }

    fn m(
        schema: &'static str,
        version: i64,
        name: &'static str,
        sql: &'static [u8],
    ) -> MigrationId {
        (schema, version, name, sql)
    }

    #[test]
    fn generated_names_are_recognised_exactly() {
        let fp = "0123456789abcdef";
        assert_eq!(tx_name(fp), "rizeonline_tx_0123456789abcdef");
        assert_eq!(pool_name(fp, 7), "rizeonline_pool_0123456789abcdef_7");
        assert_eq!(fingerprint_of(&tx_name(fp)), Some(fp));
        assert_eq!(fingerprint_of(&pool_name(fp, 23)), Some(fp));
        for good in [
            "rizeonline_test_1765000000_4242_0",
            "rizeonline_trash_1765000000_4242_0",
            "rizeonline_tmpl_0123456789abcdef_1765000000",
        ] {
            assert_eq!(legacy_created_at(good), Some(1_765_000_000), "{good}");
            assert!(is_droppable_name(good), "{good}");
        }
        for bad in [
            "rizeonline_test",
            "rizeonline_dev",
            "hdko_ref",
            "postgres",
            "rizeonline_test_",
            "rizeonline_test_1_2",
            "rizeonline_test_1_2_3_4",
            "rizeonline_test_a_2_3",
            "rizeonline_test_1_2_3\"; drop database x; --",
            "xrizeonline_test_1_2_3",
            "rizeonline_tx_0123456789ABCDEF",
            "rizeonline_tx_0123456789abcde",
            "rizeonline_pool_0123456789abcdef",
            "rizeonline_pool_0123456789abcdef_",
            "rizeonline_pool_0123456789abcdef_1_2",
            "rizeonline_tmpl_0123456789abcdef_",
        ] {
            assert!(!is_droppable_name(bad), "{bad}");
        }
        assert!(is_generated_name("rizeonline_test_1765000000_4242_0"));
        assert!(!is_generated_name(&tx_name(fp)));
    }

    #[test]
    fn only_a_session_outside_any_transaction_has_left_the_outer_one() {
        assert!(outer_transaction_ended(Some("idle")));
        for state in [
            Some("idle in transaction"),
            Some("idle in transaction (aborted)"),
            Some("active"),
            None,
        ] {
            assert!(!outer_transaction_ended(state), "{state:?}");
        }
    }

    #[test]
    fn the_sweep_drops_old_leftovers_and_other_sets_unused_for_half_an_hour() {
        // K109 as amended: another set stays while it was used within OTHER_SET_GRACE_SECS (30
        // min); the locks of the databases in use (sweep_stale_where) keep those in any case
        const DAY: u64 = 24 * 60 * 60;
        const MINUTE: u64 = 60;
        let now = 2_000_000_000_u64;
        let current = "0123456789abcdef";
        let used = |t: u64| Some(format!("ro-test last used {t}"));
        let row = |name: String, comment: Option<String>| (name, comment);
        let fp = |c: char| c.to_string().repeat(16);
        let rows = vec![
            // the current set is never dropped, however old its mark
            row(tx_name(current), used(now - 30 * DAY)),
            row(pool_name(current, 3), None),
            // set a: unused for more than a day
            row(pool_name(&fp('a'), 0), used(now - DAY - 1)),
            // set b: used 10 minutes ago (its rollback database), its pool database long before:
            // the newest mark of a set counts, so both stay
            row(tx_name(&fp('b')), used(now - 10 * MINUTE)),
            row(pool_name(&fp('b'), 1), used(now - 3 * 60 * MINUTE)),
            // set d: used 31 minutes ago
            row(tx_name(&fp('d')), used(now - 31 * MINUTE)),
            row(pool_name(&fp('d'), 0), used(now - 40 * MINUTE)),
            // set f: used exactly 30 minutes ago, still within the grace
            row(pool_name(&fp('f'), 0), used(now - 30 * MINUTE)),
            // set e: one database being created right now (unmarked), one building since long ago
            row(pool_name(&fp('e'), 0), None),
            row(
                pool_name(&fp('e'), 1),
                Some(format!("ro-test building since {}", now - DAY - 1)),
            ),
            // set c: building right now
            row(
                pool_name(&fp('c'), 2),
                Some(format!("ro-test building since {now}")),
            ),
            // the old scheme, by the time in the name
            row(format!("rizeonline_test_{}_1_2", now - DAY - 1), None),
            row(format!("rizeonline_trash_{}_1_2", now - 10), None),
            row("rizeonline_test".to_owned(), used(now - 30 * DAY)),
        ];
        let mut plan = sweep_plan(&rows, current, now);
        plan.sort();
        let mut expected = vec![
            pool_name(&fp('a'), 0),
            tx_name(&fp('d')),
            pool_name(&fp('d'), 0),
            pool_name(&fp('e'), 1),
            format!("rizeonline_test_{}_1_2", now - DAY - 1),
        ];
        expected.sort();
        assert_eq!(plan, expected);
    }

    #[test]
    fn a_lease_rebuilds_restores_or_keeps_by_the_recorded_state() {
        let clean = PoolState {
            built: true,
            schema_dirty: false,
            data_dirty: false,
            tracked: true,
            current_format: true,
        };
        assert_eq!(reset_action(clean), ResetAction::Nothing);
        assert_eq!(
            reset_action(PoolState {
                data_dirty: true,
                ..clean
            }),
            ResetAction::Restore
        );
        for state in [
            PoolState {
                built: false,
                ..clean
            },
            PoolState {
                schema_dirty: true,
                data_dirty: true,
                ..clean
            },
            PoolState {
                tracked: false,
                ..clean
            },
            PoolState {
                current_format: false,
                ..clean
            },
        ] {
            assert_eq!(reset_action(state), ResetAction::Rebuild, "{state:?}");
        }
    }

    #[test]
    fn lock_keys_spread_over_the_pool() {
        let fp = "0123456789abcdef";
        assert_eq!(lock_key(fp, 0), 0x0123_4567);
        assert_eq!(lock_key(fp, 5), 0x0123_456c);
        assert_eq!(lock_key("ffffffff00000000", 1), 0);
        let keys: std::collections::HashSet<i32> =
            (0..POOL_SIZE).map(|n| lock_key(fp, n)).collect();
        assert_eq!(keys.len(), usize::try_from(POOL_SIZE).unwrap());
    }

    #[test]
    fn last_use_marks_parse() {
        assert_eq!(
            last_used(Some("ro-test last used 1765000000")),
            Some(1_765_000_000)
        );
        assert_eq!(last_used(Some("something else")), None);
        assert_eq!(last_used(None), None);
    }

    #[test]
    fn fingerprint_covers_schema_version_name_and_content_of_every_migration() {
        let set: Vec<MigrationId> = vec![
            m("content", 0, "baseline", b"a"),
            m("game", 0, "baseline", b"b"),
        ];
        let base = fingerprint(&set);
        assert_eq!(base.len(), FINGERPRINT_LEN);
        assert_eq!(base, fingerprint(&set), "deterministic");
        let variants: Vec<Vec<MigrationId>> = vec![
            vec![
                m("content", 0, "baseline", b"a"),
                m("game", 0, "baseline", b"c"),
            ],
            vec![
                m("content", 0, "baseline", b"a"),
                m("game", 0, "start", b"b"),
            ],
            vec![
                m("content", 0, "baseline", b"a"),
                m("game", 1, "baseline", b"b"),
            ],
            vec![
                m("content", 0, "baseline", b"a"),
                m("content", 0, "baseline", b"b"),
            ],
            vec![m("content", 0, "baseline", b"a")],
            vec![
                m("content", 0, "baseline", b"a"),
                m("game", 0, "baseline", b"b"),
                m("game", 1, "more", b"d"),
            ],
            // field boundaries cannot shift
            vec![
                m("content", 0, "baselin", b"ea"),
                m("game", 0, "baseline", b"b"),
            ],
        ];
        for v in variants {
            assert_ne!(fingerprint(&v), base, "{v:?}");
        }
    }

    #[test]
    fn current_fingerprint_hashes_both_migration_folders() {
        let set = embedded_migrations();
        // vacuum guard: both folders contribute their baseline
        assert!(
            set.iter()
                .any(|x| x.0 == "content" && x.1 == crate::BASELINE_VERSION)
        );
        assert!(
            set.iter()
                .any(|x| x.0 == "game" && x.1 == crate::BASELINE_VERSION)
        );
        let current = current_fingerprint();
        assert_eq!(current, fingerprint(&set));
        assert!(fingerprint_of(&tx_name(&current)).is_some());
    }

    #[test]
    fn absent_or_blank_test_url_is_an_error_naming_env_example() {
        for value in [None, Some(String::new()), Some("  \t".to_owned())] {
            let message = test_db_url_from(value).unwrap_err();
            assert!(
                message.contains(".env.example") && message.contains("never skip"),
                "{message}"
            );
        }
        assert_eq!(
            test_db_url_from(Some("postgres://h/db".to_owned())).as_deref(),
            Ok("postgres://h/db")
        );
    }

    #[test]
    fn refuses_to_drop_names_it_did_not_generate() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        // The options are never used: the name check fails first (a port nothing listens on).
        let admin = PgConnectOptions::new().port(1);
        for name in [
            "rizeonline_test",
            "rizeonline_dev",
            "hdko_ref",
            "rizeonline_test_keep",
        ] {
            let err = rt.block_on(drop_database(&admin, name)).unwrap_err();
            assert!(err.contains("refusing"), "{err}");
        }
    }

    #[test]
    fn database_replaced_in_url() {
        assert_eq!(
            with_database("postgres://u:p@h:5432/a", "b"),
            "postgres://u:p@h:5432/b"
        );
        assert_eq!(
            with_database("postgres://u:p@h/a?x=1", "b"),
            "postgres://u:p@h/b?x=1"
        );
        assert_eq!(with_database("postgres://u:p@h", "b"), "postgres://u:p@h/b");
    }
}

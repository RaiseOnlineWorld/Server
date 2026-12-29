//! Migration runner. Two schemas, two tracking tables: `content._sqlx_migrations` and
//! `game._sqlx_migrations`, so neither folder counts the other's versions as missing (spec 6.4).
//! The migration files are embedded in the binary; the folders are not needed at run time.
//!
//! Baseline (decision K100): each folder starts with `0000_baseline.sql`, the squash of the
//! archived migrations in `migrations/archive/<schema>/`. A new database is built from the
//! baseline. A database that applied the whole archived chain is never rebuilt: `migrate_all`
//! replaces its archived tracking rows by one row for the baseline (version 0, the baseline's
//! checksum) and keeps the rows of later migrations of the folder; [`schema_versions_match`]
//! already treats such a database as having the baseline. A database that applied only part of the
//! archived chain first gets the rest of it (the archived migrations stay embedded), then the
//! baseline row.

use sqlx::migrate::Migrator;
use sqlx::{Connection, PgConnection, PgExecutor, PgPool};

use crate::DbError;

// Stamp of the migration set, exported by `build.rs`. Reading it here makes the set an input of
// this crate that rustc reports, so a compile cache keys the crate on it. The `sqlx::migrate!`
// calls below list the folders themselves, which rustc does not report.
const _: &str = env!("RO_MIGRATION_SET_STAMP");

static CONTENT: Migrator = sqlx::migrate!("../../migrations/content");
static GAME: Migrator = sqlx::migrate!("../../migrations/game");
/// The migrations squashed into the baselines. Never run: their versions and checksums only
/// recognise a database that applied the archived chain.
static ARCHIVED_CONTENT: Migrator = sqlx::migrate!("../../migrations/archive/content");
static ARCHIVED_GAME: Migrator = sqlx::migrate!("../../migrations/archive/game");

/// Version of the baseline migration in both folders.
pub const BASELINE_VERSION: i64 = 0;

/// Session-level advisory lock held for the whole of `migrate_all`, so two servers starting at the
/// same time cannot race on `CREATE SCHEMA`. It is distinct from the lock sqlx takes per migrator.
pub const MIGRATE_LOCK_KEY: i64 = 0x524F_5F4D_4947_5241; // "RO_MIGRA"

struct Schema {
    name: SchemaName,
    migrator: &'static Migrator,
    archived: &'static Migrator,
    set_search_path: &'static str,
    tracking_table: &'static str,
}

/// Which schema a [`Schema`] is; selects the checked query that reads its tracking table.
#[derive(Clone, Copy)]
enum SchemaName {
    Content,
    Game,
}

// scripts/sqlx-prepare.ps1 mirrors this bootstrap (create both schemas, then each migration folder
// with its own search_path and tracking table) to build the `.sqlx/` data without compiling this
// crate. Keep the two in step.
const SCHEMAS: [Schema; 2] = [
    Schema {
        name: SchemaName::Content,
        migrator: &CONTENT,
        archived: &ARCHIVED_CONTENT,
        set_search_path: "SET search_path TO content",
        tracking_table: "content._sqlx_migrations",
    },
    Schema {
        name: SchemaName::Game,
        migrator: &GAME,
        archived: &ARCHIVED_GAME,
        set_search_path: "SET search_path TO game",
        tracking_table: "game._sqlx_migrations",
    },
];

/// How the database compares with the migrations embedded in this binary. When several schemas
/// disagree, the more severe status wins (the variants are ordered by severity).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SchemaStatus {
    /// Every embedded migration is applied, with matching checksums, and nothing else is.
    UpToDate,
    /// Embedded migrations are pending (this includes an empty database without schemas).
    Behind,
    /// The database holds migrations this binary does not know: it is newer than the server.
    Ahead,
    /// A migration is recorded as failed (`success = false`) and needs manual repair.
    Dirty,
    /// An applied migration's checksum differs from the embedded file: an applied file was edited.
    ChecksumMismatch,
}

impl SchemaStatus {
    /// Only `UpToDate` is a match; the server must not boot against anything else.
    pub fn is_match(self) -> bool {
        self == Self::UpToDate
    }
}

/// Creates the `content` and `game` schemas if needed and applies the pending migrations of both.
///
/// Safe to call repeatedly and concurrently (from several processes). The work runs on a dedicated
/// connection that is detached from the pool and closed afterwards, so the `search_path` it sets
/// never leaks to a pooled connection. An unknown-newer database or a changed checksum is an error.
pub async fn migrate_all(pool: &PgPool) -> Result<(), DbError> {
    let mut conn = pool.acquire().await?.detach();
    let result = run_all(&mut conn).await;
    let closed = conn.close().await;
    result?;
    closed?;
    Ok(())
}

async fn run_all(conn: &mut PgConnection) -> Result<(), DbError> {
    // runtime: a lock statement, DDL and session settings (K81)
    // A migration takes as long as it takes, whatever limit the pool gives its statements
    // (`PoolSettings::for_server`); the connection is closed afterwards.
    sqlx::query("SET statement_timeout = 0")
        .execute(&mut *conn)
        .await?;
    sqlx::query("SELECT pg_advisory_lock($1)")
        .bind(MIGRATE_LOCK_KEY)
        .execute(&mut *conn)
        .await?;
    sqlx::query("CREATE SCHEMA IF NOT EXISTS content")
        .execute(&mut *conn)
        .await?;
    sqlx::query("CREATE SCHEMA IF NOT EXISTS game")
        .execute(&mut *conn)
        .await?;
    for schema in &SCHEMAS {
        sqlx::query(schema.set_search_path)
            .execute(&mut *conn)
            .await?;
        rebaseline(conn, schema).await?;
        // `run_direct` instead of `run`: `run(&mut conn)` makes the future non-Send (higher-ranked
        // `Acquire` bound; boxing it as `dyn Future + Send` was tried and does not compile), and
        // migrate_all must be callable from spawned tasks. `run_direct` is public but doc-hidden,
        // so it carries no stability promise: sqlx is pinned exactly in the workspace and an
        // upgrade must re-check this call (the build or the Send test fails if it changes).
        schema.migrator.run_direct(None, &mut *conn, false).await?;
    }
    Ok(())
}

/// One embedded migration as `(schema, version, description, checksum)`: what identifies the file
/// (name = version + description) and its content (the checksum is sqlx's SHA-384 of the SQL).
#[cfg(feature = "test-support")]
pub(crate) type MigrationId = (&'static str, i64, &'static str, &'static [u8]);

/// Every embedded migration of both schemas, in apply order. The test databases are keyed by a
/// fingerprint of this list.
#[cfg(feature = "test-support")]
pub(crate) fn embedded_migrations() -> Vec<MigrationId> {
    let mut out = Vec::new();
    for schema in &SCHEMAS {
        for m in schema.migrator.iter() {
            out.push((
                schema_label(schema.name),
                m.version,
                &*m.description,
                &*m.checksum,
            ));
        }
    }
    out
}

/// Applies the ARCHIVED migration chain (what a database migrated before K100 holds), for the
/// tests of the baseline takeover. Test support only.
#[cfg(feature = "test-support")]
pub async fn apply_archived_chain(pool: &PgPool) -> Result<(), DbError> {
    apply_archived_chain_partly(pool, 0).await
}

/// Like [`apply_archived_chain`], but leaves out the last `content_left_out` archived migrations of
/// the `content` folder (a database migrated by a server that stopped half way). Test support only.
#[cfg(feature = "test-support")]
pub async fn apply_archived_chain_partly(
    pool: &PgPool,
    content_left_out: usize,
) -> Result<(), DbError> {
    let mut conn = pool.acquire().await?.detach();
    let result = async {
        // runtime: DDL and a session setting (K81)
        sqlx::query("CREATE SCHEMA IF NOT EXISTS content")
            .execute(&mut conn)
            .await?;
        sqlx::query("CREATE SCHEMA IF NOT EXISTS game")
            .execute(&mut conn)
            .await?;
        for schema in &SCHEMAS {
            sqlx::query(schema.set_search_path)
                .execute(&mut conn)
                .await?;
            let left_out = match schema.name {
                SchemaName::Content => content_left_out,
                SchemaName::Game => 0,
            };
            let archived = schema.archived;
            let keep = archived.migrations.len().saturating_sub(left_out);
            // `Migrator`'s fields are public but doc-hidden; sqlx is pinned exactly (see run_all).
            let part = Migrator {
                migrations: std::borrow::Cow::Owned(
                    archived.migrations.iter().take(keep).cloned().collect(),
                ),
                ignore_missing: archived.ignore_missing,
                locking: archived.locking,
                no_tx: archived.no_tx,
                table_name: archived.table_name.clone(),
                create_schemas: archived.create_schemas.clone(),
            };
            part.run_direct(None, &mut conn, false).await?;
        }
        Ok::<(), DbError>(())
    }
    .await;
    let closed = conn.close().await;
    result?;
    closed?;
    Ok(())
}

/// Applies the embedded migrations of both folders except `held_back`, given as `(schema, version)` with the
/// schema `"content"` or `"game"`: a database of a branch that has not joined another one yet, whose migrations
/// are numbered below its own (P9-343, the drill of the migration order at a join). [`migrate_all`] applies the
/// held-back ones afterwards. Test support only.
#[cfg(feature = "test-support")]
pub async fn apply_all_but(pool: &PgPool, held_back: &[(&str, i64)]) -> Result<(), DbError> {
    let mut conn = pool.acquire().await?.detach();
    let result = async {
        // runtime: DDL and a session setting (K81)
        sqlx::query("CREATE SCHEMA IF NOT EXISTS content")
            .execute(&mut conn)
            .await?;
        sqlx::query("CREATE SCHEMA IF NOT EXISTS game")
            .execute(&mut conn)
            .await?;
        for schema in &SCHEMAS {
            sqlx::query(schema.set_search_path)
                .execute(&mut conn)
                .await?;
            let label = schema_label(schema.name);
            let all = schema.migrator;
            // `Migrator`'s fields are public but doc-hidden; sqlx is pinned exactly (see run_all).
            let part = Migrator {
                migrations: std::borrow::Cow::Owned(
                    all.migrations
                        .iter()
                        .filter(|m| !held_back.contains(&(label, m.version)))
                        .cloned()
                        .collect(),
                ),
                ignore_missing: all.ignore_missing,
                locking: all.locking,
                no_tx: all.no_tx,
                table_name: all.table_name.clone(),
                create_schemas: all.create_schemas.clone(),
            };
            part.run_direct(None, &mut conn, false).await?;
        }
        Ok::<(), DbError>(())
    }
    .await;
    let closed = conn.close().await;
    result?;
    closed?;
    Ok(())
}

/// Replaces the archived tracking rows of a database that applied the whole archived chain by one
/// row for the baseline (K100), keeping the rows of later migrations of the folder. A database on
/// part of the chain first gets the rest of it. Runs under the migration lock, with the schema's
/// `search_path` set, before the schema's migrator.
async fn rebaseline(conn: &mut PgConnection, schema: &Schema) -> Result<(), DbError> {
    if !tracking_exists(&mut *conn, schema).await? {
        return Ok(());
    }
    let archived = archived_of(schema);
    let current = current_of(schema);
    let mut rows = applied(&mut *conn, schema.name).await?;
    let mut chain = archived_chain(&archived, &current, &rows);
    if chain == ArchivedChain::Partial {
        // Finish the archived chain the way the server that started it would have.
        schema.archived.run_direct(None, &mut *conn, false).await?;
        rows = applied(&mut *conn, schema.name).await?;
        chain = archived_chain(&archived, &current, &rows);
    }
    match chain {
        ArchivedChain::NotOnIt => Ok(()),
        ArchivedChain::Partial => Err(DbError::ArchivedChain(format!(
            "schema `{}` is still on part of the archived migrations after finishing them (versions {:?})",
            schema_label(schema.name),
            rows.iter().map(|r| r.version).collect::<Vec<_>>()
        ))),
        ArchivedChain::Complete => {
            let baseline = baseline_of(schema)?;
            let mut tx = conn.begin().await?;
            for (version, checksum) in &archived {
                match schema.name {
                    SchemaName::Content => {
                        sqlx::query!(
                            "DELETE FROM content._sqlx_migrations WHERE version = $1 AND checksum = $2",
                            *version,
                            *checksum
                        )
                        .execute(&mut *tx)
                        .await?;
                    }
                    SchemaName::Game => {
                        sqlx::query!(
                            "DELETE FROM game._sqlx_migrations WHERE version = $1 AND checksum = $2",
                            *version,
                            *checksum
                        )
                        .execute(&mut *tx)
                        .await?;
                    }
                }
            }
            match schema.name {
                SchemaName::Content => {
                    sqlx::query!(
                        "INSERT INTO content._sqlx_migrations (version, description, success, checksum, execution_time) VALUES ($1, $2, true, $3, 0)",
                        baseline.version,
                        &*baseline.description,
                        &*baseline.checksum
                    )
                    .execute(&mut *tx)
                    .await?;
                }
                SchemaName::Game => {
                    sqlx::query!(
                        "INSERT INTO game._sqlx_migrations (version, description, success, checksum, execution_time) VALUES ($1, $2, true, $3, 0)",
                        baseline.version,
                        &*baseline.description,
                        &*baseline.checksum
                    )
                    .execute(&mut *tx)
                    .await?;
                }
            }
            tx.commit().await?;
            Ok(())
        }
    }
}

fn schema_label(name: SchemaName) -> &'static str {
    match name {
        SchemaName::Content => "content",
        SchemaName::Game => "game",
    }
}

/// The baseline migration of a schema's folder.
fn baseline_of(schema: &Schema) -> Result<&'static sqlx::migrate::Migration, DbError> {
    schema
        .migrator
        .iter()
        .find(|m| m.version == BASELINE_VERSION && !m.migration_type.is_down_migration())
        .ok_or_else(|| {
            DbError::ArchivedChain(format!(
                "migrations/{} has no baseline (version {BASELINE_VERSION})",
                schema_label(schema.name)
            ))
        })
}

/// `(version, checksum)` of every migration of a schema's folder (baseline included).
fn current_of(schema: &Schema) -> Vec<(i64, &'static [u8])> {
    schema
        .migrator
        .iter()
        .filter(|m| !m.migration_type.is_down_migration())
        .map(|m| (m.version, &*m.checksum))
        .collect()
}

/// `(version, checksum)` of every archived migration of a schema.
fn archived_of(schema: &Schema) -> Vec<(i64, &'static [u8])> {
    schema
        .archived
        .iter()
        .filter(|m| !m.migration_type.is_down_migration())
        .map(|m| (m.version, &*m.checksum))
        .collect()
}

/// Where a schema's tracking rows stand against the archived chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ArchivedChain {
    /// Empty, the baseline chain, or anything else the normal checks judge.
    NotOnIt,
    /// Every archived migration applied (matching checksums, successful); the other rows, if any,
    /// are later migrations of the folder (version above the baseline, matching checksum).
    Complete,
    /// Only archived migrations applied, but not all of them.
    Partial,
}

fn archived_chain(
    archived: &[(i64, &[u8])],
    current: &[(i64, &[u8])],
    applied: &[Applied],
) -> ArchivedChain {
    let matches = |set: &[(i64, &[u8])], a: &Applied| {
        set.iter()
            .any(|(v, c)| *v == a.version && *c == a.checksum.as_slice())
    };
    let is_archived = |a: &Applied| a.success && matches(archived, a);
    let is_later = |a: &Applied| a.success && a.version > BASELINE_VERSION && matches(current, a);
    if archived.is_empty() || !applied.iter().any(is_archived) {
        return ArchivedChain::NotOnIt;
    }
    let complete = archived.iter().all(|(v, c)| {
        applied
            .iter()
            .any(|a| a.success && a.version == *v && a.checksum.as_slice() == *c)
    });
    if complete && applied.iter().all(|a| is_archived(a) || is_later(a)) {
        ArchivedChain::Complete
    } else if !complete && applied.iter().all(is_archived) {
        ArchivedChain::Partial
    } else {
        ArchivedChain::NotOnIt
    }
}

async fn tracking_exists<'e>(
    executor: impl PgExecutor<'e>,
    schema: &Schema,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT to_regclass($1) IS NOT NULL AS "exists!""#,
        schema.tracking_table
    )
    .fetch_one(executor)
    .await
}

/// Compares the database with the embedded migrations. Never writes. `Behind` for pending
/// migrations, also on a database without any schema; see [`SchemaStatus`] for the other outcomes.
pub async fn schema_versions_match(pool: &PgPool) -> Result<SchemaStatus, DbError> {
    let mut worst = SchemaStatus::UpToDate;
    for schema in &SCHEMAS {
        let exists = tracking_exists(pool, schema).await?;
        let mut applied = if exists {
            applied(pool, schema.name).await?
        } else {
            Vec::new()
        };
        // The whole archived chain is the baseline (K100); migrate_all rewrites the rows. Part of
        // it is behind: migrate_all finishes it.
        let archived = archived_of(schema);
        match archived_chain(&archived, &current_of(schema), &applied) {
            ArchivedChain::Complete => {
                let baseline = baseline_of(schema)?;
                applied.retain(|a| {
                    !archived
                        .iter()
                        .any(|(v, c)| *v == a.version && *c == a.checksum.as_slice())
                });
                applied.push(Applied {
                    version: baseline.version,
                    checksum: baseline.checksum.to_vec(),
                    success: true,
                });
            }
            ArchivedChain::Partial => applied.clear(),
            ArchivedChain::NotOnIt => {}
        }
        let embedded: Vec<(i64, &[u8])> = schema
            .migrator
            .iter()
            .filter(|m| !m.migration_type.is_down_migration())
            .map(|m| (m.version, m.checksum.as_ref()))
            .collect();
        worst = worst.max(classify(&embedded, &applied));
    }
    Ok(worst)
}

struct Applied {
    version: i64,
    checksum: Vec<u8>,
    success: bool,
}

/// The rows of a schema's tracking table; one checked literal per schema (K81).
async fn applied<'e>(
    executor: impl PgExecutor<'e>,
    name: SchemaName,
) -> Result<Vec<Applied>, sqlx::Error> {
    match name {
        SchemaName::Content => {
            sqlx::query_as!(
                Applied,
                "SELECT version, checksum, success FROM content._sqlx_migrations"
            )
            .fetch_all(executor)
            .await
        }
        SchemaName::Game => {
            sqlx::query_as!(
                Applied,
                "SELECT version, checksum, success FROM game._sqlx_migrations"
            )
            .fetch_all(executor)
            .await
        }
    }
}

fn classify(embedded: &[(i64, &[u8])], applied: &[Applied]) -> SchemaStatus {
    let mut status = SchemaStatus::UpToDate;
    for a in applied {
        let this = match embedded.iter().find(|(v, _)| *v == a.version) {
            None => SchemaStatus::Ahead,
            Some((_, checksum)) if *checksum != a.checksum.as_slice() => {
                SchemaStatus::ChecksumMismatch
            }
            Some(_) if !a.success => SchemaStatus::Dirty,
            Some(_) => SchemaStatus::UpToDate,
        };
        status = status.max(this);
    }
    if embedded
        .iter()
        .any(|(v, _)| !applied.iter().any(|a| a.version == *v))
    {
        status = status.max(SchemaStatus::Behind);
    }
    status
}

#[cfg(test)]
mod tests {
    use super::*;

    fn applied(version: i64, checksum: &[u8], success: bool) -> Applied {
        Applied {
            version,
            checksum: checksum.to_vec(),
            success,
        }
    }

    #[test]
    fn archived_chain_is_complete_with_every_archived_migration_and_only_later_ones_besides() {
        let archived: Vec<(i64, &[u8])> = vec![(1, b"a"), (2, b"b")];
        let current: Vec<(i64, &[u8])> = vec![(0, b"base"), (13, b"n")];
        let chain = |a: &[Applied]| archived_chain(&archived, &current, a);
        assert_eq!(
            chain(&[applied(1, b"a", true), applied(2, b"b", true)]),
            ArchivedChain::Complete
        );
        // A later migration of the folder applied on top of the archived chain (e.g. content 0013).
        assert_eq!(
            chain(&[
                applied(1, b"a", true),
                applied(2, b"b", true),
                applied(13, b"n", true)
            ]),
            ArchivedChain::Complete
        );
        assert_eq!(chain(&[applied(1, b"a", true)]), ArchivedChain::Partial);
        // Not on it: empty, the baseline, a changed checksum, a failed row, an unknown version,
        // a later migration with another checksum, a later migration on a partial chain.
        assert_eq!(chain(&[]), ArchivedChain::NotOnIt);
        assert_eq!(chain(&[applied(0, b"base", true)]), ArchivedChain::NotOnIt);
        assert_eq!(
            chain(&[applied(1, b"x", true), applied(2, b"b", true)]),
            ArchivedChain::NotOnIt
        );
        assert_eq!(
            chain(&[applied(1, b"a", true), applied(2, b"b", false)]),
            ArchivedChain::NotOnIt
        );
        assert_eq!(
            chain(&[
                applied(1, b"a", true),
                applied(2, b"b", true),
                applied(3, b"c", true)
            ]),
            ArchivedChain::NotOnIt
        );
        assert_eq!(
            chain(&[
                applied(1, b"a", true),
                applied(2, b"b", true),
                applied(13, b"other", true)
            ]),
            ArchivedChain::NotOnIt
        );
        assert_eq!(
            chain(&[applied(1, b"a", true), applied(13, b"n", true)]),
            ArchivedChain::NotOnIt
        );
    }

    /// The baselines are exactly the header plus the archived files, concatenated in version order
    /// (the squash changed no byte of any migration).
    #[test]
    fn each_baseline_is_its_header_and_the_archive_concatenated() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../migrations");
        for schema in ["content", "game"] {
            let baseline = std::fs::read(root.join(schema).join("0000_baseline.sql")).unwrap();
            let mut files: Vec<std::path::PathBuf> =
                std::fs::read_dir(root.join("archive").join(schema))
                    .unwrap()
                    .map(|e| e.unwrap().path())
                    .collect();
            files.sort();
            // vacuum guard: the archive holds the squashed chain
            assert!(files.len() >= 9, "{schema}: {files:?}");
            let mut expected = format!(
                "-- Baseline of the `{schema}` schema (decision K100): the squash of the archived migrations\n\
                 -- migrations/archive/{schema}/*.sql, concatenated unchanged in version order. A database that already\n\
                 -- applied the whole archived chain gets this baseline marked as applied instead (ro-db migrate.rs);\n\
                 -- new databases are built from it. Later schema changes are new migrations next to this file.\n"
            )
            .into_bytes();
            for file in &files {
                let name = file.file_name().unwrap().to_string_lossy().into_owned();
                expected.extend(format!("\n-- ==== archived {name} ====\n\n").into_bytes());
                expected.extend(std::fs::read(file).unwrap());
            }
            assert!(
                baseline == expected,
                "{schema}: the baseline is not the archive concatenated"
            );
        }
    }

    #[test]
    fn both_folders_have_a_baseline_and_an_archive() {
        for schema in &SCHEMAS {
            let baseline = baseline_of(schema).unwrap();
            assert_eq!(baseline.version, BASELINE_VERSION);
            // vacuum guard: the archive holds the squashed chain
            assert!(
                archived_of(schema).len() >= 9,
                "{}",
                schema_label(schema.name)
            );
            assert!(
                archived_of(schema)
                    .iter()
                    .all(|(v, _)| *v > BASELINE_VERSION)
            );
        }
    }

    #[test]
    fn classification_covers_every_status() {
        let embedded: Vec<(i64, &[u8])> = vec![(1, b"a"), (2, b"b")];
        let c = |a: &[Applied]| classify(&embedded, a);
        assert_eq!(c(&[]), SchemaStatus::Behind);
        assert_eq!(c(&[applied(1, b"a", true)]), SchemaStatus::Behind);
        assert_eq!(
            c(&[applied(1, b"a", true), applied(2, b"b", true)]),
            SchemaStatus::UpToDate
        );
        assert_eq!(
            c(&[
                applied(1, b"a", true),
                applied(2, b"b", true),
                applied(3, b"c", true)
            ]),
            SchemaStatus::Ahead
        );
        assert_eq!(
            c(&[applied(1, b"a", true), applied(2, b"b", false)]),
            SchemaStatus::Dirty
        );
        assert_eq!(
            c(&[applied(1, b"x", true), applied(2, b"b", true)]),
            SchemaStatus::ChecksumMismatch
        );
        // Ahead and Behind together: the unknown version is the more severe finding.
        assert_eq!(
            c(&[applied(1, b"a", true), applied(3, b"c", true)]),
            SchemaStatus::Ahead
        );
    }
}

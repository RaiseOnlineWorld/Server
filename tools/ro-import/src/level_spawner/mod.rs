//! The seed command `level_spawner` (`ro-import level-spawner`; `spawn_point.md` section 7, K64, K78):
//! fills the server-owned 14h tables from the level export of a snapshot.
//!
//! It writes `spawn_group`, `spawn_point`, `spawn_point_entry`, `spawn_point_location`,
//! `zone_spawn_group` and, for time bosses and hour-window bosses, `event_definition`,
//! `event_schedule` and `event_spawn`. It is an explicit operator command of its own; `ro-import
//! import` never calls it and never writes these tables (R-DATA-4).
//!
//! It can run again, also after a client patch: it writes only rows the tables do not have yet, never
//! changes or deletes a row, and reports every row that differs from the seed, is missing, was blocked,
//! or whose actor the client no longer has (see [`diff`]). The report's `matches` decides the exit
//! code of the command.
//!
//! It takes the import's advisory lock (`IMPORT_LOCK_KEY`) for its transaction, so it never runs while
//! an import rewrites the NPC list it checks against, and locks the seed tables against other writers.

mod diff;
mod dropped;
mod events;
mod export;
mod parameters;
mod props;
mod report;
mod rewards;
mod room_events;
mod rooms;
mod rows;
mod seed;
mod seed_row;
mod settings;
mod slots;
mod store;
mod store_events;
mod write;

#[cfg(test)]
mod diff_tests;
#[cfg(test)]
mod export_tests;
#[cfg(test)]
mod inferno_tests;
#[cfg(test)]
mod room_events_tests;
#[cfg(test)]
mod seed_tests;

use std::path::PathBuf;
use std::sync::Arc;

use ro_db::PgPool;
use ro_util::ClientBuild;
use sqlx::{Connection, PgConnection};

pub use export::{LEVEL_EXPORT, LevelSpawners};
pub use report::{SeedReport, TableOutcome};
pub use store::REQUIRED_IMPORTS;

use crate::db::meta::IMPORT_LOCK_KEY;
use crate::error::ImportError;
use crate::snapshot::{ManifestLines, Snapshot};

/// Why a seed run failed. A failed run writes nothing.
#[derive(Debug, thiserror::Error)]
pub enum SeedError {
    #[error("database error: {0}")]
    Db(#[from] sqlx::Error),
    /// The snapshot or the level export cannot be read.
    #[error("{0}")]
    Export(#[from] ImportError),
    /// A table the seed checks against was not imported, or from another build.
    #[error("not imported from the build of the level export: {}; run `ro-import import` first", .0.join(", "))]
    NotImported(Vec<String>),
    /// A row of a seed table that cannot be read.
    #[error("{what}: {msg}")]
    Source { what: String, msg: String },
    #[error("reading the level export stopped: {0}")]
    Task(String),
}

/// Where the level export is.
#[derive(Debug, Clone)]
pub struct SpawnerOptions {
    /// The directory of all snapshots (`data/builds`).
    pub builds_dir: PathBuf,
    pub build: ClientBuild,
}

/// Reads the level export of the snapshot and seeds the tables, in one transaction.
pub async fn run_level_spawner(
    pool: &PgPool,
    options: &SpawnerOptions,
) -> Result<SeedReport, SeedError> {
    let reading = options.clone();
    let levels = tokio::task::spawn_blocking(move || read_export(&reading))
        .await
        .map_err(|e| SeedError::Task(e.to_string()))??;
    let mut conn = pool.acquire().await?;
    let mut tx = conn.begin().await?;
    let report = seed_tables(&mut tx, &levels, options.build.as_str()).await?;
    tx.commit().await?;
    Ok(report)
}

/// The spawner actors of every level line of the snapshot's level export, checked against the
/// manifest while they are read.
pub fn read_export(options: &SpawnerOptions) -> Result<Vec<LevelSpawners>, ImportError> {
    let snapshot = Snapshot::open(
        &options.builds_dir.join(options.build.as_str()),
        &options.build,
    )?;
    let files = snapshot.resolve(&[LEVEL_EXPORT.to_owned()])?;
    let mut levels = Vec::new();
    for entry in &files {
        let name: Arc<str> = Arc::from(entry.path.as_str());
        let mut lines = ManifestLines::open(&snapshot, entry)?;
        let mut text = Vec::new();
        for line in 1.. {
            if !lines.next_line(&mut text)? {
                break;
            }
            if let Some(level) = export::read_line(&name, line, &text)? {
                levels.push(level);
            }
        }
    }
    Ok(levels)
}

async fn seed_tables(
    conn: &mut PgConnection,
    levels: &[LevelSpawners],
    build: &str,
) -> Result<SeedReport, SeedError> {
    // runtime: lock statement (K81). READ COMMITTED: every later statement takes its snapshot after
    // the lock was granted.
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(IMPORT_LOCK_KEY)
        .execute(&mut *conn)
        .await?;
    store::require_imported(conn, build).await?;
    store::lock_seed_tables(conn).await?;
    let (icons, kinds) = store::item_icons(conn).await?;
    let context = seed::Context {
        zone_levels: store::zone_levels(conn).await?,
        known_npcs: store::known_npcs(conn).await?,
        known_items: store::known_items(conn).await?,
        item_icons: icons,
        item_kinds: kinds,
        calendar: store::calendar(conn).await?,
        room_events: &room_events::EVENTS,
    };
    let seed = seed::seed(levels, &context);
    let tables = store::tables(conn).await?;
    let plan = diff::plan(&seed, &tables);
    write::write(conn, &plan).await?;
    Ok(SeedReport::of(&plan))
}

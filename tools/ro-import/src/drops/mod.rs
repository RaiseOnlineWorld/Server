//! The drop copy (K61, K79) and the report `drop_coverage` (`monster_drop_slot.md` 2d, 2e;
//! `exchange_reward.md` 2c).
//!
//! The copy (`ro-import copy-drops`) translates the client's display lists into the operator tables
//! once and can run again: it writes the rows of monsters, chests and groups the tables do not have
//! yet, never changes an operator edit unless `--overwrite` says so, and reports every difference
//! (see [`diff`]). A slot it inserts starts with the chance our recordings and decisions give it for the
//! client build the lists were imported from, else 0 (K238; see [`official`]), a chest reward with the placeholder of K172 (see [`seed`]); a
//! value the table holds is never changed, also not by `--overwrite`. It is an explicit operator
//! command of its own; `ro-import import` never calls it and never writes an operator table
//! (R-DATA-4).
//!
//! The report (`ro-import drop-coverage`) only reads.
//!
//! Both take the import's advisory lock (`IMPORT_LOCK_KEY`) before they read, so neither runs while
//! an import rewrites the display lists: the copy exclusively for its transaction, the report shared
//! for its session, before its read-only snapshot starts.

mod coverage;
mod coverage_display;
mod diff;
mod official;
mod report;
mod rows;
mod seed;
mod seed_row;
mod store;
mod write;

use std::collections::BTreeSet;

use ro_db::PgPool;
use sqlx::{Connection, PgConnection};

pub use coverage::{AttributeDifference, ChestWeights, Coverage, DropCoverage, Unrated};
pub use coverage_display::DropSummary;
pub use report::{CopyReport, TableOutcome};
pub use rows::{
    Attributes, CandidateSettings, ChestCandidate, DisplayLists, DisplayRow, DropGroup,
    DropTableLink, GroupMember, MonsterSlot, OperatorRows, PoolMember, Reward, Target,
};
pub use seed::{
    EQUAL_WEIGHT, EVERY_ZONE, ITEM_FLAG_NONE, LEVEL_MAXIMUM_ANY, LEVEL_MINIMUM_ANY,
    MONSTER_GROUP_CELLS, MONSTER_GROUP_ID_MAXIMUM, MONSTER_GROUP_MEMBERS_READ,
    MONSTER_MEMBER_AMOUNT_MAXIMUM, MONSTER_SLOTS_MAXIMUM, NATION_ALL, NO_RUNE,
    PLACEHOLDER_CHANCE_BASIS_POINTS, POOL_ID_MAXIMUM, UNMEASURED_DROP_RATE,
};

use crate::db::meta::{IMPORT_LOCK_KEY, lock_for_report};

/// Why a copy or a report failed. A failed copy writes nothing.
#[derive(Debug, thiserror::Error)]
pub enum DropError {
    #[error("database error: {0}")]
    Db(#[from] sqlx::Error),
    /// A display list has never been imported: an empty list would look like a complete copy.
    #[error("not imported yet: {}; run `ro-import import` first", .0.join(", "))]
    NotImported(Vec<String>),
    /// The display lists are of client builds that differ (`content.import_meta`): a slot number would
    /// mean another row in each.
    #[error("the display lists were imported from more than one client build: {}; import them again", .0.join(", "))]
    MixedBuilds(Vec<String>),
    /// No chance file of this client build is built in (`data/official-values`): the chances of another
    /// build's lists would land on the wrong slots.
    #[error("no chance file of client build {0} is built into ro-import (data/official-values)")]
    NoChances(String),
    /// A row the copy cannot translate or read.
    #[error("{table}, {key}: {msg}")]
    Source {
        table: String,
        key: String,
        msg: String,
    },
}

/// How the copy treats rows that differ from the client lists.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CopyOptions {
    /// Replace the copied columns of different rows and write the missing rows of known owners. The
    /// operator values of a replaced row are kept; rows that are not in the client lists are never
    /// touched.
    pub overwrite: bool,
}

/// Copies the display lists into the operator tables, in one transaction.
pub async fn run_drop_copy(pool: &PgPool, options: &CopyOptions) -> Result<CopyReport, DropError> {
    let mut conn = pool.acquire().await?;
    let mut tx = conn.begin().await?;
    let report = copy(&mut tx, options).await?;
    tx.commit().await?;
    Ok(report)
}

async fn copy(conn: &mut PgConnection, options: &CopyOptions) -> Result<CopyReport, DropError> {
    // READ COMMITTED: every later statement takes its snapshot after this lock was granted.
    // runtime: a lock statement (K81)
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(IMPORT_LOCK_KEY)
        .execute(&mut *conn)
        .await?;
    store::require_imported(conn).await?;
    let build = store::display_build(conn).await?;
    let official = official::OfficialChances::for_build(&build)?;
    store::lock_operator_tables(conn).await?;
    let lists = store::display_lists(conn).await?;
    let seed = seed::seed(&lists, &official)?;
    let current = store::operator_rows(conn).await?;
    let rows = &seed.rows;
    let referred: BTreeSet<i32> = rows
        .slots
        .iter()
        .filter_map(|s| s.target.item_id())
        .chain(rows.monster_members.iter().map(|m| m.item_id))
        .chain(rows.chest_members.iter().map(|m| m.item_id))
        .chain(rows.candidates.iter().flat_map(|c| {
            [Some(c.required_item_id), c.reward.target().item_id()]
                .into_iter()
                .flatten()
        }))
        .collect();
    let known = store::known_items(conn, &referred).await?;
    let plan = diff::plan(&seed, &current, &known, options.overwrite);
    write::write(conn, &plan).await?;
    Ok(CopyReport::of(&plan, options.overwrite))
}

/// The report `drop_coverage`, read in one read-only snapshot taken after the import lock was
/// granted, so a report that waited for an import reads its result.
pub async fn run_drop_coverage(pool: &PgPool) -> Result<DropCoverage, DropError> {
    // Closed at the end, so the session lock never stays with a pooled connection.
    let mut conn = pool.acquire().await?.detach();
    let result = read_coverage(&mut conn).await;
    let closed = conn.close().await;
    let coverage = result?;
    closed?;
    Ok(coverage)
}

async fn read_coverage(conn: &mut PgConnection) -> Result<DropCoverage, DropError> {
    lock_for_report(conn).await?;
    // runtime: transaction control (K81)
    let mut tx = conn
        .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .await?;
    store::require_imported(&mut tx).await?;
    let lists = store::display_lists(&mut tx).await?;
    let rows = store::operator_rows(&mut tx).await?;
    // read only: ending the transaction either way changes nothing
    tx.rollback().await?;
    Ok(coverage::coverage(&lists, &rows))
}

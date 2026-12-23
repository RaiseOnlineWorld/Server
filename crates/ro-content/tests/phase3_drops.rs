//! The monster drop tables read the way the client's own drop generator reads them (Phase 3 Task 13b;
//! `GiveNpcHaveItem` body 0x1457921B0, `docs/phase-3/formulas-progression-loot.md` §5.3, §5.4; K141,
//! K143, K144): the bounds of migration content 0022 and the boot checks and loaded values of
//! `load_content`. `RO_TEST_DB_URL` is mandatory (db category, never skipped).
//!
//! The table checks run in the rollback database (`TestDb::tx`): a refused statement aborts the test's
//! transaction, so every refusal is the last statement of its own `TestDb::tx()` and is asserted by
//! SQLSTATE and constraint name. The loader runs on a pooled database (`load_content` sets its own
//! transaction); a loader test that must store a row the table's check refuses drops that check
//! first, so it proves the loader does not depend on the check.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use ro_content::{
    ContentError, DropGroupId, DropRate, DropReward, DropRowKey, DropRowProblem, GroupFill,
    MemberConditions, Nation, RuneLayout, load_content,
};
use ro_db::PgPool;
use ro_db::test_support::TestDb;
use ro_protocol::enums::{ERuinType, ItemFlag};
use ro_util::{ItemId, NpcId, ZoneId};
use sqlx::AssertSqlSafe;

#[path = "phase3_drops/loader.rs"]
mod loader;
#[path = "phase3_drops/table_checks.rs"]
mod table_checks;

const BUILD: &str = "2026-12-04";
const KNIFE: i32 = 110_010_041;
const POTION: i32 = 389_020_000;
const MONSTER: i32 = 1001;
const GROUP: i32 = 55_001;
/// A zone the baseline seeds (`content.zone_definition`, Dorion).
const DORION: i32 = 7000;
/// SQLSTATE of a violated CHECK constraint.
const CHECK_VIOLATION: &str = "23514";

// ------------------------------------------------------------------------------------ helpers

async fn exec(pool: &PgPool, sql: &str) {
    sqlx::raw_sql(AssertSqlSafe(sql.to_owned()))
        .execute(pool)
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"));
}

/// Inserts one row into `content.<table>`: every NOT NULL column without a default that `set` does
/// not name gets 0, '' or false (a column with a default gets it); `set` holds `(column, SQL literal)`.
async fn insert(pool: &PgPool, table: &str, set: &[(&str, String)]) {
    let columns: Vec<(String, String)> = sqlx::query_as(
        "SELECT column_name::text, data_type::text FROM information_schema.columns \
         WHERE table_schema = 'content' AND table_name = $1 AND is_nullable = 'NO' \
         AND column_default IS NULL ORDER BY ordinal_position",
    )
    .bind(table)
    .fetch_all(pool)
    .await
    .unwrap();
    assert!(!columns.is_empty(), "no table content.{table}");
    let mut names = Vec::new();
    let mut values = Vec::new();
    for (name, data_type) in &columns {
        names.push(name.clone());
        values.push(match set.iter().find(|(n, _)| n == name) {
            Some((_, literal)) => literal.clone(),
            None if data_type == "text" => "''".to_owned(),
            None if data_type == "boolean" => "false".to_owned(),
            None => "0".to_owned(),
        });
    }
    for (name, literal) in set {
        if !names.iter().any(|n| n == name) {
            names.push((*name).to_owned());
            values.push(literal.clone());
        }
    }
    exec(
        pool,
        &format!(
            "INSERT INTO content.{table} ({}) VALUES ({})",
            names.join(", "),
            values.join(", ")
        ),
    )
    .await;
}

fn v(value: impl ToString) -> String {
    value.to_string()
}

/// A pooled database with the build row and the given items.
async fn content_db(items: &[i32]) -> TestDb {
    let db = TestDb::pooled().await;
    exec(
        db.pool(),
        &format!(
            "INSERT INTO content.build_info VALUES (1, '{BUILD}'); {}",
            ro_content::test_support::NO_PREMIUM_OVERRIDES
        ),
    )
    .await;
    for id in items {
        insert(db.pool(), "item", &[("item_id", v(id))]).await;
    }
    db
}

async fn monster(pool: &PgPool, npc: i32, drop_table_id: i32) {
    insert(pool, "npc_template", &[("npc_id", v(npc))]).await;
    insert(
        pool,
        "monster_drop_table",
        &[("npc_id", v(npc)), ("drop_table_id", v(drop_table_id))],
    )
    .await;
}

async fn slot(pool: &PgPool, table: i32, number: i32, target: &str, value: i32, rate: Option<i32>) {
    let mut set = vec![
        ("drop_table_id", v(table)),
        ("slot_number", v(number)),
        (target, v(value)),
    ];
    if let Some(rate) = rate {
        set.push(("drop_rate", v(rate)));
    }
    insert(pool, "monster_drop_slot", &set).await;
}

async fn group(pool: &PgPool, id: i32) {
    insert(pool, "monster_drop_group", &[("drop_group_id", v(id))]).await;
}

/// A member of `group` with amount 1 and weight 1 plus the columns in `set`.
async fn member(pool: &PgPool, group: i32, number: i32, item: i32, set: &[(&str, String)]) {
    let mut all = vec![
        ("drop_group_id", v(group)),
        ("member_number", v(number)),
        ("item_id", v(item)),
        ("amount", v(1)),
        ("weight", v(1)),
    ];
    for (name, value) in set {
        all.retain(|(n, _)| n != name);
        all.push((*name, value.clone()));
    }
    insert(pool, "monster_drop_group_item", &all).await;
}

/// Drops `constraint` of `table` if it exists, so a row it would refuse can reach the loader.
async fn without_check(pool: &PgPool, table: &str, constraint: &str) {
    exec(
        pool,
        &format!("ALTER TABLE content.{table} DROP CONSTRAINT IF EXISTS {constraint};"),
    )
    .await;
}

/// The row and problem of the loader's `DropRow` error.
#[track_caller]
fn drop_row(result: Result<ro_content::Content, ContentError>) -> (DropRowKey, DropRowProblem) {
    match result {
        Ok(_) => panic!("loaded"),
        Err(ContentError::DropRow { row, problem }) => (row, problem),
        Err(other) => panic!("{other}"),
    }
}

fn slot_key(drop_table_id: i32, slot_number: i32) -> DropRowKey {
    DropRowKey::Slot {
        drop_table_id,
        slot_number,
    }
}

fn member_key(drop_group_id: i32, member_number: i32) -> DropRowKey {
    DropRowKey::Member {
        drop_group_id,
        member_number,
    }
}

// ------------------------------------------------------------------------------------ ro-import

#[test]
fn the_copys_lottery_bounds_are_the_loaders() {
    // K172 review: `ro-import copy-drops` splits a group's cells with its own copies of the lottery's
    // bounds (ro-import does not depend on ro-content); both must stay the generator's (`fpl` §5.3).
    assert_eq!(
        usize::try_from(ro_content::LOTTERY_CELLS).unwrap(),
        ro_import::drops::MONSTER_GROUP_CELLS
    );
    assert_eq!(
        ro_content::GROUP_MEMBER_LIMIT,
        ro_import::drops::MONSTER_GROUP_MEMBERS_READ
    );
    // Vacuum guard: the bounds are the generator's, not two zeros that agree.
    assert_eq!(
        (
            ro_import::drops::MONSTER_GROUP_CELLS,
            ro_import::drops::MONSTER_GROUP_MEMBERS_READ
        ),
        (10_000, 251)
    );
}

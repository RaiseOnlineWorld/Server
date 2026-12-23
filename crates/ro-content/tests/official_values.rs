//! The official values of our recordings (K238, K239): the tracked files of `data/official-values/`
//! against a migrated database, and what a generated migration does to rows an operator changed.
//! The generator's own tests: `tools/capture-content/test_generate.py`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test"
)]

use std::fs;
use std::path::{Path, PathBuf};

use ro_db::PgPool;
use ro_db::test_support::TestDb;

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The first cells of each row of a tracked file; no quoted cell stands among them.
fn rows(name: &str, cells: usize) -> Vec<Vec<String>> {
    fs::read_to_string(repository().join("data/official-values").join(name))
        .unwrap()
        .lines()
        .skip(1)
        .map(|line| line.split(',').take(cells).map(str::to_owned).collect())
        .collect()
}

fn migration(name: &str) -> String {
    fs::read_to_string(repository().join("migrations/content").join(name)).unwrap()
}

async fn text(pool: &PgPool, sql: &str) -> String {
    sqlx::query_scalar::<_, Option<String>>(sqlx::AssertSqlSafe(sql.to_owned()))
        .fetch_one(pool)
        .await
        .unwrap()
        .unwrap_or_else(|| "NULL".to_owned())
}

/// Runs a script as the migrator does: in one transaction.
async fn run(pool: &PgPool, sql: &str) {
    let mut tx = pool.begin().await.unwrap();
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_owned()))
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
}

/// A measured value carries K238 (or the rule of K244) in its basis, a decided one (decided-values.csv,
/// K268) its decision.
#[tokio::test]
async fn a_migrated_database_holds_every_official_monster_value_with_its_evidence() {
    let db = TestDb::pooled().await;
    let mut compared = 0;
    for row in rows("monster-values.csv", 4) {
        let [npc, column, value, status] = &row[..] else {
            panic!("{row:?}");
        };
        if !["observed", "guessed"].contains(&status.as_str()) {
            continue;
        }
        let stored = text(
            db.pool(),
            &format!(
                "SELECT ((to_jsonb(s) ->> '{column}')::numeric = {value}) || ' ' || v.value_status || ' ' \
                     || (v.value_basis ~ '^(K2(38|44) |decided: K2)') \
                 FROM content.npc_stat s JOIN content.npc_stat_value_status v USING (npc_id) \
                 WHERE npc_id = {npc} AND v.column_name = '{column}'"
            ),
        )
        .await;
        assert_eq!(
            stored,
            format!("true {status} true"),
            "monster {npc} {column}"
        );
        compared += 1;
    }
    // vacuum guard: level, HP and MP of the Dorion monsters alone are more
    assert!(compared >= 40, "{compared}");
    // three of them by hand: Ogre, Kobold, Turtle (official session of 2026-12-22)
    for (npc, wanted) in [(52018, "22 1850"), (52015, "16 850"), (52001, "2 18")] {
        let sql = format!(
            "SELECT level || ' ' || maximum_health FROM content.npc_stat WHERE npc_id = {npc}"
        );
        assert_eq!(text(db.pool(), &sql).await, wanted, "monster {npc}");
    }
}

/// Spider's table and two others as the copy of K172 left them, two slots changed by an operator, and
/// three monsters: untouched, changed by an operator, already at the official value.
const BEFORE: &str = "
    INSERT INTO content.monster_drop_group (drop_group_id) VALUES (3), (8001), (11002), (9002);
    INSERT INTO content.monster_drop_slot (drop_table_id, slot_number, drop_group_id, drop_rate, rune_type) VALUES
        (50036, 1, 3, 5000, 0), (50036, 3, 11002, 5000, 0), (50036, 4, 8001, 700, 0),
        (30003, 4, 9002, 5000, 0), (99, 1, 3, 5000, 0), (99, 2, 3, NULL, 0), (99, 3, 3, 900, 0);
    UPDATE content.npc_stat SET level = 24, maximum_health = 365 WHERE npc_id = 52018;
    UPDATE content.npc_stat SET maximum_health = 777 WHERE npc_id = 52015;
    UPDATE content.npc_stat_value_status SET value_status = 'guessed', value_basis = 'before'
        WHERE npc_id IN (52018, 52015, 52001);
";
const SLOTS: &str = "SELECT string_agg(concat_ws(' ', drop_table_id, slot_number, coalesce(drop_rate::text, 'NULL'), verified_on), ', ' \
     ORDER BY drop_table_id, slot_number) FROM content.monster_drop_slot";
const MONSTERS: &str = "SELECT string_agg(concat_ws(' ', s.npc_id, s.maximum_health, v.value_status, left(v.value_basis, 6)), ', ' \
     ORDER BY s.npc_id) FROM content.npc_stat s JOIN content.npc_stat_value_status v USING (npc_id) \
     WHERE s.npc_id IN (52018, 52015, 52001) AND v.column_name = 'maximum_health'";

#[tokio::test]
async fn the_migration_takes_placeholders_down_and_keeps_what_an_operator_entered() {
    let db = TestDb::pooled().await;
    run(db.pool(), BEFORE).await;
    // a second run changes nothing: every row already holds what it brings
    for _ in 0..2 {
        run(db.pool(), &migration("9001_official_values.sql")).await;
        assert_eq!(
            text(db.pool(), SLOTS).await,
            "99 1 0, 99 2 NULL, 99 3 900, 30003 4 5000, 50036 1 300 2026-12-12, 50036 3 0, 50036 4 700"
        );
        assert_eq!(
            text(db.pool(), MONSTERS).await,
            "52001 18 observed K238 g, 52015 777 guessed before, 52018 1850 observed K238 g"
        );
    }
}

#[tokio::test]
async fn the_level_limits_and_the_harpies_change_only_where_the_old_guess_stands() {
    let db = TestDb::pooled().await;
    // Ogre as content 0035 left it, Kobold with an operator's limit, Mountain Harpie with an operator's
    // experience, Cunning Harpie untouched
    run(
        db.pool(),
        "UPDATE content.npc_stat SET maximum_gold_drop_level = 34, maximum_experience_drop_level = 34 WHERE npc_id = 52018;
         UPDATE content.npc_stat SET maximum_gold_drop_level = 50, maximum_experience_drop_level = 29 WHERE npc_id = 52015;
         UPDATE content.npc_stat SET experience = 5000 WHERE npc_id = 70002;
         UPDATE content.npc_stat_value_status SET value_status = 'observed', value_basis = 'before'
             WHERE npc_id IN (52018, 52015) AND column_name LIKE 'maximum_%_drop_level'
                OR npc_id IN (70002, 70003) AND column_name = 'experience';",
    )
    .await;
    for _ in 0..2 {
        run(db.pool(), &migration("0161_drop_level_limits.sql")).await;
        let values = "SELECT string_agg(concat_ws(' ', npc_id, maximum_gold_drop_level, maximum_experience_drop_level), ', ' ORDER BY npc_id) \
             FROM content.npc_stat WHERE npc_id IN (52018, 52015, 40039)";
        assert_eq!(
            text(db.pool(), values).await,
            "40039 81 81, 52015 50 29, 52018 0 0"
        );
        let experience = "SELECT string_agg(concat_ws(' ', s.npc_id, s.experience, v.value_status, left(v.value_basis, 8)), ', ' ORDER BY s.npc_id) \
             FROM content.npc_stat s JOIN content.npc_stat_value_status v USING (npc_id) \
             WHERE npc_id IN (70002, 70003) AND v.column_name = 'experience'";
        assert_eq!(
            text(db.pool(), experience).await,
            "70002 5000 observed before, 70003 11956 guessed K242 (5)"
        );
        let evidence = "SELECT string_agg(npc_id || ' ' || left(value_basis, 8), ', ' ORDER BY npc_id) \
             FROM content.npc_stat_value_status WHERE npc_id IN (52018, 52015) AND column_name = 'maximum_gold_drop_level'";
        assert_eq!(
            text(db.pool(), evidence).await,
            "52015 before, 52018 K242 (5)"
        );
    }
}

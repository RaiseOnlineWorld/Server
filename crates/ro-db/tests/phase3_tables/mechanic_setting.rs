//! `content.mechanic_setting`: the checks on an inserted row and the approved seed.

use super::*;

async fn setting_insert(
    pool: &PgPool,
    key: &str,
    status: &str,
    source: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO content.mechanic_setting (setting_key, value, unit, status, source) \
         VALUES ($1, 1, 'ms', $2, $3)",
    )
    .bind(key)
    .bind(status)
    .bind(source)
    .execute(pool)
    .await
    .map(|_| ())
}

#[tokio::test]
async fn mechanic_setting_refuses_an_unknown_status() {
    let db = TestDb::tx().await;
    for status in ["verified", "observed", "guessed"] {
        setting_insert(db.pool(), &format!("Test_{status}"), status, "x")
            .await
            .unwrap_or_else(|e| panic!("{status}: {e}"));
    }
    drop(db);
    for bad in ["", "approved", "VERIFIED"] {
        let db = TestDb::tx().await;
        assert_refused(
            setting_insert(db.pool(), "TestKey", bad, "x").await,
            CHECK_VIOLATION,
            "mechanic_setting_status_check",
            &format!("status {bad:?}"),
        );
    }
}

#[tokio::test]
async fn mechanic_setting_requires_a_source() {
    let db = TestDb::tx().await;
    setting_insert(db.pool(), "TestKey", "guessed", "doc line")
        .await
        .unwrap();
    drop(db);
    let db = TestDb::tx().await;
    assert_refused(
        setting_insert(db.pool(), "TestKey", "guessed", "").await,
        CHECK_VIOLATION,
        "mechanic_setting_source_check",
        "empty source",
    );
}

/// One `content.mechanic_setting` row: key, value, unit, status, source, note.
type SettingRow = (
    String,
    String,
    Option<String>,
    String,
    String,
    Option<String>,
);

/// The seed is the approved list of `docs/data/tables/mechanic_setting.md` section 2: the three
/// keys of content 0020, the level cap of content 0023 (K139), the four spawn keys of content 0024
/// (Task 18, K146), the NPC movement broadcast interval of content 0025 (Task 20, K149), the six
/// monster AI keys of content 0026 (Task 21, K146), the NPC interaction range of content 0027
/// (Task 23, K146), the external title switch of content 0028 (Task 22, K150), the combat keys of
/// content 0029 (Task 24, K151, K152), the magic keys of content 0030 (Task 25, K151, K153), the
/// death keys of content 0031 (Task 26, K142, K151), the freeze keys of content 0032 (Task 28, K151)
/// the loot keys of content 0033 (Task 30, K146, K151, K159) and the regeneration keys of content
/// 0034 (Task 29, K146, K151). A later task that seeds a key in its own migration adds its row here. The keys of
/// the events and duels (content 0540) are compared with the code in `ro-content::phase3_npc_magic`.
#[tokio::test]
async fn mechanic_setting_seeds_exactly_the_known_keys() {
    let db = TestDb::tx().await;
    let rows: Vec<SettingRow> = sqlx::query_as(
        "SELECT setting_key, value::text, unit, status, source, note \
         FROM content.mechanic_setting \
         WHERE setting_key !~ '^(Event|Duel)' ORDER BY setting_key",
    )
    .fetch_all(db.pool())
    .await
    .unwrap();
    let rows: Vec<_> = rows
        .iter()
        .map(|r| {
            (
                r.0.as_str(),
                r.1.as_str(),
                r.2.as_deref(),
                r.3.as_str(),
                r.4.as_str(),
                r.5.as_deref(),
            )
        })
        .collect();
    // K374 (4), P8-N4-1: content 0554 removes the shared recipe-list setting (seeded by content 0102).
    assert!(
        rows.iter().all(|row| row.0 != "CraftingRecipeListServer"),
        "the recipe list follows game.game_server, not a shared setting"
    );
    assert_eq!(rows, mechanic_setting_rows::expected());
}

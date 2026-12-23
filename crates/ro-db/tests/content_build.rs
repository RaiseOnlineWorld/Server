#![allow(clippy::unwrap_used, reason = "test code")]

use ro_db::PgPool;
use ro_db::test_support::TestDb;
use ro_db::{IMPORTED_TABLES, content_build, stale_imports};

#[tokio::test]
async fn content_build_is_none_without_a_row_and_the_value_with_one() {
    let db = TestDb::tx().await;
    assert_eq!(content_build(db.pool()).await.unwrap(), None);
    sqlx::query("INSERT INTO content.build_info (id, client_build) VALUES (1, '2026-12-04')")
        .execute(db.pool())
        .await
        .unwrap();
    assert_eq!(
        content_build(db.pool()).await.unwrap().as_deref(),
        Some("2026-12-04")
    );
}

#[tokio::test]
async fn content_build_fails_on_an_unmigrated_database() {
    let db = TestDb::pooled_empty().await;
    assert!(content_build(db.pool()).await.is_err());
}

const BUILD: &str = "2026-12-04";

/// Records an import of every table from `BUILD`.
async fn import_everything(pool: &PgPool) {
    for table in IMPORTED_TABLES {
        record(pool, table, BUILD).await;
    }
}

async fn record(pool: &PgPool, table: &str, build: &str) {
    sqlx::query(
        "INSERT INTO content.import_meta VALUES ($1, $2, 1, 'x', now()) \
         ON CONFLICT (table_name) DO UPDATE SET client_build = EXCLUDED.client_build",
    )
    .bind(table)
    .bind(build)
    .execute(pool)
    .await
    .unwrap();
}

#[tokio::test]
async fn a_table_without_an_import_of_the_build_is_stale() {
    let db = TestDb::tx().await;
    assert!(IMPORTED_TABLES.len() > 100, "vacuum guard");
    assert_eq!(
        stale_imports(db.pool(), BUILD).await.unwrap(),
        IMPORTED_TABLES,
        "nothing was imported"
    );
    import_everything(db.pool()).await;
    assert!(stale_imports(db.pool(), BUILD).await.unwrap().is_empty());
    record(db.pool(), "content.map_anvil", "2026-01-01").await;
    record(db.pool(), "content.unknown", BUILD).await;
    assert_eq!(
        stale_imports(db.pool(), BUILD).await.unwrap(),
        ["content.map_anvil"],
        "an import of another build does not count"
    );
}

/// content/0101 on a server that was imported before Phase 4's tables came: exactly the tables whose
/// import is incomplete are marked, once, and an import takes the mark away.
#[tokio::test]
async fn the_phase_4_tables_ask_for_a_new_import() {
    let db = TestDb::tx().await;
    import_everything(db.pool()).await;
    sqlx::raw_sql(include_str!(
        "../../../migrations/content/0101_reimport_phase_4_tables.sql"
    ))
    .execute(db.pool())
    .await
    .unwrap();
    assert_eq!(
        stale_imports(db.pool(), BUILD).await.unwrap(),
        [
            "content.costume_rune",
            "content.crafting_recipe_reward",
            "content.item_cross_exchange",
            "content.item_cross_exchange_item",
            "content.item_recovery",
            "content.map_anvil",
            "content.rewindable_upgrade",
            "content.rewindable_upgrade_material",
            "content.rune_stone",
            "content.rune_stone_type",
            "content.upgrade_external_booster",
        ]
    );
    import_everything(db.pool()).await;
    assert!(stale_imports(db.pool(), BUILD).await.unwrap().is_empty());
}

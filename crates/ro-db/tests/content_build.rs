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
/// The stamp of the snapshot and mapping the server was built with.
const SOURCE: &str = "stamp-a";

/// Records an import of every table from `BUILD`.
async fn import_everything(pool: &PgPool) {
    for table in IMPORTED_TABLES {
        record(pool, table, BUILD).await;
    }
}

async fn record(pool: &PgPool, table: &str, build: &str) {
    record_from(pool, table, build, SOURCE).await;
}

async fn record_from(pool: &PgPool, table: &str, build: &str, source: &str) {
    sqlx::query(
        "INSERT INTO content.import_meta VALUES ($1, $2, 1, $3, now()) \
         ON CONFLICT (table_name) DO UPDATE SET client_build = EXCLUDED.client_build, \
             source_sha256 = EXCLUDED.source_sha256",
    )
    .bind(table)
    .bind(build)
    .bind(source)
    .execute(pool)
    .await
    .unwrap();
}

#[tokio::test]
async fn a_table_without_an_import_of_the_build_is_stale() {
    let db = TestDb::tx().await;
    assert!(IMPORTED_TABLES.len() > 100, "vacuum guard");
    assert_eq!(
        stale_imports(db.pool(), BUILD, SOURCE).await.unwrap(),
        IMPORTED_TABLES,
        "nothing was imported"
    );
    import_everything(db.pool()).await;
    assert!(
        stale_imports(db.pool(), BUILD, SOURCE)
            .await
            .unwrap()
            .is_empty()
    );
    record(db.pool(), "content.map_anvil", "2026-01-01").await;
    record(db.pool(), "content.unknown", BUILD).await;
    assert_eq!(
        stale_imports(db.pool(), BUILD, SOURCE).await.unwrap(),
        ["content.map_anvil"],
        "an import of another build does not count"
    );
}

/// Data review N-2: a corrected snapshot or mapping of the SAME client build asks for a new import of
/// exactly the tables that were not imported from it yet (`ro-import import --only` does one).
#[tokio::test]
async fn a_corrected_snapshot_of_the_same_build_is_refused() {
    let db = TestDb::tx().await;
    import_everything(db.pool()).await;
    assert_eq!(
        stale_imports(db.pool(), BUILD, "stamp-b").await.unwrap(),
        IMPORTED_TABLES,
        "nothing was imported from the corrected files"
    );
    record_from(db.pool(), "content.map_anvil", BUILD, "stamp-b").await;
    assert_eq!(
        stale_imports(db.pool(), BUILD, SOURCE).await.unwrap(),
        ["content.map_anvil"]
    );
    let left = stale_imports(db.pool(), BUILD, "stamp-b").await.unwrap();
    assert_eq!(left.len(), IMPORTED_TABLES.len() - 1);
    assert!(!left.contains(&"content.map_anvil"));
}

/// The stamp changes with every byte of the manifest and of a mapping, with a mapping's name and with
/// a new mapping, and not with files the import does not read.
#[test]
fn the_stamp_covers_the_manifest_and_every_mapping() {
    use ro_db::content_stamp::content_stamp;
    let dir = std::env::temp_dir().join(format!("ro-content-stamp-{}", std::process::id()));
    let mapping = dir.join("mapping");
    std::fs::create_dir_all(&mapping).unwrap();
    let manifest = dir.join("manifest.toml");
    let write = |path: &std::path::Path, text: &str| std::fs::write(path, text).unwrap();
    write(&manifest, "a = 1\n");
    write(&mapping.join("item.toml"), "x");
    let stamp = || content_stamp(&manifest, &mapping).unwrap();
    let first = stamp();
    assert_eq!(first.len(), 64);
    assert_eq!(stamp(), first, "the same files, the same stamp");
    write(&mapping.join("_format.md"), "text");
    write(&mapping.join("_draft.toml"), "text");
    assert_eq!(stamp(), first, "not a mapping");
    let mut seen = vec![first];
    let mut changed = |what: &str| {
        let now = stamp();
        assert!(!seen.contains(&now), "{what}");
        seen.push(now);
    };
    write(&manifest, "a = 2\n");
    changed("the manifest");
    write(&mapping.join("item.toml"), "y");
    changed("a mapping");
    write(&mapping.join("magic.toml"), "");
    changed("a new mapping");
    std::fs::rename(mapping.join("magic.toml"), mapping.join("map.toml")).unwrap();
    changed("a renamed mapping");
    std::fs::remove_dir_all(&dir).unwrap();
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
        stale_imports(db.pool(), BUILD, SOURCE).await.unwrap(),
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
    assert!(
        stale_imports(db.pool(), BUILD, SOURCE)
            .await
            .unwrap()
            .is_empty()
    );
}

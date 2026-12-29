//! The committed event scripts (`scripts/lua/events`) against every event of a fully migrated and seeded database: the
//! check the boot runs (`ro_server::event_scripts::load_event_scripts`), so an event a migration adds without its
//! script fails here and not at the boot of a release. The database is the template clone (K130) of
//! `ro-content::phase7_events_real`: the import of the event tables and the seed of `ro-import level-spawner`, over
//! every migration. `RO_TEST_DB_URL` is mandatory (heavy category, never skipped).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use ro_content::load_content;
use ro_db::test_support::{KeyHasher, TestDb};
use ro_import::extract::ExtractorRegistry;
use ro_import::level_spawner::{SpawnerOptions, run_level_spawner};
use ro_import::registry::RegistrySteps;
use ro_import::{ImportOptions, run_import};
use ro_server::event_scripts::load_event_scripts;
use ro_util::{ClientBuild, ManualClock};

const BUILD: &str = "2026-12-23";
/// The event script folder, from the repository root.
const SCRIPTS: &str = "scripts/lua/events";

/// The tables the event loader reads or the seed checks against, and what every load needs (the list of
/// `crates/ro-content/tests/phase7_events_real.rs`, so both binaries share one template).
const MAPPINGS: [&str; 11] = [
    "premium_type",
    "premium_exp",
    "item",
    "item_base",
    "npc_template",
    "event_calendar",
    "event_calendar_reward",
    "dungeon",
    "dungeon_difficulty",
    "dungeon_feature",
    "deathmatch_character_data",
];

fn repository_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn build() -> ClientBuild {
    ClientBuild::new(BUILD).unwrap()
}

/// The import and the seed as a template clone (K130).
async fn seeded() -> TestDb {
    let mapping_dir = tempfile::tempdir().unwrap();
    for name in MAPPINGS {
        let file = format!("{name}.toml");
        fs::copy(
            repository_root().join("docs/data/mapping").join(&file),
            mapping_dir.path().join(&file),
        )
        .unwrap_or_else(|e| panic!("{file}: {e}"));
    }
    let options = ImportOptions {
        builds_dir: repository_root().join("data/builds"),
        build: build(),
        mapping_dir: mapping_dir.path().to_owned(),
        only: None,
        registry: ExtractorRegistry::builtin(),
        registries: RegistrySteps::builtin(),
        repository_root: repository_root(),
    };
    let spawner = SpawnerOptions {
        builds_dir: repository_root().join("data/builds"),
        build: build(),
    };
    let mut key = KeyHasher::new();
    key.feed(ro_import::test_support::snapshot_key(&options).as_bytes());
    key.feed(b"level_spawner events");
    let (db, _) = TestDb::from_template(&key.finish(), |pool| async move {
        run_import(&pool, &options)
            .await
            .map_err(|e| e.to_string())?;
        let report = run_level_spawner(&pool, &spawner)
            .await
            .map_err(|e| e.to_string())?;
        if report.blocked.is_empty() {
            Ok(String::new())
        } else {
            Err(format!("the seed blocked rows: {:#?}", report.blocked))
        }
    })
    .await;
    db
}

/// Every event of the database has its script, registered once, and no script registers an event the database
/// lacks: the boot's check. Vacuum guard: the database holds the seed's events and those of the migrations (the
/// weekly hunting race of content 0544, the Collection Race Plus of 0910, Titan's Arena of 0912).
#[tokio::test]
async fn every_event_of_the_database_has_its_script() {
    let db = seeded().await;
    let content = load_content(db.pool()).await.unwrap();
    let codes: Vec<&str> = content
        .events
        .definitions()
        .map(|event| event.code.as_str())
        .collect();
    for code in [
        "castle_defence_war",
        "weekly_hunting_race",
        "dorion_collection_race",
        "five_clan_crystal",
    ] {
        assert!(
            codes.contains(&code),
            "vacuum guard: {code} is in the database"
        );
    }
    let (_desk, source) = load_event_scripts(
        repository_root().join(SCRIPTS),
        &content,
        Arc::new(ManualClock::new(0)),
    )
    .await
    .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(source.report().events, codes.len());
}

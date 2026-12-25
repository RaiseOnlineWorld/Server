//! The committed quest scripts against the imported catalog of build 2026-12-04 (Phase 5 Task 12b): the boot
//! accepts them, so every one of the 727 quests is registered exactly once by its own key, quests with a
//! known mistake included. `RO_TEST_DB_URL` is mandatory (heavy category, never skipped).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;
use std::sync::Arc;

use ro_content::load_content;
use ro_import::ImportOptions;
use ro_import::extract::ExtractorRegistry;
use ro_import::registry::RegistrySteps;
use ro_server::quest_scripts::load_quest_scripts;
use ro_util::{ClientBuild, SystemClock};

const BUILD: &str = "2026-12-04";

/// The quest tables with what they refer to, and the premiums that every load needs: the list of
/// `crates/ro-content/tests/phase5_quests_real.rs`.
const MAPPINGS: [&str; 20] = [
    "premium_type",
    "premium_exp",
    "item",
    "magic",
    "npc_template",
    "map_replicated_actor",
    "quest_map",
    "quest_map_former_path",
    "quest",
    "quest_registration",
    "quest_kill_task",
    "quest_kill_task_slot",
    "quest_bring_task",
    "quest_bring_task_slot",
    "quest_reward_item",
    "quest_required_equipment",
    "quest_required_premium",
    "quest_required_zone",
    "skill_quest",
    "skill_quest_cost_item",
];

fn repository_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[tokio::test]
async fn every_catalog_quest_is_registered_once() {
    let mapping_dir = tempfile::tempdir().unwrap();
    for name in MAPPINGS {
        let file = format!("{name}.toml");
        let from = repository_root().join("docs/data/mapping").join(&file);
        std::fs::copy(from, mapping_dir.path().join(&file)).unwrap();
    }
    let options = ImportOptions {
        builds_dir: repository_root().join("data/builds"),
        build: ClientBuild::new(BUILD).unwrap(),
        mapping_dir: mapping_dir.path().to_owned(),
        only: None,
        registry: ExtractorRegistry::builtin(),
        registries: RegistrySteps::builtin(),
        repository_root: repository_root(),
    };
    let db = ro_import::test_support::imported(&options).await;
    let content = load_content(db.pool()).await.unwrap();
    assert_eq!(content.quests.len(), 727, "vacuum guard");
    let folder = repository_root().join("scripts/lua/quests");
    let desk = load_quest_scripts(folder, Arc::new(content), Arc::new(SystemClock))
        .await
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(desk.report().quests, 727);
}

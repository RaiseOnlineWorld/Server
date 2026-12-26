//! The committed quest scripts of the served build 2026-12-23 (`scripts/lua/quests-2026-12-23`, K339) against
//! the imported catalog of that build (Phase 5 Task 12b): the boot accepts them, so every one of the 855 quests is
//! registered exactly once by its own key, quests with a known mistake included. The scripts of 2026-12-04
//! (`scripts/lua/quests`) are checked against their build by `ro-server::all_quests`. `RO_TEST_DB_URL` is mandatory
//! (heavy category, never skipped).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;
use std::sync::Arc;

use ro_content::load_content;
use ro_import::ImportOptions;
use ro_import::extract::ExtractorRegistry;
use ro_import::registry::RegistrySteps;
use ro_server::quest_scripts::load_quest_scripts;
use ro_util::{ClientBuild, SystemClock};

const BUILD: &str = "2026-12-23";
/// The script folder of [`BUILD`], from the repository root.
const SCRIPTS: &str = "scripts/lua/quests-2026-12-23";
/// The quests of the build's packages: the 853 of 2026-12-17 (`ro-server::all_quests_17`,
/// `docs/phase-5/quests-17-diff.md`) and the two `HolyWeaponsI` of 17.0.1 (`docs/phase-9/build-17.0.1-comparison.md`).
const QUESTS: usize = 855;

/// The quest tables with what they refer to, and the premiums that every load needs: the list of
/// `crates/ro-content/tests/phase5_quests_real.rs`.
const MAPPINGS: [&str; 21] = [
    "premium_type",
    "premium_exp",
    "item",
    "item_base",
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
    assert_eq!(content.quests.len(), QUESTS, "vacuum guard");
    let folder = repository_root().join(SCRIPTS);
    let desk = load_quest_scripts(folder, Arc::new(content), Arc::new(SystemClock))
        .await
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(desk.report().quests, QUESTS);
}

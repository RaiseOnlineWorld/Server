//! Every prepared character of the real snapshot of build 2026-12-04 as a player (Phase 7 Task 17): the
//! template clone (K130) holds the import of the class, item, skill and death match tables.
//! `RO_TEST_DB_URL` is mandatory (heavy category, never skipped).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

mod common;

use std::fs;
use std::path::PathBuf;

use ro_content::{Content, MagicId, Nation, load_content};
use ro_db::test_support::TestDb;
use ro_game::event::free_for_all::character_swap::{Sex, room_player};
use ro_game::item::CountingSerials;
use ro_import::ImportOptions;
use ro_import::extract::ExtractorRegistry;
use ro_import::registry::RegistrySteps;
use ro_util::ClientBuild;

const BUILD: &str = "2026-12-23";
const MAPPINGS: [&str; 22] = [
    "premium_type",
    "premium_exp",
    "level_exp",
    "class_coefficient",
    "class_start",
    "item",
    "item_base",
    "deathmatch_character_data",
    "magic",
    "magic_type_1",
    "magic_type_2",
    "magic_type_3",
    "magic_type_4",
    "magic_type_5",
    "magic_type_6",
    "magic_type_7",
    "magic_type_8",
    "magic_type_9",
    "magic_type_18",
    "magic_trigger",
    "skill_tree_page",
    "skill_tree_page_skill",
];

async fn content() -> (TestDb, Content) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mapping_dir = tempfile::tempdir().unwrap();
    for name in MAPPINGS {
        let file = format!("{name}.toml");
        fs::copy(
            root.join("docs/data/mapping").join(&file),
            mapping_dir.path().join(&file),
        )
        .unwrap_or_else(|e| panic!("{file}: {e}"));
    }
    let options = ImportOptions {
        builds_dir: root.join("data/builds"),
        build: ClientBuild::new(BUILD).unwrap(),
        mapping_dir: mapping_dir.path().to_owned(),
        only: None,
        registry: ExtractorRegistry::builtin(),
        registries: RegistrySteps::builtin(),
        repository_root: root,
    };
    let db = ro_import::test_support::imported(&options).await;
    let content = load_content(db.pool()).await.unwrap();
    (db, content)
}

/// K130: the CI builds the template with this test before the others start.
#[tokio::test]
async fn the_snapshot_template_is_built() {
    let (_db, content) = content().await;
    assert_eq!(content.deathmatch.len(), 48);
}

#[tokio::test]
async fn every_prepared_character_can_be_played() {
    let (_db, content) = content().await;
    let mut serials = CountingSerials::default();
    let mut own = common::player(&common::warrior_row(), 1);
    let mut played = 0;
    // Rows whose bar holds a skill of the played class, by nation.
    let mut fitting_bars = Vec::new();
    for nation in [Nation::Karus, Nation::Elmorad] {
        own.nation = nation;
        let mut fitting = 0;
        for character in content.deathmatch.iter() {
            for sex in [Sex::Male, Sex::Female] {
                let name = (nation, sex, character.set, character.job, character.level);
                let player = room_player(&own, character, sex, &mut serials, &content)
                    .unwrap_or_else(|e| panic!("{name:?}: {e}"));
                assert_eq!(
                    player.inventory.all().count(),
                    character.inventory.len() + character.equipment.len(),
                    "{name:?}"
                );
                assert!(player.unit.health > 0, "{name:?}");
                let class_skills = player
                    .skill_bar
                    .iter()
                    .filter_map(|place| content.magic.get(MagicId(place.skill)))
                    .filter(|def| def.base.class.is_some())
                    .count();
                if sex == Sex::Male && class_skills > 0 {
                    fitting += 1;
                }
                played += 1;
            }
        }
        fitting_bars.push(fitting);
    }
    assert_eq!(played, 2 * 2 * 48);
    // Karus: a warrior of level 65 and the priest 4001 of both levels; Elmorad: the three warriors of
    // level 85 (deathmatch_character_data.md, decision 6).
    assert_eq!(fitting_bars, [3, 3]);
}

/// PN 9.3.1 (30 May 2024): in the Deathmatch the HP scroll holds 2 uses and waits 60 s between them. Both are the
/// client's data, which the room's item and cast rules apply as they are: every character of the sets 1 (level 85) and
/// 2 (level 65) carries one "2500 Max HP Increase" with `duration` 2, an item whose pieces are counted off its duration
/// (kind 255), and the scroll's skill has a cooldown of 60 s.
#[tokio::test]
async fn the_death_match_hp_scroll_has_two_uses_and_a_minute_of_cooldown() {
    const HP_SCROLL: ro_util::ItemId = ro_util::ItemId(800_016_000);
    const HP_SCROLL_SKILL: MagicId = MagicId(30_028_187);
    let (_db, content) = content().await;
    let skill = content.magic.get(HP_SCROLL_SKILL).unwrap();
    assert_eq!(skill.base.required_item, Some(HP_SCROLL));
    assert_eq!(skill.base.cooldown, std::time::Duration::from_secs(60));
    assert!(content.items.get(HP_SCROLL).unwrap().counts_uses());
    let mut carried = 0;
    for character in content.deathmatch.iter().filter(|c| matches!(c.set, 1 | 2)) {
        let scrolls: Vec<_> = character
            .inventory
            .iter()
            .filter(|item| item.item == HP_SCROLL)
            .collect();
        let name = (character.set, character.job, character.level);
        assert_eq!(scrolls.len(), 1, "{name:?}");
        assert_eq!((scrolls[0].amount, scrolls[0].duration), (1, 2), "{name:?}");
        carried += 1;
    }
    assert_eq!(carried, 28, "vacuum guard: the 14 characters of each set");
}

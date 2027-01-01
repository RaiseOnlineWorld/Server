//! The items, shop lists and drop tables of the real snapshot of build 2026-12-04 (Phase 3 Task 13):
//! the boot invariants hold on the real data, and the `drop_coverage` report counts what the copy of
//! the client's display lists leaves without a chance (monster_drop_slot.md 2d/2e), and the copied
//! drop tables lie inside the bounds of the client's drop generator (Task 13b, K143). The copy
//! (`ro-import copy-drops`) runs on the template clone. `RO_TEST_DB_URL` is mandatory (heavy
//! category, never skipped).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use ro_content::test_support::{
    client_premium_bands, client_premiums, server_premium_bands, server_premiums,
};
use ro_content::{
    ChestChance, Content, DROP_SLOTS, DropGroupId, DropRate, DropReward, GROUP_ID_MAXIMUM,
    GroupReportSummary, MEMBER_AMOUNT_MAXIMUM, PremiumKind, PremiumRow, SellingGroupId, TEST_SHOP,
    extra_set_index, load_content, piece_weight, reward_pieces, set_index,
};
use ro_db::test_support::TestDb;
use ro_import::ImportOptions;
use ro_import::drops::{CopyOptions, run_drop_copy};
use ro_import::extract::ExtractorRegistry;
use ro_import::registry::RegistrySteps;
use ro_util::{ClientBuild, ItemId, NpcId};

#[path = "phase3_items_real/professions.rs"]
mod professions;
#[path = "phase3_items_real/runes.rs"]
mod runes;
#[path = "phase3_items_real/upgrade.rs"]
mod upgrade;

const BUILD: &str = "2026-12-23";

/// The tables the three loaders read plus the display lists the copy needs.
const MAPPINGS: [&str; 18] = [
    "level_exp",
    "class_coefficient",
    "class_start",
    "item",
    "item_base",
    "npc_template",
    "map_start_point",
    "race_appearance_option",
    "race_tattoo_option",
    "morph_slider_limit",
    "map_replicated_actor",
    "mount",
    "npc_shop_item",
    "premium_type",
    "premium_exp",
    "item_drop_limit",
    "monster_drop_info",
    "monster_drop_pool_item",
];

/// What worn gear gives besides the item rows (Phase 4 Task 12), imported with [`MAPPINGS`].
const GEAR_MAPPINGS: [&str; 6] = [
    "item_set",
    "item_set_extra",
    "item_rune_gear_score",
    "specific_title_bonus",
    "specific_title_bonus_effect",
    "bonus_clamp_limit",
];

/// The rune stones and their bonuses (Phase 5 Task 3), imported with [`MAPPINGS`].
const RUNE_MAPPINGS: [&str; 2] = ["rune_stone", "rune_stone_type"];

/// The tables of the item services beside the upgrade (Phase 4 Task 11c), imported with [`MAPPINGS`].
const SERVICE_MAPPINGS: [&str; 4] = [
    "item_cross_exchange",
    "item_cross_exchange_item",
    "item_recovery",
    "item_change",
];

/// The upgrade tables the import fills (Phase 4 Task 11b), imported with [`MAPPINGS`]; the migrations
/// write the others.
const UPGRADE_MAPPINGS: [&str; 3] = [
    "rewindable_upgrade",
    "rewindable_upgrade_material",
    "upgrade_external_booster",
];

/// The professions and the fishing areas (Phase 4 Task 32), imported with [`MAPPINGS`].
const PROFESSION_MAPPINGS: [&str; 22] = [
    "crafting_recipe_list",
    "profession",
    "profession_level",
    "crafting_recipe",
    "crafting_recipe_input",
    "crafting_recipe_profession",
    "crafting_recipe_reward",
    "dismantle_rule",
    "dismantle_rule_reward",
    "gathering_class_bonus",
    "fish",
    "fishing_rod",
    "map_fishing_area",
    "map_fishing_area_fish",
    "map_fishing_area_rod",
    "map_fishing_area_spline_point",
    // The gathering nodes (Phase 5 Task 15b).
    "gathering_tool",
    "gathering_equipment",
    "map_gathering_node",
    "map_gathering_node_tool",
    "map_gathering_node_drop",
    "map_gathering_point",
];

/// The items of the first places of a ranking (P9-480), imported with [`MAPPINGS`].
const RANK_MAPPINGS: [&str; 1] = ["rank_reward"];

/// More display lists, imported with [`MAPPINGS`].
const EXCHANGE_MAPPINGS: [&str; 2] = ["exchange_reward_info", "exchange_pool_item"];

fn repository_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A directory of this binary's mappings.
fn mappings() -> tempfile::TempDir {
    let mapping_dir = tempfile::tempdir().unwrap();
    for name in MAPPINGS
        .iter()
        .chain(EXCHANGE_MAPPINGS.iter())
        .chain(GEAR_MAPPINGS.iter())
        .chain(RUNE_MAPPINGS.iter())
        .chain(SERVICE_MAPPINGS.iter())
        .chain(UPGRADE_MAPPINGS.iter())
        .chain(PROFESSION_MAPPINGS.iter())
        .chain(RANK_MAPPINGS.iter())
    {
        let file = format!("{name}.toml");
        fs::copy(
            repository_root().join("docs/data/mapping").join(&file),
            mapping_dir.path().join(&file),
        )
        .unwrap_or_else(|e| panic!("{file}: {e}"));
    }
    mapping_dir
}

/// The import of the snapshot with the mappings in `mapping_dir`.
fn import_options(mapping_dir: &Path) -> ImportOptions {
    ImportOptions {
        builds_dir: repository_root().join("data/builds"),
        build: ClientBuild::new(BUILD).unwrap(),
        mapping_dir: mapping_dir.to_owned(),
        only: None,
        registry: ExtractorRegistry::builtin(),
        registries: RegistrySteps::builtin(),
        repository_root: repository_root(),
    }
}

/// The snapshot import as a template clone (K130), then the drop copy, then the content.
async fn content() -> (TestDb, Content) {
    let mapping_dir = mappings();
    let options = import_options(mapping_dir.path());
    let db = ro_import::test_support::imported(&options).await;
    run_drop_copy(db.pool(), &CopyOptions::default())
        .await
        .unwrap();
    let content = load_content(db.pool()).await.unwrap();
    (db, content)
}

/// K130: this binary's import as a clone of its snapshot template. The CI runs this test first, on
/// its own, so the template is built before the other tests start.
#[tokio::test]
async fn the_snapshot_template_is_built() {
    let (_db, c) = content().await;
    assert_eq!(c.build.as_str(), BUILD);
}

#[tokio::test]
async fn real_shop_lists_pass_the_sell_back_invariant() {
    // `load_content` refuses a list that buys back above its price (npc_shop_item.md 2d.1); it
    // loaded, so the real lists pass for the highest premium sell percent of the snapshot.
    let (_db, c) = content().await;
    // Vacuum guard: with no premium kind the invariant would hold for any data. The snapshot's
    // highest `item_sell_percent` is 15 (npc_shop_item.md 2d.1).
    assert_eq!(c.shops.highest_sell_percent(), 15);
    // Vacuum guard (npc_shop_item.md header: 615 source rows, 613 after the two duplicates).
    assert_eq!(c.shops.row_count(), 613);
    for (group, rows) in [(201, 42), (202, 40), (253, 13), (254, 36), (255, 70)] {
        let list = c.shops.list(SellingGroupId(group)).unwrap();
        assert_eq!(list.len(), rows, "list {group}");
    }
    // Group 1000 has 414 rows in the figures table, 412 distinct pairs.
    assert_eq!(c.shops.list(TEST_SHOP).unwrap().len(), 412);
    // The three bars of list 255 buy back at their full price (2d.2).
    for bar in [379_107_000, 379_067_000, 379_068_000] {
        let def = c.items.get(ItemId(bar)).unwrap();
        assert!(def.sells_at_full_price, "item {bar}");
        assert!(
            c.shops
                .list(SellingGroupId(255))
                .unwrap()
                .offers(ItemId(bar))
        );
    }
    // Item rows and bases of the snapshot.
    // build 2026-12-23: the 27,711 rows of its ITEMEXT dumps (29 more than 12-04) and 2,834 of ITEMBASE (2 more)
    assert_eq!(c.counts().items, 27_711);
    assert_eq!(c.counts().item_bases, 2_834);
    // Item.md 4 examples.
    assert!(c.items.is_reachable(ItemId(110_010_041)));
    assert!(c.items.is_reachable(ItemId(389_020_000)));
    assert!(!c.items.is_reachable(ItemId(136_160_041)));
    assert!(c.items.get(ItemId(136_160_041)).is_some());
}

/// Phase 4 Task 14, K189: the loaded premiums are the rows the tests of `ro-game` build their content
/// from (`test_support::server_premiums`): the client's, with the two values the user decided. The
/// imported tables keep the client's own values, and another import changes nothing of either.
#[tokio::test]
async fn the_decided_premium_values_survive_another_import() {
    let mapping_dir = mappings();
    let options = import_options(mapping_dir.path());
    let db = ro_import::test_support::imported(&options).await;
    let mut checked = 0;
    for import in 1..=2 {
        let c = load_content(db.pool()).await.unwrap();
        let loaded: Vec<(PremiumKind, PremiumRow)> =
            c.premiums.rows().map(|(kind, row)| (kind, *row)).collect();
        assert_eq!(loaded, server_premiums(), "import {import}");
        assert_eq!(
            c.premiums.bands(),
            server_premium_bands(),
            "import {import}"
        );
        assert_ne!(loaded, client_premiums(), "vacuum guard: K189 changes rows");
        assert_ne!(c.premiums.bands(), client_premium_bands());
        // Vacuum guard (premium_type.md, premium_exp.md: 9 and 31 rows).
        assert_eq!((loaded.len(), c.premiums.bands().len()), (9, 31));
        // The client's own values stay in the imported tables.
        let limit: i32 = sqlx::query_scalar(
            "SELECT auction_house_usage_limit FROM content.premium_type WHERE premium_type = 6",
        )
        .fetch_one(db.pool())
        .await
        .unwrap();
        assert_eq!(limit, 16, "import {import}");
        let elite: Vec<(i16, i16, i32)> = sqlx::query_as(
            "SELECT minimum_level, maximum_level, percent FROM content.premium_exp \
             WHERE premium_type = 1 ORDER BY premium_exp_id",
        )
        .fetch_all(db.pool())
        .await
        .unwrap();
        assert_eq!(
            elite,
            [
                (1, 30, 100),
                (31, 50, 50),
                (51, 65, 20),
                (66, 75, 15),
                (76, 80, 10),
                (81, 85, 5)
            ],
            "import {import}"
        );
        checked += 1;
        if import == 1 {
            // The two tables again, from the same snapshot (the whole set takes minutes).
            for table in ["premium_type", "premium_exp"] {
                let again = ImportOptions {
                    only: Some(table.to_owned()),
                    ..import_options(mapping_dir.path())
                };
                ro_import::run_import(db.pool(), &again).await.unwrap();
            }
        }
    }
    assert_eq!(checked, 2, "vacuum guard");
}

/// Phase 4 Task 20: the real rows are complete, and the boot log counts the tables of Phase 4.
#[tokio::test]
async fn the_real_content_has_no_useless_row_and_is_counted() {
    let (_db, c) = content().await;
    // No gap: the served build 2026-12-23 has item 508220001 of the Watcher (content/0292, G-P8-71; P9-460
    // moved this test off build 2026-12-04, which lacked it).
    assert_eq!(c.gaps(), [] as [ro_content::ContentGap; 0]);
    let n = c.counts();
    assert_eq!(
        (n.upgrade_rates, n.upgrade_costs, n.rewindable_recipes),
        (882, 303, 65)
    );
    assert_eq!((n.upgrade_boosters, n.cross_exchange_groups), (28, 13));
    assert_eq!((n.item_recoveries, n.item_changes), (1, 2_681));
    assert_eq!((n.crafting_recipes, n.dismantle_rules), (1_485, 9));
    // crafting_recipe_list.md: 522 + 459 + 522 + 442 + 458 and 903 distinct non-career recipes.
    assert_eq!(n.crafting_list_rows, 3_306);
    assert!(n.fishing_areas > 0);
    // the placed nodes of build 2026-12-23 (12-04: 3,387)
    assert_eq!(n.gathering_nodes, 4_519);
}

/// Phase 5 Task 3: the bonuses of the real rune stones.
#[tokio::test]
async fn the_real_rune_stones_have_their_bonuses() {
    let (_db, c) = content().await;
    runes::check(&c);
}

/// The placed merchants of every level open the list of their trade: `npc_shop_item.md` 2c names the
/// goods of each list, the NPC's title its trade (`npc_init_seed.md`; types 21 and 22 are the ones
/// the client opens a shop window for).
#[tokio::test]
async fn the_placed_merchants_of_every_level_open_the_list_of_their_trade() {
    let (db, c) = content().await;
    let levels: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT level_path FROM content.map_replicated_actor ORDER BY level_path",
    )
    .fetch_all(db.pool())
    .await
    .unwrap();
    let mut merchants = 0;
    for level in &levels {
        for npc in c
            .npcs
            .level_actors(level)
            .iter()
            .filter_map(|actor| actor.npc_id)
        {
            let template = c.npcs.template(npc).unwrap();
            let trade = [
                ("[Weapon Merchant]", 22, 201),
                ("[Armor Merchant]", 22, 202),
                ("[Potion Merchant]", 21, 253),
                ("[Scroll Merchant]", 22, 254),
                ("[Supply Merchant]", 22, 255),
            ]
            .into_iter()
            .find(|(title, ..)| template.name.starts_with(title));
            let seed = c
                .npcs
                .init_seed(npc)
                .unwrap_or_else(|| panic!("{level}: {} has no seed", template.name));
            let Some((title, npc_type, group)) = trade else {
                // no merchant by its title: the client opens no shop window for it either
                assert!(![21, 22].contains(&seed.npc_type), "{}", template.name);
                continue;
            };
            assert_eq!(
                (seed.npc_type, seed.selling_group),
                (npc_type, group),
                "{level}: {}",
                template.name
            );
            assert!(seed.name.starts_with(title), "{}", seed.name);
            let list = c.shops.list(SellingGroupId(seed.selling_group)).unwrap();
            assert!(!list.is_empty(), "list {group}");
            merchants += 1;
        }
    }
    // vacuum guard: the placed merchants of the level export of build 2026-12-23 (map_replicated_actor.md;
    // 12-04: 174)
    assert_eq!(merchants, 176);
}

/// Phase 4 Task 11b: the upgrade tables and the result item of every upgrade.
#[tokio::test]
async fn every_upgrade_of_the_real_items_gives_the_documented_item() {
    let (_db, c) = content().await;
    upgrade::check(&c);
}

/// The chance file the copy reads for the lists of build 2026-12-23 (`tools/ro-import/src/drops/official.rs`: 17.0.1
/// numbers its slots as 17.0.0 does): the measured, decided and placeholder chances and, since content 9010, the K400
/// calibration's fits (content 9011 and 9012 regenerated it).
const CHANCE_FILE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../data/official-values/build-2026-12-17/drop-chances.csv"
);

/// The slots of [`CHANCE_FILE`] with a chance above 0 (K238, K400).
fn official_chances() -> std::collections::BTreeMap<(i32, i32), u16> {
    let chances: std::collections::BTreeMap<(i32, i32), u16> = std::fs::read_to_string(CHANCE_FILE)
        .unwrap()
        .lines()
        .skip(1)
        .map(|line| {
            let cells: Vec<&str> = line.split(',').collect();
            (
                (cells[0].parse().unwrap(), cells[1].parse().unwrap()),
                cells[4].parse().unwrap(),
            )
        })
        .filter(|(_, chance)| *chance > 0)
        .collect();
    // vacuum guard: the K400 fits alone are more than 2,900 (2,938 slots)
    assert!(chances.len() > 3_000, "{}", chances.len());
    chances
}

/// The chances of [`official_chances`] by monster and reward (item or group).
fn official_rewards() -> Vec<(i32, i32, u16)> {
    let mut rewards: Vec<(i32, i32, u16)> = std::fs::read_to_string(CHANCE_FILE)
        .unwrap()
        .lines()
        .skip(1)
        .map(|line| {
            let cells: Vec<&str> = line.split(',').collect();
            let npc: i32 = cells[0].parse().unwrap();
            let reward: i32 = if cells[2].is_empty() {
                cells[3]
            } else {
                cells[2]
            }
            .parse()
            .unwrap();
            (npc, reward, cells[4].parse().unwrap())
        })
        .filter(|(_, _, chance)| *chance > 0)
        .collect();
    rewards.sort_unstable();
    rewards
}

#[tokio::test]
async fn drop_coverage_counts_monsters_without_chances() {
    // monster_drop_slot.md 2d/2e: right after the first copy a slot of the 753 monsters (build 2026-12-23) holds the
    // chance of the chance file of its lists' build (K238; since K400, content 9010 and 9011, the calibration's fit
    // for every slot nobody measured or decided), every other one 0, which loads as "never"; every other number of
    // the copy is asserted in `tools/ro-import/tests/drop_copy.rs`.
    let (db, c) = content().await;
    let report = c.drops.coverage();
    // the 753 monsters with a list in build 2026-12-23 (90025 and 90026 lost theirs, 70037 has one)
    assert_eq!(report.monsters_with_table, 753);
    let official = official_chances();
    assert_eq!(
        (report.slots, report.slots_without_chance),
        // the 3,187 rows of RATE_INFO_MONSTER in build 2026-12-23 (12-04: 3,706), one slot each
        (3_187, 3_187 - official.len())
    );
    // K400: 13 slots are left without a chance (3,187 - 3,174): the five the file holds at 0 (52002 slot 3, 62002
    // slot 3, and since K411 (WP-6.1, decided-chances.csv) the scroll slot 2 of Ayaz Ata's list on 62001, 62018 and
    // 62020) and those it names none of (a group without members, a slot that names something else in the lists of
    // 2026-12-17; data/official-values/calibration/last-run.md). Before K400: 2,953; before WP-6.1: 10.
    assert_eq!(report.slots_without_chance, 13);
    let dropping: std::collections::BTreeSet<i32> = official.keys().map(|(npc, _)| *npc).collect();
    assert_eq!(report.monsters_without_chance, 753 - dropping.len());
    // K400: every listed monster can drop something (before it 173 of the 753 could)
    assert_eq!(report.monsters_without_chance, 0);
    assert_eq!(report.slots_above_scale, 0);
    let monsters: Vec<i32> =
        sqlx::query_scalar("SELECT npc_id FROM content.monster_drop_table ORDER BY npc_id")
            .fetch_all(db.pool())
            .await
            .unwrap();
    let mut slots = 0;
    let mut rated = Vec::new();
    for npc in &monsters {
        let table = c.drops.table_for(NpcId(*npc)).unwrap();
        for slot in &table.slots {
            if let Some(DropRate(chance)) = slot.rate {
                let reward = match slot.reward {
                    DropReward::Group(group) => group.0,
                    DropReward::Item(item) => item.0,
                };
                rated.push((*npc, reward, chance));
            }
            slots += 1;
        }
    }
    // every rated slot holds a chance of the file on its reward, and no other slot is rated
    rated.sort_unstable();
    assert_eq!(rated, official_rewards());
    // vacuum guard
    assert_eq!(slots, 3_187);
    // 185 pools of build 2026-12-23 and the three it lacks (12-04: 188 + 3), 2,937 members (2,949)
    assert_eq!(c.drops.group_count(), 188);
    assert_eq!(c.drops.member_count(), 2_937);
    // The three pools the client table lacks exist as empty groups.
    for pool in [11_008, 11_011, 55_006] {
        assert_eq!(
            c.drops.group(DropGroupId(pool)).unwrap().len(),
            0,
            "pool {pool}"
        );
    }
    assert!(c.drops.table_for(NpcId(i32::MAX)).is_none());
    // Chests: 1,695 candidates in 48 chests, each one equal-weight outcome (K294: weight 1, no chance;
    // before it the K172 placeholder chance of 5,000 basis points).
    assert_eq!(c.chests.lot_count(), 1_695);
    assert_eq!(c.chests.chest_count(), 48);
    let chests: Vec<i32> = sqlx::query_scalar(
        "SELECT DISTINCT required_item_id FROM content.exchange_reward ORDER BY required_item_id",
    )
    .fetch_all(db.pool())
    .await
    .unwrap();
    let mut lots = 0;
    for chest in &chests {
        for lot in c.chests.lots(ItemId(*chest)).unwrap() {
            // the Christmas wing box draws one of five by the published chances (K243 (4))
            let weight = match (*chest, lot.slot_number) {
                (385_159_000, 1) => Some(35),
                (385_159_000, 2) => Some(30),
                (385_159_000, 3) => Some(20),
                (385_159_000, 4) => Some(10),
                (385_159_000, 5) => Some(5),
                _ => None,
            };
            assert_eq!(
                lot.chance,
                Some(ChestChance::Weight(weight.unwrap_or(1))),
                "chest {chest} slot {}",
                lot.slot_number
            );
            assert!(lot.can_be_given());
            lots += 1;
        }
    }
    // vacuum guard
    assert_eq!(lots, 1_695);
    assert_eq!(c.chests.group_count(), 49);
    // K294: every opening of every chest draws exactly one lot by `opening_weight`: each placeholder lot is
    // one equal-weight outcome (a `RATE_INFO_EXCHANGE` row), the Christmas wing box keeps its published
    // weights, and every chest has a lot that can be drawn.
    let mut drawable_chests = 0;
    for chest in &chests {
        let chest_lots = c.chests.lots(ItemId(*chest)).unwrap();
        for lot in chest_lots {
            let expected = match lot.chance {
                Some(ChestChance::Weight(weight)) => Some(weight),
                _ => Some(ro_content::EQUAL_OUTCOME_WEIGHT),
            };
            assert_eq!(
                lot.opening_weight(),
                expected,
                "chest {chest} slot {}",
                lot.slot_number
            );
        }
        if chest_lots.iter().any(|lot| lot.opening_weight().is_some()) {
            drawable_chests += 1;
        }
    }
    assert_eq!(
        drawable_chests, 48,
        "vacuum guard: every chest of the build"
    );
    assert!(
        c.counts().chest_lots == 1_695 && c.counts().drop_slots == 3_187,
        "counts mirror the tables"
    );
}

/// G-P4-180: whatever a chest of the build rolls can be given. Every candidate, the members of the groups
/// included, is an item a slot can hold, as one piece or as a stack within its maximum; a pack of uses is
/// one piece with the uses of its row. The one exception is an item the client cannot look up: the opening
/// passes over its three lots (`ro_game::loot::chest`).
#[tokio::test]
async fn every_chest_reward_of_the_build_can_be_given() {
    let (db, c) = content().await;
    let chests: Vec<i32> = sqlx::query_scalar(
        "SELECT DISTINCT required_item_id FROM content.exchange_reward ORDER BY required_item_id",
    )
    .fetch_all(db.pool())
    .await
    .unwrap();
    let (mut rewards, mut packs, mut pack_chests) = (0, 0, BTreeSet::new());
    let mut passed_over = Vec::new();
    for chest in chests {
        for lot in c.chests.lots(ItemId(chest)).unwrap() {
            let given = match lot.reward {
                DropReward::Item(item) => {
                    vec![(item, lot.count.unwrap_or(1), lot.duration.unwrap_or(0))]
                }
                DropReward::Group(group) => {
                    let members = c.chests.group(group).unwrap().iter();
                    members.map(|m| (m.item, m.amount, m.duration)).collect()
                }
            };
            for (item, count, duration) in given {
                let what = format!("chest {chest}, item {}, {count} x {duration}", item.0);
                let def = c.items.get(item).expect(&what);
                assert!(!def.is_pseudo(), "{what}");
                if !c.items.is_reachable(item) {
                    assert!(
                        matches!(lot.reward, DropReward::Item(_)),
                        "{what}: in a group"
                    );
                    passed_over.push((chest, item.0));
                    continue;
                }
                let (pieces, uses) = reward_pieces(def, count, duration);
                let most = def.stack_limit().unwrap_or(1);
                assert!((1..=most).contains(&pieces), "{what}: {pieces} pieces");
                if def.counts_uses() && count > 1 {
                    assert_eq!(uses, i32::try_from(count).unwrap(), "{what}");
                    packs += 1;
                    pack_chests.insert(chest);
                }
                rewards += 1;
            }
        }
    }
    assert!(rewards >= 1_695, "vacuum guard: {rewards}");
    assert_eq!((packs, pack_chests.len()), (165, 11));
    assert_eq!(
        passed_over,
        [385_070_000, 385_080_000, 385_090_000].map(|chest| (chest, 136_160_041))
    );
}

#[tokio::test]
async fn real_drop_tables_fit_the_generator_bounds() {
    // Task 13b (K143): the copy of build 2026-12-04 lies inside the bounds of the client's drop
    // generator (fpl 5.3). `load_content` would have refused a row outside them; the numbers below
    // show the margins and keep the test from passing on empty tables.
    let (db, c) = content().await;
    let monsters: Vec<i32> =
        sqlx::query_scalar("SELECT npc_id FROM content.monster_drop_table ORDER BY npc_id")
            .fetch_all(db.pool())
            .await
            .unwrap();
    // vacuum guard: 753 drop tables (build 2026-12-23), each numbered as its monster
    assert_eq!(monsters.len(), 753);
    assert_eq!(c.drops.monster_count(), 753);
    let mut slots = 0;
    let mut most_slots = 0;
    let mut highest_group = 0;
    let mut lowest_item = i32::MAX;
    for npc in &monsters {
        let table = c
            .drops
            .table_for(NpcId(*npc))
            .unwrap_or_else(|| panic!("npc {npc} has no table of its own number"));
        assert!(!table.slots.is_empty(), "npc {npc}");
        slots += table.slots.len();
        most_slots = most_slots.max(table.slots.len());
        for slot in &table.slots {
            match slot.reward {
                DropReward::Group(group) => highest_group = highest_group.max(group.0),
                DropReward::Item(item) => lowest_item = lowest_item.min(item.0),
            }
        }
    }
    assert_eq!(slots, 3_187);
    // monster_drop_slot.md section 3: 1..9 slots in build 2026-12-23 (93301, 60006, 60018 and 97046 lost one row
    // each; 1..10 in 12-04), groups up to 98,001, items from 110,020,048
    assert_eq!(most_slots, 9);
    assert!(most_slots <= DROP_SLOTS);
    assert_eq!(highest_group, 98_001);
    assert!(highest_group <= GROUP_ID_MAXIMUM);
    assert_eq!(lowest_item, 110_020_048);
    assert!(lowest_item > GROUP_ID_MAXIMUM);
    // members: amounts 1..50, the copy's K172 placeholder weights (each group's 10,000 cells split
    // evenly: the shares of one group differ by at most one cell) and the defaults "no condition"
    let report = c.drops.group_report();
    // the group report the boot log prints (Task 13b brief: printed with the drop coverage)
    eprintln!("drop group report: {:?}", report.summary());
    let mut members = 0;
    let mut largest_amount = 0;
    let mut longest_group = 0;
    let mut filled_groups = 0;
    for line in &report.groups {
        let group = c.drops.group(line.group).unwrap();
        members += group.len();
        longest_group = longest_group.max(group.len());
        for m in group {
            largest_amount = largest_amount.max(m.member.amount);
            assert_eq!(m.conditions, ro_content::MemberConditions::NONE);
            assert!(m.is_active);
        }
        if let Some(share) = 10_000_u32.checked_div(u32::try_from(group.len()).unwrap()) {
            assert!(
                group
                    .iter()
                    .all(|m| m.member.weight == share || m.member.weight == share + 1),
                "group {}",
                line.group.0
            );
            assert_eq!(line.weight_sum, 10_000, "group {}", line.group.0);
            filled_groups += 1;
        }
    }
    // vacuum guard: the 185 groups with members of build 2026-12-23 (RATE_INFO_MONSTER_POOL: 185 pools, 2,937 rows;
    // 12-04: 188, 2,949); the largest pool and the largest amount stay 160 and 50
    assert_eq!(filled_groups, 185);
    assert_eq!(members, 2_937);
    assert_eq!(largest_amount, 50);
    assert!(i32::try_from(largest_amount).unwrap() <= MEMBER_AMOUNT_MAXIMUM);
    // the largest pool holds 160 members: no group is longer than 251
    assert_eq!(longest_group, 160);
    // The group report: the placeholder weights fill every cell of the 185 groups with members, so a
    // slot that fires always gives a member; only the 3 empty groups leave cells empty; no member is
    // cut.
    assert_eq!(
        report.summary(),
        GroupReportSummary {
            groups: 188,
            groups_with_empty_cells: 3,
            groups_beyond_member_limit: 0,
            members_beyond_member_limit: 0,
            members_cut_by_cells: 0,
            members_waiting_process: 0,
        }
    );
    assert_eq!(
        report.group(DropGroupId(11_008)).unwrap().empty_cells,
        10_000
    );
}

/// Phase 4 Task 12: the real set, rune and title rows. The items the official Priest wore on 2026-12-12
/// score its captured 1989, and the one set they reach is the row that gives its captured 250 weight.
#[tokio::test]
async fn the_gear_tables_hold_the_official_priests_rows() {
    let (_db, c) = content().await;
    let counts = c.counts();
    assert_eq!(
        (counts.set_bonuses, counts.extra_set_bonuses),
        // SET_ITEM of build 2026-12-23: 50 rows more than 12-04
        (6045, 1976),
        "item_set.md, item_set_extra.md"
    );
    assert_eq!((counts.rune_scores, counts.titles), (273, 21));
    let worn = [
        310_693_125,
        281_003_017,
        310_693_125,
        320_850_129,
        281_001_017,
        146_110_047,
        340_512_114,
        330_240_257,
        281_002_017,
        330_121_258,
        281_004_017,
        281_005_017,
    ];
    let mut score = 0;
    let mut vitality = set_index(112);
    for id in worn {
        let def = c.items.get(ItemId(id)).unwrap();
        let [.., priest] = def.gear.scores;
        score += priest + def.gear.score_bonus;
        if def.gear.set_number == 112 {
            vitality += piece_weight(def.item.slot);
        }
    }
    assert_eq!(score, 1989);
    let set = c.set_bonuses.set(vitality).unwrap();
    assert_eq!((set.defense_bonus, set.maximum_weight_bonus), (60, 250));
    let club = c.set_bonuses.set(146_110_047).unwrap();
    assert_eq!(club.warrior_attack_bonus, 4);
    // item_set_extra.md's sample row.
    let helmet_and_pauldron = piece_weight(7) + piece_weight(5);
    assert!(
        c.set_bonuses
            .extra(extra_set_index((8, 0), 180) + helmet_and_pauldron)
            .is_some()
    );
}

/// Phase 4 Task 11c: the item services' tables load whole, and every item they name can be served.
#[tokio::test]
async fn the_item_services_of_the_real_tables_can_be_served() {
    let (_db, c) = content().await;
    let services = &c.item_services;
    // 13 groups with 417 items (418 rows, one listed twice), 1 recovery, 2,681 recipes.
    assert_eq!(services.counts(), [13, 417, 1, 2681]);
    let single = |item: ItemId| {
        let def = c
            .items
            .get(item)
            .unwrap_or_else(|| panic!("no item {item:?}"));
        assert!(!def.is_stack() && c.items.is_reachable(item), "{item:?}");
        def
    };
    for group in services.cross_exchanges() {
        assert_eq!(group.price.0, 100_000, "{}", group.asset);
        assert!(group.items.len() >= 8, "{}", group.asset);
        for item in &group.items {
            assert_eq!(single(*item).item.kind, 252, "{item:?} is a costume");
            assert_eq!(services.cross_exchange_of(*item), Some(group));
        }
    }

    let recovery = services.recovery_of(ItemId(121_210_047)).unwrap();
    assert_eq!(
        (recovery.recovered, recovery.price.0),
        (ItemId(121_210_046), 50_000)
    );
    single(recovery.item);
    single(recovery.recovered);

    let mut by_rate = std::collections::BTreeMap::<(u32, bool), usize>::new();
    for id in 1..=2681 {
        let recipe = services.change(id).unwrap_or_else(|| panic!("recipe {id}"));
        single(recipe.given);
        assert!(
            recipe
                .required
                .iter()
                .all(|item| c.items.get(*item).is_some())
        );
        // The item that is changed comes first and is a single one; it is what a failure keeps.
        single(recipe.required[0]);
        assert!(
            recipe
                .kept_on_failure
                .is_none_or(|kept| kept == recipe.required[0])
        );
        *by_rate
            .entry((recipe.rate, recipe.kept_on_failure.is_some()))
            .or_default() += 1;
    }
    let counted: Vec<_> = by_rate.into_iter().collect();
    assert_eq!(
        counted,
        [
            ((1_500, false), 37),
            ((2_500, true), 144),
            ((10_000, false), 2_500)
        ]
    );
}

/// Phase 7 Task 26: the client's bonuses of the ranks against the official table (F 31069,
/// `docs/research/web/tables/03-ranking-bonuses.csv`). The client's rows stay the source (K411 (8), 2026-12-29: the
/// rank bonuses follow the client table); the three differences are named here, so a new one shows. The client's own text says 7 and 15 for the first two.
#[tokio::test]
async fn legend_bonus_matches_the_official_table() {
    use ro_protocol::enums::{EExternalBonusTypes as Kind, EPlayerRankingGroups as Ranking};

    let (_db, c) = content().await;
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/research/web/tables/03-ranking-bonuses.csv");
    let text = fs::read_to_string(path).unwrap();
    let kinds = |bonus: &str| -> Vec<Kind> {
        match bonus {
            "Max HP Bonus" => vec![Kind::MaxHpBonus],
            "Max MP Bonus" => vec![Kind::MaxMpBonus],
            "Physical Defense Bonus" => vec![Kind::PhysicalDef],
            "Physical Attack Bonus" => vec![Kind::PhysicalAttack],
            "Magic Bonus" => vec![Kind::MpStat],
            "Gold Bonus" => vec![Kind::EarnedDropGold],
            "Fire-Ice-Lightning Damage Bonus" => {
                vec![Kind::FireDamage, Kind::IceDamage, Kind::LightDamage]
            }
            "All Stat Bonus" => vec![Kind::AllStat],
            "BP Bonus" => vec![Kind::BattlePoint],
            "Attack Bonus against all monsters" => vec![Kind::PhysicalAttackAgainstMonster],
            "Physical Defense Bonus against all monsters" => {
                vec![Kind::PhysicalDefenseAgainstMonster]
            }
            other => panic!("unknown bonus {other}"),
        }
    };
    let mut compared = 0;
    let mut differences = Vec::new();
    for line in text.lines().skip(1) {
        let cells: Vec<&str> = line.split(',').collect();
        let [ranking, name, _, _, bonus, value, unit, _] = cells[..] else {
            panic!("{line}")
        };
        // The client numbers the grades, not the places: places 2 and 3 are the Champion, grade 2.
        let grade = match name {
            "Legend" | "First" => 1,
            "Champion" | "Second" => 2,
            "Epic" | "Third" => 3,
            "Master" | "Fourth" => 4,
            "Rookie" | "Fifth" => 5,
            other => panic!("unknown rank {other}"),
        };
        let rankings = if ranking == "player" {
            vec![Ranking::PrimaryBpRanking, Ranking::SecondaryBpRanking]
        } else {
            vec![Ranking::ClanRanking]
        };
        let official = (value.parse::<i32>().unwrap(), unit == "percent");
        for ranking in rankings {
            for kind in kinds(bonus) {
                let ours = c
                    .title_bonuses
                    .title(ranking, grade)
                    .iter()
                    .find(|b| b.kind == kind)
                    .map(|b| (b.value, b.is_percent));
                compared += 1;
                if ours != Some(official) {
                    differences.push((ranking, grade, kind, official.0, ours.map(|o| o.0)));
                }
            }
        }
    }
    // 75 single bonuses, those of the players in two rankings
    assert_eq!(compared, 34 * 2 + 41);
    assert_eq!(
        differences,
        [
            (Ranking::PrimaryBpRanking, 1, Kind::MpStat, 7, Some(10)),
            (Ranking::SecondaryBpRanking, 1, Kind::MpStat, 7, Some(10)),
            (
                Ranking::PrimaryBpRanking,
                2,
                Kind::EarnedDropGold,
                15,
                Some(20)
            ),
            (
                Ranking::SecondaryBpRanking,
                2,
                Kind::EarnedDropGold,
                15,
                Some(20)
            ),
            (Ranking::ClanRanking, 1, Kind::EarnedDropGold, 20, Some(10)),
        ]
    );
    for ranking in [
        Ranking::PrimaryBpRanking,
        Ranking::SecondaryBpRanking,
        Ranking::ClanRanking,
    ] {
        assert!(c.title_bonuses.title(ranking, 6).is_empty(), "five grades");
    }
    king_titles_follow_the_official_guide(&c);
}

/// WP-2.1: the 16 titles of the king (content/0361) with the bonuses and conditions of the official king guide F 18550
/// (2023-09-26), seeded by content/1005. All lie inside the client's `BONUS_CLAMPLIMIT`, so none is cut.
fn king_titles_follow_the_official_guide(c: &ro_content::Content) {
    use ro_protocol::enums::{ClassType, ECharacterGender, EExternalBonusTypes as Kind};
    let flat = |kind, value| ro_content::TitleBonus {
        kind,
        value,
        is_percent: false,
    };
    let percent = |kind, value| ro_content::TitleBonus {
        kind,
        value,
        is_percent: true,
    };
    let general: Vec<_> = [
        Kind::PhysicalAttackAgainstWarrior,
        Kind::PhysicalAttackAgainstRogue,
        Kind::PhysicalAttackAgainstMage,
        Kind::PhysicalAttackAgainstPriest,
        Kind::PhysicalDefenseAgainstWarrior,
        Kind::PhysicalDefenseAgainstRogue,
        Kind::PhysicalDefenseAgainstMage,
        Kind::PhysicalDefenseAgainstPriest,
    ]
    .into_iter()
    .map(|kind| percent(kind, 3))
    .collect();
    type Expected = (
        u8,
        Option<ClassType>,
        Option<ECharacterGender>,
        Vec<ro_content::TitleBonus>,
    );
    let expected: Vec<Expected> = vec![
        (1, None, None, vec![]),
        (
            2,
            None,
            Some(ECharacterGender::Female),
            vec![flat(Kind::AllStat, 5)],
        ),
        (3, None, None, vec![flat(Kind::MaxHpBonus, 150)]),
        (4, None, None, general),
        (
            5,
            Some(ClassType::ClassWarrior),
            None,
            vec![flat(Kind::PhysicalDef, 30)],
        ),
        (
            6,
            Some(ClassType::ClassMage),
            None,
            vec![flat(Kind::PhysicalDef, 30)],
        ),
        (
            7,
            Some(ClassType::ClassPriest),
            None,
            vec![percent(Kind::HealBooster, 5)],
        ),
        (8, None, None, vec![flat(Kind::PhysicalDef, 30)]),
        (
            9,
            Some(ClassType::ClassRogue),
            None,
            vec![flat(Kind::BattlePoint, 3)],
        ),
        (10, None, None, vec![percent(Kind::GatheringXp, 10)]),
        (11, None, None, vec![percent(Kind::CraftingXp, 10)]),
        (12, None, None, vec![]),
        (13, None, None, vec![]),
        (14, None, None, vec![percent(Kind::EarnedDropGold, 5)]),
        (15, None, None, vec![percent(Kind::MonsterXp, 5)]),
        (
            16,
            None,
            None,
            vec![
                percent(Kind::PhysicalAttackAgainstMonster, -5),
                percent(Kind::PhysicalDefenseAgainstMonster, -5),
            ],
        ),
    ];
    let sorted = |mut bonuses: Vec<ro_content::TitleBonus>| {
        bonuses.sort_by_key(|b| u8::from(b.kind));
        bonuses
    };
    let found: Vec<Expected> = ro_content::KingTitleId::all()
        .filter_map(|id| {
            let title = c.king_titles.title(id)?;
            Some((
                id.get(),
                title.required_class,
                title.required_gender,
                sorted(title.bonuses.clone()),
            ))
        })
        .collect();
    let expected: Vec<Expected> = expected
        .into_iter()
        .map(|(id, class, gender, bonuses)| (id, class, gender, sorted(bonuses)))
        .collect();
    assert_eq!(found, expected);
    let grants = |number, kind| {
        ro_content::KingTitleId::new(number)
            .and_then(|id| c.king_titles.title(id))
            .is_some_and(|title| title.grants(kind))
    };
    // Gambler: a free second Lucky Draw ticket; Trader: no tax at the Auction House and the offline merchant.
    assert!(grants(12, Kind::LuckyTicketBonus));
    assert!(grants(13, Kind::FreeAhTax) && grants(13, Kind::FreeMerchantTax));
    assert!(
        !grants(13, Kind::FreeAllTax),
        "the kingdom tax is not waived"
    );
    let privileged: Vec<u8> = ro_content::KingTitleId::all()
        .filter(|id| {
            [
                Kind::LuckyTicketBonus,
                Kind::FreeAhTax,
                Kind::FreeMerchantTax,
            ]
            .into_iter()
            .any(|kind| grants(id.get(), kind))
        })
        .map(ro_content::KingTitleId::get)
        .collect();
    assert_eq!(
        privileged,
        [12, 13],
        "vacuum guard: only Gambler and Trader"
    );
}

/// P9-480: the ten rows of the client's `RANK_REWARDS` (zone 6000, places 1 to 10) are all payable; none
/// carries a class, a rune or a chance the server cannot read.
#[tokio::test]
async fn the_client_rank_rewards_are_all_paid() {
    let (_db, c) = content().await;
    assert_eq!(c.rank_rewards.len(), 10, "rank_reward.md: 10 rows");
    assert!(
        c.rank_rewards.unpaid().is_empty(),
        "{:?}",
        c.rank_rewards.unpaid()
    );
    let zone = ro_util::ZoneId(6000);
    for place in 1..=10 {
        let paid = [ro_content::Nation::Karus, ro_content::Nation::Elmorad]
            .into_iter()
            .map(|nation| c.rank_rewards.for_place(zone, nation, place).count())
            .sum::<usize>();
        assert!(paid >= 1, "place {place} of zone 6000 gets an item");
    }
}

//! The fishing tables of the served build 17.0.1 (snapshot 2026-12-23) against the numbers of P9-471: the
//! level export of that build holds 197 fishing areas in 12 levels (148 in 9 levels in build 2026-12-04,
//! `group_14i`), 59 rods (30 new `Enhanced_*`, each with its `MMOFishEquip` asset and its item), the same
//! 41 fish, and new catch lists in the three Isle of Conquest areas (`MysticLeviathan` and
//! `captainsredbox` leave tier 2, `Shrimp` weighs 25 there). The numbers were counted on the snapshot's
//! `level-actors.jsonl` and `pak_data_assets.jsonl` (`docs/phase-9/p9-fish-area-content.csv`); the
//! importer reads the same files. Real snapshot and database (`RO_TEST_DB_URL` mandatory): category
//! `heavy`. The tables of build 2026-12-04 stay `group_14i`'s until the heavy tests move to 2026-12-23
//! (P9-460).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]

mod common;

use std::fs;
use std::path::PathBuf;

use common::shared::{ImportedGroup, check};
use common::{build, count, texts};
use ro_import::ImportOptions;
use ro_import::extract::ExtractorRegistry;
use ro_import::registry::RegistrySteps;
use tempfile::TempDir;

/// The served build whose snapshot this test imports.
const BUILD_17_0_1: &str = "2026-12-23";

/// The fishing tables and their rows in build 2026-12-23.
const IMPORTED: [(&str, i64); 5] = [
    ("fish", 41),
    ("fishing_rod", 59),
    ("map_fishing_area", 197),
    ("map_fishing_area_fish", 3_139),
    ("map_fishing_area_rod", 6_744),
];

/// Imported because the fish and rod tables refer to it (`content.item`, 14b).
const REFERRED: [&str; 1] = ["item"];

/// The fishing areas of each level of build 2026-12-23: 12 levels, 197 areas.
const AREAS_PER_LEVEL: [(&str, i64); 12] = [
    ("/Game/Maps/ArdenValley/L_65LVLMap", 23),
    ("/Game/Maps/DeathValley/L_IsleOfConquest_Revize", 3),
    ("/Game/Maps/Dorion/L_Dorion", 9),
    ("/Game/Maps/HaddarLighlands/L_HaddarLighlands", 6),
    ("/Game/Maps/HagardCastle/L_HagardCastle", 6),
    ("/Game/Maps/L_DeathValleyClassic", 29),
    ("/Game/Maps/LunaskarKingdom/L_LunaskarKingdom", 19),
    ("/Game/Maps/ProteanKingdom/L_ProteanKingdom", 39),
    ("/Game/Maps/REMAKE/HaddarHagard/L_HaddarLighlandsNew", 2),
    ("/Game/Maps/REMAKE/HaddarHagard/L_HagardCastleNew", 2),
    ("/Game/Maps/REMAKE/LunaskarKingdom/L_LunaskarKingdomNew", 38),
    ("/Game/Maps/REMAKE/ProteanKingdom/L_ProteanKingdomNew", 21),
];

const ISLE_OF_CONQUEST: &str = "/Game/Maps/DeathValley/L_IsleOfConquest_Revize";
const ISLE_OF_CONQUEST_AREAS: [&str; 3] = ["FishArea5_9", "FishArea6", "FishArea7"];

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The fishing mappings and the item mapping in a directory of their own; the snapshot is real.
fn fishing_options() -> (TempDir, ImportOptions) {
    let dir = tempfile::tempdir().unwrap();
    for name in IMPORTED
        .iter()
        .map(|(name, _)| *name)
        .chain(REFERRED.iter().copied())
    {
        let file = format!("{name}.toml");
        fs::copy(
            repository().join("docs/data/mapping").join(&file),
            dir.path().join(&file),
        )
        .unwrap();
    }
    let options = ImportOptions {
        builds_dir: repository().join("data/builds"),
        build: build(BUILD_17_0_1),
        mapping_dir: dir.path().to_owned(),
        only: None,
        registry: ExtractorRegistry::builtin(),
        registries: RegistrySteps::builtin(),
        repository_root: repository(),
    };
    (dir, options)
}

async fn the_tables_hold_the_rows_of_17_0_1(group: &ImportedGroup) {
    let pool = group.db.pool();
    let mut compared = 0;
    for (table, rows) in IMPORTED {
        assert_eq!(
            count(pool, &format!("content.{table}")).await,
            rows,
            "{table}"
        );
        compared += rows;
    }
    // Vacuum guard (R-TEST-3): every row of the five tables was counted.
    assert_eq!(compared, 41 + 59 + 197 + 3_139 + 6_744);
}

async fn every_level_holds_its_areas(group: &ImportedGroup) {
    let rows = texts(
        group.db.pool(),
        "SELECT level_path || ' ' || count(*) FROM content.map_fishing_area GROUP BY level_path \
         ORDER BY level_path COLLATE \"C\"",
    )
    .await;
    let expected: Vec<String> = AREAS_PER_LEVEL
        .iter()
        .map(|(level, areas)| format!("{level} {areas}"))
        .collect();
    assert_eq!(rows, expected);
    assert_eq!(AREAS_PER_LEVEL.iter().map(|(_, n)| n).sum::<i64>(), 197);
}

async fn the_new_rods_are_enhanced_and_have_their_items(group: &ImportedGroup) {
    let pool = group.db.pool();
    let enhanced = texts(
        pool,
        "SELECT count(*)::text FROM content.fishing_rod WHERE fishing_rod_asset LIKE '%/Enhanced%'",
    )
    .await;
    // 3 in build 2026-12-04, 30 more (`Enhanced_*_1` to `_10`) in 17.0.1.
    assert_eq!(enhanced, ["33"]);
    let without_item = texts(
        pool,
        "SELECT fishing_rod_asset FROM content.fishing_rod r \
         WHERE NOT EXISTS (SELECT 1 FROM content.item i WHERE i.item_id = r.item_id) \
         ORDER BY fishing_rod_asset",
    )
    .await;
    assert_eq!(
        without_item,
        Vec::<String>::new(),
        "rods without their item"
    );
}

async fn the_isle_of_conquest_lists_are_those_of_17_0_1(group: &ImportedGroup) {
    let pool = group.db.pool();
    for area in ISLE_OF_CONQUEST_AREAS {
        let tier = |tier: i32| {
            format!(
                "SELECT regexp_replace(fish_asset, '^.*/([^/.]+)\\.[^/]*$', '\\1') || '=' || drop_count \
                 FROM content.map_fishing_area_fish \
                 WHERE level_path = '{ISLE_OF_CONQUEST}' AND actor_name = '{area}' AND tier = {tier} \
                 ORDER BY position"
            )
        };
        assert_eq!(
            texts(pool, &tier(2)).await,
            [
                "Salmon=2",
                "Perch=2",
                "Bonito=2",
                "Shrimp=25",
                "Carp=4",
                "BluefinTuna=4",
                "Herring=4",
                "LostPearl=3",
                "NapoleonFish=4",
                "Rockfish=4",
                "Squid=3",
                "Cod=2",
                "Stingray=2",
                "Lobster=3",
            ],
            "{area} tier 2"
        );
        assert_eq!(
            texts(pool, &tier(4)).await,
            [
                "captainsredbox=3",
                "MysticLeviathan=1",
                "Mussels=10",
                "Scallops=10"
            ],
            "{area} tier 4"
        );
    }
}

#[tokio::test]
async fn the_fishing_tables_of_build_17_0_1() {
    let (_dir, options) = fishing_options();
    let group = ImportedGroup::import(&options).await;
    check("rows", the_tables_hold_the_rows_of_17_0_1(&group)).await;
    check("areas per level", every_level_holds_its_areas(&group)).await;
    check(
        "enhanced rods",
        the_new_rods_are_enhanced_and_have_their_items(&group),
    )
    .await;
    check(
        "Isle of Conquest",
        the_isle_of_conquest_lists_are_those_of_17_0_1(&group),
    )
    .await;
}

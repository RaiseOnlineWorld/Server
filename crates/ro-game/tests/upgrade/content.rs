//! The items and the upgrade rows of the upgrade tests.

use ro_content::upgrade::{
    AccessoryRow, BoosterRow, CostRow, EnchantRow, MaterialRow, RateRow, UpgradeRows,
};
use ro_content::{
    Content, ExternalBooster, Item, ItemBase, ItemDef, ItemGear, RecipeScroll, RewindableRecipe,
    UpgradeMaterial, UpgradeRate,
};
use ro_protocol::enums::SpinBoardPriceType;
use ro_util::{Gold, ItemId};

// Real item numbers of build 2026-12-04 (`content.item`), with the values the upgrade reads.
/// The anvil of the test level (`content.map_anvil`) and where it stands: the real one of L_Dorion.
pub const ANVIL: &str = "DorionAnvil_2";
pub const ANVIL_AT: glam::Vec3 = glam::Vec3::new(-89_691.74, -3_446.050_3, -308.038_73);

pub const BRACERS_1: ItemId = ItemId(201_004_001);
pub const BRACERS_2: ItemId = ItemId(201_004_002);
pub const BRACERS_3: ItemId = ItemId(201_004_003);
pub const BRACERS_6: ItemId = ItemId(201_004_006);
pub const BRACERS_7: ItemId = ItemId(201_004_007);
pub const STRONG_BRACERS_1: ItemId = ItemId(201_004_011);
pub const RARE_6: ItemId = ItemId(203_001_006);
pub const RARE_7: ItemId = ItemId(203_001_007);
pub const EPIC_7: ItemId = ItemId(205_001_007);
pub const REFINED_7_1: ItemId = ItemId(1_205_001_001);
pub const REFINED_7_2: ItemId = ItemId(1_205_001_002);
pub const EARRING: ItemId = ItemId(310_500_107);
pub const EARRING_1: ItemId = ItemId(310_500_108);
pub const EARRING_2: ItemId = ItemId(310_500_109);
pub const OTHER_EARRING_1: ItemId = ItemId(310_550_105);
pub const NYRA_5: ItemId = ItemId(620_012_005);
pub const NYRA_6: ItemId = ItemId(620_012_006);
pub const NYRA_7: ItemId = ItemId(620_012_007);

pub const COMMON_SCROLL: ItemId = ItemId(379_221_000);
pub const RARE_SCROLL: ItemId = ItemId(379_205_000);
pub const STRENGTH_SCROLL: ItemId = ItemId(379_222_000);
pub const REFINEMENT_SCROLL: ItemId = ItemId(379_256_000);
pub const REFINED_SCROLL: ItemId = ItemId(379_257_000);
pub const RESTORATION_SCROLL: ItemId = ItemId(379_261_000);
pub const EARRING_SCROLL: ItemId = ItemId(379_165_000);
pub const EARRING_DEGRADE: ItemId = ItemId(379_168_000);
pub const NYRA_SCROLL: ItemId = ItemId(379_263_000);
pub const RARE_SHARD: ItemId = ItemId(370_014_000);
pub const EARRING_SHARD: ItemId = ItemId(370_021_000);
pub const ARCANA: ItemId = ItemId(810_411_200);
pub const GUARANTEED: ItemId = ItemId(810_419_000);
pub const LUCKY_CHARM: ItemId = ItemId(379_258_000);
pub const GUARANTEED_REFINED: ItemId = ItemId(810_420_000);
pub const COUPON: ItemId = ItemId(810_421_000);
pub const POTION: ItemId = ItemId(389_010_000);
/// The Epic Arcstone and the Arcstone Upgrade Scroll (WP-5.4).
pub const ARCSTONE: ItemId = ItemId(508_150_115);
pub const ARCSTONE_SCROLL: ItemId = ItemId(379_266_000);

/// `Duration` of the bracers of every grade but +7, which has its own, so that a duration shows which
/// item it comes from.
pub const BRACERS_DURATION: i32 = 8_000;
pub const BRACERS_7_DURATION: i32 = 8_700;
pub const MAX_WEIGHT: i32 = 1_000;
pub const GOLD: i64 = 1_000_000;
pub const CAP: Gold = Gold(2_100_000_000);

fn def(id: ItemId, name: &str, kind: i32, class: i32, countable: i32, duration: i32) -> ItemDef {
    let mut def = ItemDef::from_item(Item {
        item_id: id,
        extension_number: 0,
        name: name.to_owned(),
        kind,
        slot: 0,
        race_code: 0,
        class_code: 0,
        required_level: 0,
        weight: if countable == 1 { 0 } else { 20 },
        defense: 0,
        strength_bonus: i32::from(id == STRONG_BRACERS_1),
        stamina_bonus: 0,
        dexterity_bonus: 0,
        intelligence_bonus: 0,
        charisma_bonus: 0,
        maximum_health_bonus: 0,
        maximum_mana_bonus: 0,
        duration,
        countable,
    });
    def.gear = ItemGear {
        quality: class,
        ..ItemGear::default()
    };
    def
}

pub fn items() -> Vec<ItemDef> {
    let bracers = "Warrior Leather Bracers";
    let plate = "Warrior Elite Chestplate";
    let gear = |id, name: &str, class, duration| def(id, name, 210, class, 0, duration);
    let scroll = |id, name: &str| def(id, name, 98, 0, 1, 1);
    let single = |id, name: &str, duration| def(id, name, 255, 0, 0, duration);
    vec![
        gear(BRACERS_1, &format!("{bracers} (+1)"), 1, BRACERS_DURATION),
        gear(BRACERS_2, &format!("{bracers} (+2)"), 1, BRACERS_DURATION),
        gear(BRACERS_3, &format!("{bracers} (+3)"), 1, BRACERS_DURATION),
        gear(BRACERS_6, &format!("{bracers} (+6)"), 1, BRACERS_DURATION),
        gear(BRACERS_7, &format!("{bracers} (+7)"), 1, BRACERS_7_DURATION),
        gear(
            STRONG_BRACERS_1,
            &format!("{bracers} (+1)"),
            1,
            BRACERS_DURATION,
        ),
        gear(RARE_6, "Warrior Chain Chestplate (+6)", 2, 9_000),
        gear(RARE_7, "Warrior Chain Chestplate (+7)", 2, 9_000),
        gear(EPIC_7, &format!("{plate} (+7)"), 3, 18_000),
        gear(REFINED_7_1, &format!("{plate} (+7.1)"), 5, 18_000),
        gear(REFINED_7_2, &format!("{plate} (+7.2)"), 5, 18_000),
        def(EARRING, "Mystic Earring", 91, 3, 0, 1),
        def(EARRING_1, "Mystic Earring (+1)", 91, 3, 0, 1),
        def(EARRING_2, "Mystic Earring (+2)", 91, 3, 0, 1),
        def(OTHER_EARRING_1, "Cleric's Earring (+1)", 91, 3, 0, 1),
        def(NYRA_5, "Nyra (Lv5)", 229, 100, 0, 1),
        def(NYRA_6, "Nyra (Lv6)", 229, 100, 0, 1),
        def(NYRA_7, "Nyra (Lv7)", 229, 100, 0, 1),
        scroll(COMMON_SCROLL, "Common Upgrade Scroll"),
        scroll(RARE_SCROLL, "Rare Upgrade Scroll"),
        scroll(STRENGTH_SCROLL, "Common Enchant Scroll (Strength)"),
        scroll(REFINEMENT_SCROLL, "Refinement Scroll"),
        scroll(REFINED_SCROLL, "Refined Item Upgrade Scroll"),
        scroll(RESTORATION_SCROLL, "Restoration Scroll"),
        scroll(EARRING_SCROLL, "Epic Accessory Upgrade Scroll"),
        scroll(EARRING_DEGRADE, "Epic Accessory Degrade Scroll"),
        scroll(NYRA_SCROLL, "Fairy Upgrade Enhancer (25%)"),
        def(RARE_SHARD, "Rare Armor Shard", 95, 0, 1, 0),
        def(EARRING_SHARD, "Epic Accessory Shard", 95, 0, 1, 0),
        single(ARCANA, "Arcana Scroll", 1),
        single(GUARANTEED, "Guaranteed item upgrade scroll", 7),
        single(LUCKY_CHARM, "Lucky Charm", 1),
        def(ARCSTONE, "Epic Arcstone", 192, 0, 0, 1),
        scroll(ARCSTONE_SCROLL, "Arcstone Upgrade Scroll"),
        single(
            GUARANTEED_REFINED,
            "Guaranteed refinement upgrade scroll",
            9,
        ),
        single(COUPON, "Guaranteed relic upgrade scroll", 1),
        def(POTION, "Potion", 97, 0, 1, 0),
    ]
}

fn rate(class: i32, (grade, sub_grade): (i32, i32), scroll: ItemId, base: i32) -> RateRow {
    let accessory = [EARRING_SCROLL, EARRING_DEGRADE].contains(&scroll);
    RateRow {
        group: if accessory { 3 } else { 1 },
        class,
        grade,
        sub_grade,
        scroll,
        rate: UpgradeRate {
            base,
            booster: if grade >= 6 { 1_000 } else { 0 },
        },
    }
}

fn cost(class: i32, grade: i32, scroll: ItemId, gold: i64) -> CostRow {
    CostRow {
        scroll,
        class,
        grade,
        sub_grade: (scroll == RESTORATION_SCROLL).then_some(1),
        gold: Gold(gold),
    }
}

/// The rows of the tests' items, with the real fees and chances where the test items are real ones.
fn upgrades() -> UpgradeRows {
    let shard = |item, count| UpgradeMaterial { item, count };
    let earring = |grade, scroll, is_degrade, count| AccessoryRow {
        class: 3,
        grade,
        is_degrade,
        scroll,
        gold: Gold(if is_degrade { 100_000 } else { 400_000 }),
        material: shard(EARRING_SHARD, count),
    };
    let booster = |id, price, maximum_price, maximum_bonus| BoosterRow {
        id,
        price,
        booster: ExternalBooster {
            maximum_price,
            maximum_bonus,
        },
    };
    UpgradeRows {
        rates: vec![
            rate(1, (1, 0), COMMON_SCROLL, 10_000),
            rate(1, (1, 0), RARE_SCROLL, 10_000),
            // Certain, and the rate has a booster part all the same.
            RateRow {
                rate: UpgradeRate {
                    base: 10_000,
                    booster: 3_000,
                },
                ..rate(1, (2, 0), COMMON_SCROLL, 10_000)
            },
            rate(1, (6, 0), COMMON_SCROLL, 7_500),
            rate(1, (6, 0), RARE_SCROLL, 7_500),
            // A small booster part: beside the paid chance alone it is too much for the cap.
            RateRow {
                rate: UpgradeRate {
                    base: 9_500,
                    booster: 100,
                },
                ..rate(1, (1, 0), STRENGTH_SCROLL, 9_500)
            },
            rate(2, (6, 0), RARE_SCROLL, 6_000),
            rate(3, (7, 0), REFINEMENT_SCROLL, 10_000),
            rate(5, (7, 1), REFINED_SCROLL, 3_000),
            rate(5, (7, 1), RESTORATION_SCROLL, 10_000),
            rate(3, (0, 0), EARRING_SCROLL, 4_620),
            rate(3, (1, 0), EARRING_SCROLL, 4_620),
            rate(3, (2, 0), EARRING_DEGRADE, 10_000),
        ],
        costs: vec![
            cost(1, 1, COMMON_SCROLL, 800),
            cost(1, 1, RARE_SCROLL, 800),
            cost(1, 2, COMMON_SCROLL, 1_200),
            cost(1, 6, COMMON_SCROLL, 8_000),
            // A fee without a chance, as the refinement of the tools has it.
            cost(1, 6, REFINEMENT_SCROLL, 120_000),
            cost(1, 6, RARE_SCROLL, 8_000),
            cost(2, 6, RARE_SCROLL, 40_000),
            cost(3, 7, REFINEMENT_SCROLL, 120_000),
            cost(5, 7, REFINED_SCROLL, 250_000),
            cost(5, 7, RESTORATION_SCROLL, 250_000),
        ],
        materials: vec![MaterialRow {
            group: 1,
            class: 2,
            grade: 6,
            material: shard(RARE_SHARD, 2),
        }],
        enchants: vec![EnchantRow {
            class: 1,
            kind: 210,
            scroll: STRENGTH_SCROLL,
            gold: Gold(250_000),
        }],
        accessories: vec![
            earring(0, EARRING_SCROLL, false, 1),
            earring(1, EARRING_SCROLL, false, 2),
            earring(2, EARRING_DEGRADE, true, 0),
        ],
        recipes: [(NYRA_5, 6, NYRA_6, NYRA_5), (NYRA_6, 7, NYRA_7, NYRA_5)]
            .map(|(item, next_grade, success, fail)| RewindableRecipe {
                item,
                next_grade,
                booster: LUCKY_CHARM,
                success,
                fail,
                scrolls: vec![RecipeScroll {
                    scroll: NYRA_SCROLL,
                    rate: UpgradeRate {
                        base: 2_500,
                        booster: 2_500,
                    },
                    gold: Gold(25_000),
                }],
            })
            .to_vec(),
        boosters: vec![
            booster(1, SpinBoardPriceType::PriceGold, 100_000_000, 10.0),
            booster(2, SpinBoardPriceType::PriceExperience, 1_000_000_000, 5.0),
            booster(3, SpinBoardPriceType::PriceBattlePoint, 75_000, 10.0),
            booster(4, SpinBoardPriceType::PriceRiseCash, 0, 0.0),
        ],
        links: Vec::new(),
    }
}

/// The rows of the tests without an anvil.
fn without_anvil() -> ro_content::test_support::ContentBuilder {
    let mut builder = crate::common::content_builder(crate::common::dorion()).upgrades(upgrades());
    for def in items() {
        let base = ItemBase {
            item_base_id: ItemId(def.item.item_id.0 / 1000 * 1000),
            extension_number: 0,
        };
        builder = builder.item_def(def).item_base(base);
    }
    builder
}

/// The content of the tests; `edit` may change its rows.
pub fn content_with(
    edit: impl FnOnce(
        ro_content::test_support::ContentBuilder,
    ) -> ro_content::test_support::ContentBuilder,
) -> Content {
    // The level's anvil, where the player stands (`fixture::smith_with`).
    edit(without_anvil().anvil(crate::common::DORION_LEVEL, ANVIL, ANVIL_AT))
        .build()
        .unwrap()
}

/// The test content whose only anvil stands in the level `level_path`, at [`ANVIL_AT`].
pub fn content_with_anvil_in(level_path: &str) -> Content {
    without_anvil()
        .anvil(level_path, ANVIL, ANVIL_AT)
        .build()
        .unwrap()
}

/// The test content whose only anvil stands at [`ANVIL_AT`] in the World Partition cell `cell` of
/// L_Dorion, as client 17.0.0 places it (K297).
pub fn content_with_anvil_in_cell(cell: &str) -> Content {
    without_anvil()
        .anvil_in_cell(crate::common::DORION_LEVEL, cell, ANVIL, ANVIL_AT)
        .build()
        .unwrap()
}

pub fn content() -> Content {
    content_with(|builder| builder)
}

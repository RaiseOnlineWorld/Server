//! The lookups of the upgrade tables on a few items of build 2026-12-04 (their numbers, names, classes,
//! kinds and `effect1` values; the counts over all items are in `tests/phase3_items_real/upgrade.rs`).

use ro_protocol::enums::SpinBoardPriceType;
use ro_util::{Gold, ItemId};

use super::*;
use crate::item::{Item, ItemDef, ItemGear, ItemTable};

const COMMON_SCROLL: ItemId = ItemId(379_221_000);
const STRENGTH_SCROLL: ItemId = ItemId(379_222_000);
const EPIC_STRENGTH_SCROLL: ItemId = ItemId(379_022_000);
const EARRING_SCROLL: ItemId = ItemId(379_165_000);
const EARRING_DEGRADE: ItemId = ItemId(379_168_000);

fn item(id: i32, name: &str, kind: i32, class: i32) -> ItemDef {
    let mut def = ItemDef::from_item(Item {
        item_id: ItemId(id),
        extension_number: 0,
        name: name.to_owned(),
        kind,
        slot: 0,
        race_code: 0,
        class_code: 0,
        required_level: 0,
        weight: 0,
        defense: 0,
        strength_bonus: 0,
        stamina_bonus: 0,
        dexterity_bonus: 0,
        intelligence_bonus: 0,
        charisma_bonus: 0,
        maximum_health_bonus: 0,
        maximum_mana_bonus: 0,
        duration: 100,
        countable: 0,
    });
    def.gear = ItemGear {
        quality: class,
        ..ItemGear::default()
    };
    def
}

fn strong(mut def: ItemDef) -> ItemDef {
    def.item.strength_bonus = 12;
    def
}

/// The items the tests upgrade.
fn items() -> Vec<ItemDef> {
    vec![
        item(COMMON_SCROLL.0, "Common Upgrade Scroll", 98, 0),
        item(STRENGTH_SCROLL.0, "Common Enchant Scroll (Strength)", 98, 0),
        item(
            EPIC_STRENGTH_SCROLL.0,
            "Epic Enchant Scroll (Strength)",
            98,
            0,
        ),
        // Common armor with its strength variant, and an unrelated neighbour number.
        item(201_004_001, "Warrior Leather Bracers (+1)", 210, 1),
        item(201_004_002, "Warrior Leather Bracers (+2)", 210, 1),
        strong(item(201_004_011, "Warrior Leather Bracers (+1)", 210, 1)),
        strong(item(201_004_012, "Warrior Leather Bracers (+2)", 210, 1)),
        // Epic armor at +7, plain and with strength, and the refined items.
        item(205_001_007, "Warrior Elite Chestplate (+7)", 210, 3),
        strong(item(205_001_017, "Warrior Elite Chestplate (+7)", 210, 3)),
        item(1_205_001_001, "Warrior Elite Chestplate (+7.1)", 210, 5),
        strong(item(
            1_205_101_001,
            "Warrior Elite Chestplate (+7.1)",
            210,
            5,
        )),
        // The refined ladder: the last sub grade of +7, the first of +8, the top.
        item(1_205_001_004, "Warrior Elite Chestplate (+7.4)", 210, 5),
        item(1_205_001_005, "Warrior Elite Chestplate (+8.1)", 210, 5),
        item(1_205_001_020, "Warrior Elite Chestplate (+9.10)", 210, 5),
        item(1_205_001_021, "Warrior Elite Chestplate (+10)", 210, 5),
        // Accessories: the first grade has no number in its name.
        item(310_500_107, "Mystic Earring", 91, 3),
        item(310_500_108, "Mystic Earring (+1)", 91, 3),
        item(310_500_109, "Mystic  Earring (+2)", 91, 3),
        item(310_500_110, "MysticEarring (+3)", 91, 3),
        // The next number is another item.
        item(310_550_104, "Cleric's Earring (+5)", 91, 3),
        item(310_550_105, "Priest's Earring (+6)", 91, 3),
    ]
}

fn rate(group: i32, class: i32, grade: i32, sub_grade: i32, scroll: ItemId, base: i32) -> RateRow {
    RateRow {
        group,
        class,
        grade,
        sub_grade,
        scroll,
        rate: UpgradeRate {
            base,
            booster: 1000,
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

fn accessory(grade: i32, scroll: ItemId, is_degrade: bool, count: u32) -> AccessoryRow {
    AccessoryRow {
        class: 3,
        grade,
        is_degrade,
        scroll,
        gold: Gold(100_000),
        material: UpgradeMaterial {
            item: ItemId(370_021_000),
            count,
        },
    }
}

fn rows() -> UpgradeRows {
    UpgradeRows {
        rates: vec![
            rate(1, 1, 1, 0, COMMON_SCROLL, 10_000),
            rate(1, 1, 2, 0, COMMON_SCROLL, 9_000),
            rate(1, 1, 1, 0, STRENGTH_SCROLL, 9_500),
            rate(1, 3, 7, 0, REFINEMENT_SCROLL, 8_000),
            rate(1, 3, 7, 0, EPIC_STRENGTH_SCROLL, 10_000),
            rate(1, 5, 7, 1, RESTORATION_SCROLL, 7_000),
            rate(1, 5, 7, 4, RESTORATION_SCROLL, 7_000),
            rate(1, 5, 7, 4, REFINED_UPGRADE_SCROLL, 3_000),
            rate(1, 5, 9, 10, REFINED_UPGRADE_SCROLL, 3_000),
            rate(1, 5, 10, 0, REFINED_UPGRADE_SCROLL, 3_000),
            rate(3, 3, 0, 0, EARRING_SCROLL, 4_620),
            rate(3, 3, 2, 0, EARRING_SCROLL, 4_620),
            rate(3, 3, 5, 0, EARRING_SCROLL, 4_620),
            rate(3, 3, 2, 0, EARRING_DEGRADE, 10_000),
        ],
        costs: vec![
            cost(1, 1, COMMON_SCROLL, 800),
            cost(1, 2, COMMON_SCROLL, 1_200),
            cost(3, 7, REFINEMENT_SCROLL, 120_000),
            cost(3, 6, COMMON_SCROLL, 1),
            cost(5, 7, RESTORATION_SCROLL, 250_000),
            cost(5, 7, REFINED_UPGRADE_SCROLL, 250_000),
            cost(5, 9, REFINED_UPGRADE_SCROLL, 250_000),
            cost(5, 10, REFINED_UPGRADE_SCROLL, 250_000),
        ],
        materials: vec![
            MaterialRow {
                group: 1,
                class: 1,
                grade: 2,
                material: UpgradeMaterial {
                    item: ItemId(370_014_000),
                    count: 2,
                },
            },
            // A shard row that only the plain grade upgrade may read.
            MaterialRow {
                group: 1,
                class: 3,
                grade: 7,
                material: UpgradeMaterial {
                    item: ItemId(370_015_000),
                    count: 4,
                },
            },
        ],
        enchants: [(1, STRENGTH_SCROLL), (3, EPIC_STRENGTH_SCROLL)]
            .map(|(class, scroll)| EnchantRow {
                class,
                kind: 210,
                scroll,
                gold: Gold(250_000),
            })
            .to_vec(),
        accessories: vec![
            accessory(0, EARRING_SCROLL, false, 1),
            accessory(2, EARRING_SCROLL, false, 4),
            accessory(5, EARRING_SCROLL, false, 4),
            accessory(2, EARRING_DEGRADE, true, 0),
        ],
        recipes: Vec::new(),
        boosters: vec![
            BoosterRow {
                id: 1,
                price: SpinBoardPriceType::PriceGold,
                booster: ExternalBooster {
                    maximum_price: 100,
                    maximum_bonus: 10.0,
                },
            },
            BoosterRow {
                id: 301,
                price: SpinBoardPriceType::PriceGold,
                booster: ExternalBooster {
                    maximum_price: 300,
                    maximum_bonus: 8.0,
                },
            },
            BoosterRow {
                id: 4,
                price: SpinBoardPriceType::PriceRiseCash,
                booster: ExternalBooster {
                    maximum_price: 0,
                    maximum_bonus: 0.0,
                },
            },
        ],
        links: Vec::new(),
    }
}

struct Tables {
    items: ItemTable,
    table: UpgradeTable,
}

impl Tables {
    fn of(items: Vec<ItemDef>, rows: UpgradeRows) -> Self {
        let items = ItemTable::new(items, Vec::new());
        let table = UpgradeTable::new(rows, &items).unwrap();
        Self { items, table }
    }

    fn new() -> Self {
        Self::of(items(), rows())
    }

    fn anvil(&self, item: i32, scroll: ItemId) -> Result<AnvilUpgrade, NoUpgrade> {
        self.table
            .anvil(self.items.get(ItemId(item)).unwrap(), scroll)
    }

    fn accessory(&self, item: i32, scroll: ItemId) -> Result<AccessoryUpgrade, NoUpgrade> {
        self.table
            .accessory(self.items.get(ItemId(item)).unwrap(), scroll)
    }
}

#[test]
fn a_grade_upgrade_takes_its_fee_chance_and_shards_and_gives_the_next_grade() {
    let t = Tables::new();
    assert_eq!(
        t.anvil(201_004_001, COMMON_SCROLL),
        Ok(AnvilUpgrade {
            operation: AnvilOperation::Grade,
            gold: Gold(800),
            rate: UpgradeRate {
                base: 10_000,
                booster: 1000
            },
            material: None,
            result: ItemId(201_004_002),
            result_grade: 2,
        })
    );
    // The next number of +2 is no item: no result, although fee, chance and shards exist.
    assert_eq!(t.anvil(201_004_002, COMMON_SCROLL), Err(NoUpgrade::Result));
    let mut more = items();
    more.push(item(201_004_003, "Warrior Leather Bracers (+3)", 210, 1));
    let t = Tables::of(more, rows());
    let second = t.anvil(201_004_002, COMMON_SCROLL).unwrap();
    assert_eq!(
        second.material,
        Some(UpgradeMaterial {
            item: ItemId(370_014_000),
            count: 2
        })
    );
    assert_eq!(second.result, ItemId(201_004_003));
}

#[test]
fn the_next_number_is_a_result_only_when_it_is_the_same_item_one_grade_up() {
    for (name, kind, class) in [
        ("Warrior Leather Bracers (+4)", 210, 1),
        ("Warrior Leather Boots (+3)", 210, 1),
        ("Warrior Leather Bracers (+3)", 220, 1),
        ("Warrior Leather Bracers (+3)", 210, 2),
        ("Warrior Leather Bracers (+3.1)", 210, 1),
        ("Warrior Leather Bracers", 210, 1),
    ] {
        let mut more = items();
        more.push(item(201_004_003, name, kind, class));
        assert_eq!(
            Tables::of(more, rows()).anvil(201_004_002, COMMON_SCROLL),
            Err(NoUpgrade::Result),
            "{name} {kind} {class}"
        );
    }
}

#[test]
fn a_scroll_that_has_no_fee_or_no_chance_for_the_item_does_nothing() {
    let t = Tables::new();
    assert_eq!(
        t.anvil(201_004_001, REFINEMENT_SCROLL),
        Err(NoUpgrade::Scroll)
    );
    assert_eq!(t.anvil(310_500_107, EARRING_SCROLL), Err(NoUpgrade::Kind));
    assert_eq!(
        t.anvil(COMMON_SCROLL.0, COMMON_SCROLL),
        Err(NoUpgrade::Kind)
    );
    assert_eq!(
        t.accessory(201_004_001, COMMON_SCROLL),
        Err(NoUpgrade::Kind)
    );
    let mut without = rows();
    without.rates.clear();
    assert_eq!(
        Tables::of(items(), without).anvil(201_004_001, COMMON_SCROLL),
        Err(NoUpgrade::Rate)
    );
}

#[test]
fn a_refinement_keeps_the_stat_of_the_item_and_a_restoration_gives_it_back() {
    let t = Tables::new();
    for (plain, refined) in [(205_001_007, 1_205_001_001), (205_001_017, 1_205_101_001)] {
        let there = t.anvil(plain, REFINEMENT_SCROLL).unwrap();
        assert_eq!(
            (there.operation, there.result, there.material),
            (AnvilOperation::Refinement, ItemId(refined), None)
        );
        let back = t.anvil(refined, RESTORATION_SCROLL).unwrap();
        assert_eq!(
            (back.operation, back.result),
            (AnvilOperation::Restoration, ItemId(plain))
        );
    }
    // The fee of a restoration holds at the first sub grade only.
    assert_eq!(
        t.anvil(1_205_001_004, RESTORATION_SCROLL),
        Err(NoUpgrade::Scroll)
    );
}

#[test]
fn two_refined_items_with_the_same_stats_are_told_apart_by_the_link_or_not_at_all() {
    let mut twins = items();
    twins.push(item(
        1_205_002_001,
        "Warrior Elite Chestplate (+7.1)",
        210,
        5,
    ));
    assert_eq!(
        Tables::of(twins.clone(), rows()).anvil(205_001_007, REFINEMENT_SCROLL),
        Err(NoUpgrade::Result)
    );
    for link in [
        (ItemId(1_205_002_001), 205_001_007),
        (ItemId(205_001_007), 1_205_002_001),
    ] {
        let linked = UpgradeRows {
            links: vec![link],
            ..rows()
        };
        assert_eq!(
            Tables::of(twins.clone(), linked)
                .anvil(205_001_007, REFINEMENT_SCROLL)
                .map(|u| u.result),
            Ok(ItemId(1_205_002_001)),
            "{link:?}"
        );
    }
}

#[test]
fn the_refined_ladder_goes_over_the_main_grades_to_the_top() {
    let t = Tables::new();
    for (from, to, grade) in [
        (1_205_001_004, 1_205_001_005, 8),
        (1_205_001_020, 1_205_001_021, 10),
    ] {
        let step = t.anvil(from, REFINED_UPGRADE_SCROLL).unwrap();
        assert_eq!(
            (step.operation, step.result, step.result_grade),
            (AnvilOperation::RefinedGrade, ItemId(to), grade)
        );
    }
    assert_eq!(
        t.anvil(1_205_001_021, REFINED_UPGRADE_SCROLL),
        Err(NoUpgrade::Result)
    );
}

#[test]
fn an_enchant_gives_the_item_with_the_stat_and_never_changes_a_stat() {
    let t = Tables::new();
    let enchanted = t.anvil(201_004_001, STRENGTH_SCROLL).unwrap();
    assert_eq!(
        (enchanted.operation, enchanted.result, enchanted.gold),
        (AnvilOperation::Enchant, ItemId(201_004_011), Gold(250_000))
    );
    assert_eq!(
        t.anvil(201_004_011, STRENGTH_SCROLL),
        Err(NoUpgrade::Result)
    );
    // Two items with the stat: no result.
    let mut twins = items();
    twins.push(strong(item(
        201_004_021,
        "Warrior Leather Bracers (+1)",
        210,
        1,
    )));
    assert_eq!(
        Tables::of(twins, rows()).anvil(201_004_001, STRENGTH_SCROLL),
        Err(NoUpgrade::Result)
    );
}

#[test]
fn the_stat_of_a_scroll_is_the_one_its_name_ends_with() {
    for (name, stat) in [
        ("Common Enchant Scroll (Strength)", EnchantStat::Strength),
        ("Rare Enchant Scroll (Health)", EnchantStat::Health),
        ("Epic Enchant Scroll (Dexterity)", EnchantStat::Dexterity),
        (
            "Unique Enchant Scroll (Intelligence)",
            EnchantStat::Intelligence,
        ),
        ("Unique Enchant Scroll (Magic)", EnchantStat::Magic),
    ] {
        assert_eq!(EnchantStat::of_scroll_name(name), Some(stat), "{name}");
    }
    for name in ["Common Upgrade Scroll", "Odd (Luck)", "Odd (Strength"] {
        assert_eq!(EnchantStat::of_scroll_name(name), None, "{name}");
    }
}

#[test]
fn an_enchant_scroll_without_a_stat_stops_the_load() {
    let mut named = items();
    named.retain(|def| def.item.item_id != STRENGTH_SCROLL);
    named.push(item(STRENGTH_SCROLL.0, "Common Enchant Scroll", 98, 0));
    let items = ItemTable::new(named, Vec::new());
    assert!(matches!(
        UpgradeTable::new(rows(), &items),
        Err(ContentError::InvalidValue {
            table: "item",
            column: "name",
            ..
        })
    ));
}

#[test]
fn an_accessory_goes_one_grade_up_or_down() {
    let t = Tables::new();
    let first = t.accessory(310_500_107, EARRING_SCROLL).unwrap();
    assert_eq!(
        (first.is_degrade, first.result, first.material),
        (
            false,
            ItemId(310_500_108),
            Some(UpgradeMaterial {
                item: ItemId(370_021_000),
                count: 1
            })
        )
    );
    // "Mystic  Earring" and "MysticEarring" are one item.
    assert_eq!(
        t.accessory(310_500_109, EARRING_SCROLL).map(|u| u.result),
        Ok(ItemId(310_500_110))
    );
    let down = t.accessory(310_500_109, EARRING_DEGRADE).unwrap();
    assert_eq!(
        (down.is_degrade, down.result, down.material),
        (true, ItemId(310_500_108), None)
    );
    // The next number of this one is another earring.
    assert_eq!(
        t.accessory(310_550_104, EARRING_SCROLL),
        Err(NoUpgrade::Result)
    );
}

#[test]
fn the_scrolls_of_an_item_are_those_with_a_fee_and_its_enchants() {
    let t = Tables::new();
    let def = |id: i32| t.items.get(ItemId(id)).unwrap();
    assert_eq!(
        t.table.anvil_scrolls(def(201_004_001)),
        [COMMON_SCROLL, STRENGTH_SCROLL]
    );
    assert_eq!(
        t.table.accessory_scrolls(def(310_500_109)),
        [EARRING_SCROLL, EARRING_DEGRADE]
    );
}

#[test]
fn the_paid_chance_is_found_by_class_and_currency() {
    let t = Tables::new();
    let gold = SpinBoardPriceType::PriceGold;
    let maximum = |class| {
        t.table
            .external_booster(class, gold)
            .map(|b| b.maximum_price)
    };
    assert_eq!(maximum(1), Some(100));
    for class in [33, 34, 35] {
        assert_eq!(maximum(class), Some(300), "{class}");
    }
    for class in [0, 2, 42, 100] {
        assert_eq!(maximum(class), None, "{class}");
    }
    // A row without a price is "Not useable".
    assert_eq!(
        t.table
            .external_booster(1, SpinBoardPriceType::PriceRiseCash),
        None
    );
}

#[test]
fn the_groups_are_those_of_the_client() {
    for (kinds, group) in [
        (vec![210, 220, 230, 240], Some(UpgradeGroup::Armor)),
        (
            vec![11, 22, 60, 71, 89, 110, 140, 181],
            Some(UpgradeGroup::Weapon),
        ),
        (vec![91, 94], Some(UpgradeGroup::Accessory)),
        (vec![150, 157], Some(UpgradeGroup::Tool)),
        (vec![9, 90, 95, 98, 109, 120, 158, 190, 211, 229, 255], None),
    ] {
        for kind in kinds {
            assert_eq!(UpgradeGroup::of_kind(kind), group, "{kind}");
        }
    }
}

/// K412 (3): the +1 form of an item that broke, for the New Year pool: the same ladder at grade 1; a refined item
/// goes down its refined steps, back to its plain form at the first one (the restoration) and on down to +1.
#[test]
fn the_first_grade_of_an_item_is_its_ladder_at_plus_one_also_from_a_refined_step() {
    let mut ladder: Vec<ItemDef> = (1..=7)
        .map(|grade| {
            item(
                205_001_000 + grade,
                &format!("Warrior Elite Chestplate (+{grade})"),
                210,
                3,
            )
        })
        .collect();
    let refined = ["7.1", "7.2", "7.3", "7.4", "8.1"];
    for (number, step) in (1_205_001_001..).zip(refined) {
        ladder.push(item(
            number,
            &format!("Warrior Elite Chestplate (+{step})"),
            210,
            5,
        ));
    }
    // A ladder that starts at +2 has no +1.
    ladder.push(item(201_005_002, "Warrior Leather Boots (+2)", 210, 1));
    ladder.push(item(201_005_003, "Warrior Leather Boots (+3)", 210, 1));
    let t = Tables::of(ladder, rows());
    let first = ItemId(205_001_001);
    assert_eq!(t.table.first_grade(ItemId(205_001_006)), Some(first));
    assert_eq!(t.table.first_grade(ItemId(205_001_007)), Some(first));
    assert_eq!(
        t.table.first_grade(first),
        Some(first),
        "a +1 is its own first grade"
    );
    for refined in [1_205_001_001, 1_205_001_004, 1_205_001_005] {
        assert_eq!(
            t.table.first_grade(ItemId(refined)),
            Some(first),
            "{refined}"
        );
    }
    assert_eq!(t.table.first_grade(ItemId(201_005_003)), None);
    assert_eq!(t.table.first_grade(ItemId(999_999_999)), None);
}

/// The grade of an item is the number in its name; a refined step counts its main grade, a name without one 0.
#[test]
fn the_grade_of_an_item_is_the_number_in_its_name() {
    let t = Tables::new();
    let grade = |id: i32| UpgradeTable::grade(t.items.get(ItemId(id)).unwrap());
    assert_eq!(grade(205_001_007), 7);
    assert_eq!(grade(1_205_001_005), 8);
    assert_eq!(grade(1_205_001_020), 9);
    assert_eq!(grade(310_500_107), 0);
}

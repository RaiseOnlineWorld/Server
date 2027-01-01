//! The upgrade tables on the real items (Phase 4 Task 11b): the rows of the seeds and the import, and
//! the item every operation gives (`docs/data/tables/upgrade_rate.md` §7d, §7e), through the loader the
//! server uses.

use ro_content::upgrade::{ResultCounts, UpgradeCounts};
use ro_content::{AnvilOperation, Content, NoUpgrade, UpgradeGroup};
use ro_protocol::enums::SpinBoardPriceType;
use ro_util::{Gold, ItemId};
use std::collections::BTreeMap;

const REFINEMENT: ItemId = ItemId(379_256_000);
const REFINED_UPGRADE: ItemId = ItemId(379_257_000);
const RESTORATION: ItemId = ItemId(379_261_000);

pub fn check(c: &Content) {
    let table = &c.upgrades;
    assert_eq!(
        table.counts(),
        UpgradeCounts {
            // content 0045 (888) less the six degrades content 1000 drops
            rates: 882,
            costs: 303,
            materials: 40,
            enchants: 54,
            accessories: 41,
            recipes: 65,
            recipe_scrolls: 147,
            boosters: 28,
            results: ResultCounts {
                raised: 18_621,
                accessories: 612,
                refined: 1_884,
                restored: 1_413,
                enchanted: 3_835,
            },
        }
    );

    // Every item with every scroll of its table: what the server offers, and what it refuses.
    let mut done: BTreeMap<String, usize> = BTreeMap::new();
    let mut refused: BTreeMap<String, usize> = BTreeMap::new();
    for def in c.items.iter() {
        let id = def.item.item_id;
        for scroll in table.anvil_scrolls(def) {
            if matches!(
                UpgradeGroup::of_kind(def.item.kind),
                None | Some(UpgradeGroup::Accessory)
            ) {
                assert_eq!(table.anvil(def, scroll), Err(NoUpgrade::Kind));
                continue;
            }
            match table.anvil(def, scroll) {
                Ok(upgrade) => {
                    assert!(c.items.get(upgrade.result).is_some(), "{id:?}");
                    assert_ne!(upgrade.result, id);
                    *done.entry(format!("{:?}", upgrade.operation)).or_default() += 1;
                }
                Err(why) => {
                    let what = match scroll {
                        REFINEMENT => "Refinement",
                        REFINED_UPGRADE => "RefinedGrade",
                        RESTORATION => "Restoration",
                        _ => "Grade or Enchant",
                    };
                    *refused.entry(format!("{what}: {why:?}")).or_default() += 1;
                }
            }
        }
        for scroll in table.accessory_scrolls(def) {
            match table.accessory(def, scroll) {
                Ok(upgrade) => {
                    let step = if upgrade.is_degrade { -1 } else { 1 };
                    assert_eq!(upgrade.result, ItemId(id.0 + step));
                    let has_grade = def.item.name.contains("(+");
                    let what = match (upgrade.is_degrade, has_grade) {
                        (true, _) => "Down",
                        (false, false) => "Up from +0",
                        (false, true) => "Up",
                    };
                    *done.entry(what.to_owned()).or_default() += 1;
                }
                Err(why) => {
                    *refused.entry(format!("Accessory: {why:?}")).or_default() += 1;
                }
            }
        }
    }
    let count = |of: &BTreeMap<String, usize>, what: &str| of.get(what).copied().unwrap_or(0);
    // upgrade_rate.md §7d and §7e.
    assert_eq!(count(&done, "Refinement"), 1_884);
    assert_eq!(count(&refused, "Refinement: Result"), 36);
    assert_eq!(count(&done, "Restoration"), 1_413);
    assert_eq!(count(&refused, "Restoration: Result"), 12);
    assert_eq!(count(&done, "RefinedGrade"), 9_500);
    assert_eq!((count(&done, "Up"), count(&done, "Down")), (482, 222));
    // An accessory degrade only for Epic and Unique at +4 and +5 (F 21292, content 1000): the 260 Rare, +2
    // and +3 accessories that could go down have no chance stored and are refused.
    assert_eq!(count(&refused, "Accessory: Rate"), 260, "{refused:?}");
    // An accessory without a number in its name is grade 0 (jewelry_upgrade.md).
    assert_eq!(count(&done, "Up from +0"), 130);
    assert_eq!(count(&refused, "Accessory: Result"), 0, "{refused:?}");
    assert_eq!(count(&done, "Enchant"), 2_575, "{done:?} {refused:?}");
    assert!(count(&done, "Grade") > 8_973, "{done:?}");

    // One of each, by hand.
    let def = |id: i32| c.items.get(ItemId(id)).unwrap();
    let plain = table.anvil(def(201_004_001), ItemId(379_221_000)).unwrap();
    assert_eq!(
        (plain.operation, plain.gold, plain.result, plain.rate.base),
        (
            AnvilOperation::Grade,
            Gold(800),
            ItemId(201_004_002),
            10_000
        )
    );
    let strong = table.anvil(def(201_004_001), ItemId(379_222_000)).unwrap();
    assert_eq!(strong.result, ItemId(201_004_011));
    let refined = table.anvil(def(205_001_017), REFINEMENT).unwrap();
    assert_eq!(refined.result, ItemId(1_205_101_001));

    // Every recipe names items the server can make.
    for (item, next, fail) in [
        (620_012_006, 620_012_007, 620_012_005),
        (620_011_012, 620_011_013, 620_011_010),
    ] {
        let recipe = table.recipe(ItemId(item)).unwrap();
        assert_eq!((recipe.success.0, recipe.fail.0), (next, fail));
    }

    // The paid chance: gold, experience and battle points, never the cash currency.
    let offered = |class, price| {
        table
            .external_booster(class, price)
            .map(|b| (b.maximum_price, b.maximum_bonus))
    };
    assert_eq!(
        offered(1, SpinBoardPriceType::PriceGold),
        Some((100_000_000, 10.0))
    );
    assert_eq!(
        offered(34, SpinBoardPriceType::PriceBattlePoint),
        Some((75_000, 8.0))
    );
    assert_eq!(offered(1, SpinBoardPriceType::PriceRiseCash), None);
}

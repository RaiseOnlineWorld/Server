//! The 48 foods and scrolls of the professions (Phase 5, after Task 15b) on the imported magic rows of the
//! build: each is the magic of its item, adds the percent of its column (the three `Gathering Speed Scroll`s
//! that of their texts, K269 (1)), and is used (K222).

use ro_content::MagicEffect;
use ro_game::buff::profession::{adds_nothing, is_profession_kind};
use ro_game::buff::{BuffType, Unbuffed, amounts, columns, has_effect};
use ro_game::magic::cast::uses_an_item_for_nothing;

use super::*;

/// Magic, its item, `BuffType`, the percent read by hand from the rows of `dump_ram_MAGIC_TYPE4.jsonl`
/// (`ExpPct`, `AttackSpeed` or `HitRate` less 100; the three scrolls: their texts).
const FOODS: [(i32, i32, i32, i32); 48] = [
    // Delicious Scallop and fish sauce.
    (30_029_192, 650_014_118, 194, 100),
    // Delicious Sauteed mussels.
    (30_029_193, 650_014_117, 195, 100),
    // Scallop and Fish Sauce.
    (30_029_197, 650_014_116, 194, 50),
    // Sauteed Mussels.
    (30_029_198, 650_014_115, 195, 50),
    // Stuffed Eggplant.
    (30_029_200, 650_014_113, 209, 15),
    // Gathering Speed Scroll (%100).
    (30_029_206, 650_012_810, 206, 100),
    // Gathering Speed Scroll (%200).
    (30_029_207, 650_012_820, 206, 200),
    // Gathering Speed Scroll (%400).
    (30_029_208, 650_012_830, 206, 400),
    // Delicious Egg Stuffed Peppers.
    (30_029_209, 650_012_660, 209, 10),
    // Mystic Leviathan.
    (30_029_210, 650_004_400, 196, 50),
    // Carrot Soup.
    (30_029_248, 650_006_060, 183, 20),
    // Tomato Soup.
    (30_029_249, 650_006_050, 189, 20),
    // Omelette.
    (30_029_252, 650_006_020, 186, 20),
    // Swordfish.
    (30_029_253, 650_004_290, 196, 50),
    // Blue Marlin.
    (30_029_254, 650_004_280, 195, 50),
    // Puffer.
    (30_029_255, 650_004_270, 194, 50),
    // Small Crafting Speed Potion.
    (30_029_273, 650_012_703, 225, 5),
    // Crafting Speed Potion.
    (30_029_274, 650_012_704, 225, 10),
    // Filet Mignon.
    (30_029_280, 650_012_620, 188, 15),
    // Cream of Asparagus Soup.
    (30_029_281, 650_012_630, 191, 15),
    // Zucchini with Sauce.
    (30_029_285, 650_012_570, 206, 30),
    // Egg Stuffed Peppers.
    (30_029_286, 650_012_610, 209, 10),
    // Bacon Wrapped Asparagus.
    (30_029_287, 650_012_590, 185, 15),
    // Roast Chicken.
    (30_029_299, 650_006_190, 200, 15),
    // Asparagus with Tomatoes.
    (30_029_301, 650_006_170, 206, 20),
    // Fish Soup.
    (30_029_304, 650_006_140, 182, 15),
    // Sweet Corn Soup.
    (30_029_305, 650_006_130, 197, 15),
    // Cream of Mushroom Soup.
    (30_029_306, 650_006_120, 203, 15),
    // Potatoes with Mushroom.
    (30_029_307, 650_006_110, 206, 20),
    // Salmon Steak.
    (30_029_308, 650_006_100, 192, 20),
    // Baked Bonito.
    (30_029_309, 650_006_090, 198, 20),
    // Grilled Perch.
    (30_029_310, 650_006_080, 204, 20),
    // Asparagus with Poached Egg.
    (30_029_311, 650_006_070, 201, 20),
    // Delicious Corn Soup.
    (30_030_848, 650_006_460, 197, 25),
    // Delicious Salmon Steak.
    (30_030_849, 650_006_450, 192, 40),
    // Delicious Baked Bonito.
    (30_030_850, 650_006_440, 198, 40),
    // Delicious Grilled Perch.
    (30_030_851, 650_006_430, 204, 40),
    // Delicious Carrot Soup.
    (30_030_852, 650_006_420, 183, 40),
    // Delicious Tomato Soup.
    (30_030_853, 650_006_410, 189, 40),
    // Delicious Omelette.
    (30_030_854, 650_006_400, 186, 40),
    // Delicious Potatoes with Mushroom.
    (30_030_904, 650_006_540, 206, 20),
    // Delicious Filet Mignon.
    (30_030_905, 650_006_530, 188, 25),
    // Delicious Asparagus Soup.
    (30_030_906, 650_006_520, 191, 25),
    // Delicious Fish Soup.
    (30_030_907, 650_006_510, 182, 25),
    // Delicious Roast Chicken.
    (30_030_908, 650_006_500, 200, 25),
    // Delicious Wrapped Asparagus.
    (30_030_909, 650_006_490, 185, 25),
    // Delicious Mushroom Soup.
    (30_030_910, 650_006_480, 203, 25),
    // Delicious Poached Egg.
    (30_030_911, 650_006_470, 201, 40),
];

// covers-skill: buff-182 buff-183 buff-185 buff-186 buff-188 buff-189 buff-191 buff-192 buff-194 buff-195
// covers-skill: buff-196 buff-197 buff-198 buff-200 buff-201 buff-203 buff-204 buff-206 buff-209 buff-225
#[tokio::test]
async fn every_profession_food_adds_its_columns_percent_and_is_used() {
    let db = imported().await;
    let content = load_content(db.pool()).await.unwrap();
    let mut seen = BTreeSet::new();
    for def in content.magic.defs() {
        let rows = [&def.first, &def.second].into_iter().flatten();
        for row in rows {
            let MagicEffect::Buff(row) = row else {
                continue;
            };
            let kind = BuffType(row.buff_type);
            if !is_profession_kind(kind) {
                continue;
            }
            let magic = def.base.magic_id.0;
            let &(_, item, expected_kind, percent) = FOODS
                .iter()
                .find(|(food, ..)| *food == magic)
                .unwrap_or_else(|| panic!("{magic}: a profession's row not in the list"));
            assert_eq!(def.base.required_item, Some(ItemId(item)), "{magic}");
            assert_eq!(row.buff_type, expected_kind, "{magic}");
            assert!(has_effect(kind), "{magic}");
            let set = columns(kind).unwrap();
            let applied = amounts(set, row, Unbuffed { max_health: 0 });
            assert_eq!(applied.profession_percent, percent, "{magic}");
            assert!(!adds_nothing(row), "{magic}");
            assert!(!uses_an_item_for_nothing(def), "{magic}");
            seen.insert(magic);
        }
    }
    let listed: BTreeSet<i32> = FOODS.iter().map(|(magic, ..)| *magic).collect();
    assert_eq!(
        seen, listed,
        "every listed row is in the build, and only those"
    );
}

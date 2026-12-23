//! The professions and the fishing areas of the real snapshot (Phase 4 Task 32) through the loader the
//! server uses: every row arrives, and what the client names by asset is found.

use std::collections::BTreeSet;

use ro_content::CountKey;
use ro_content::profession::{CraftingRecipe, REWARD_RATE_SUM, RewardList};
use ro_protocol::enums::ItemFlag;
use ro_util::ItemId;

use super::content;

/// K65 27-A: what a client on each server number sees in its crafting window, and nothing else, is
/// offered (`docs/data/tables/crafting_recipe_list.md` section 1c).
#[tokio::test]
async fn each_server_number_offers_the_recipes_its_clients_see() {
    let (_db, c) = content().await;
    let offered = |server: i64| -> BTreeSet<&str> {
        c.professions
            .recipes()
            .map(|r| r.asset.as_str())
            .filter(|asset| c.professions.offered(asset, server).is_some())
            .collect()
    };
    let sizes: Vec<usize> = (0..=8).map(|server| offered(server).len()).collect();
    // The list of the number (one recipe of each is switched off) and the 903 non-career recipes, 43
    // of them switched off; no list for a number above 7.
    let other = 903 - 43;
    assert_eq!(
        sizes,
        [
            other + 458,
            other + 521,
            other + 457,
            other + 441,
            other + 521,
            other + 521,
            other + 521,
            other + 521,
            other
        ]
    );
    assert_ne!(offered(1), offered(4), "AArvad and Galantis differ");
    assert_eq!(offered(4), offered(7));
    assert_eq!(
        c.mechanics.count(CountKey::CraftingRecipeListServer),
        1,
        "the number of the one game server (game.game_server)"
    );
}

/// Whether one reward of `list` is always drawn.
fn draws(list: &RewardList) -> bool {
    list.gives_all || list.drawn(REWARD_RATE_SUM - 1).is_some()
}

#[tokio::test]
async fn every_recipe_rule_and_fishing_area_is_loaded() {
    let (db, c) = content().await;
    let professions = &c.professions;

    let recipes: Vec<_> = professions.recipes().collect();
    assert_eq!(recipes.len(), 1485);
    for recipe in &recipes {
        // The client names a recipe by its package and object.
        assert!(recipe.asset.starts_with("/Game/"), "{}", recipe.asset);
        assert!(professions.recipe(&recipe.asset).is_some());
        for input in &recipe.inputs {
            assert!(input.amount > 0, "{}", recipe.asset);
            assert!(c.items.get(input.item).is_some(), "{}", recipe.asset);
        }
        if let Some(levels) = &recipe.profession_asset {
            assert!(professions.levels(levels).is_some(), "{}", recipe.asset);
        }
    }
    assert_eq!(recipes.iter().filter(|r| r.inputs.is_empty()).count(), 1);
    let rewards = || {
        recipes
            .iter()
            .flat_map(|r| r.rewards.rewards.iter().chain(&r.extra_rewards.rewards))
    };
    assert_eq!(rewards().count(), 4697);
    assert_eq!(rewards().filter(|r| r.item.is_none()).count(), 33);
    let flagged = |flag| rewards().filter(|r| r.flag == flag).count();
    assert_eq!(flagged(ItemFlag::ItemFlagNotSelling), 59);
    assert_eq!(flagged(ItemFlag::ItemFlagNone), 4697 - 59);
    // Rates that add up to 20000: the official body answers 7.
    let broken = |r: &&&CraftingRecipe| !r.rewards.rewards.is_empty() && !draws(&r.rewards);
    assert_eq!(recipes.iter().filter(broken).count(), 5);
    // "RareStandstone" has neither inputs nor rewards.
    let empty = |r: &&&CraftingRecipe| r.rewards.rewards.is_empty();
    assert_eq!(recipes.iter().filter(empty).count(), 1);
    // Every reward can be given: a real item in a number of pieces its slot holds.
    let given_pieces = rewards()
        .filter_map(|reward| Some((reward, c.items.get(reward.item?)?)))
        .map(|(reward, def)| {
            let item = def.item.item_id;
            assert!(!def.is_pseudo() && c.items.is_reachable(item), "{item:?}");
            let pieces = reward.pieces(def);
            let most = def.stack_limit().unwrap_or(1);
            assert!((1..=most).contains(&pieces), "{item:?}: {pieces} pieces");
            (item, reward.amount, pieces)
        })
        .filter(|(_, amount, pieces)| amount != pieces)
        .collect::<Vec<_>>();
    // The two material bags name their hours twice.
    assert_eq!(
        given_pieces,
        [(ItemId(700_013_001), 720, 1), (ItemId(700_012_001), 720, 1)]
    );
    // The answer names each reward with its client row.
    let given: BTreeSet<_> = rewards().filter_map(|r| r.item).collect();
    assert!(given.len() > 1_000, "vacuum guard: {}", given.len());
    let unnamed: Vec<_> = given
        .iter()
        .filter(|item| professions.reward_item(**item).is_none())
        .collect();
    assert!(unnamed.is_empty(), "{unnamed:?}");

    let rules: Vec<_> = professions.dismantle_rules().collect();
    assert_eq!(rules.len(), 9);
    assert!(rules.iter().all(|rule| draws(&rule.rewards)));

    let mut areas = 0;
    for (level, area) in c.fishing.areas() {
        let name = &area.actor_name;
        assert!(c.fishing.area(level, name).is_some(), "{level} {name}");
        assert!(!area.line.is_empty(), "{level} {name}");
        assert!(!area.rods.is_empty(), "{level} {name}");
        for rod in &area.rods {
            let rod = c.fishing.rod(rod).unwrap();
            assert!(
                area.catchable(rod.level).next().is_some(),
                "{level} {name} {}",
                rod.asset
            );
            assert!(c.items.get(rod.item).is_some(), "{}", rod.asset);
        }
        let fish = area.fish.iter().flatten();
        for (asset, _) in fish {
            let fish = c.fishing.fish(asset).unwrap();
            assert!(c.items.get(fish.item).is_some(), "{asset}");
        }
        assert!(area.fish.iter().any(|tier| !tier.is_empty()), "{name}");
        areas += 1;
    }
    let stored = sqlx::query_scalar::<_, i64>("SELECT count(*) FROM content.map_fishing_area");
    let stored = stored.fetch_one(db.pool()).await.unwrap();
    assert!(areas > 0, "vacuum guard");
    assert_eq!(areas, stored);
}

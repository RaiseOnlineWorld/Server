//! The professions and the fishing areas of the real snapshot (Phase 4 Task 32) through the loader the
//! server uses: every row arrives, and what the client names by asset is found.

use std::collections::BTreeSet;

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
    // The list of the number (one recipe of each is switched off) and the 903 non-career recipes, 37
    // of them switched off in build 2026-12-23 (bIsActive false in 38 recipe assets; 12-04: 43 of 44);
    // no list for a number above 7.
    let other = 903 - 37;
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
    // Rates that add up to 20000 (the official body answers 7): Bloodstone, FuryofGoliath, LunasTear, Manastone and
    // Soulstone in 12-04; build 2026-12-23 gives them bGiveAllReward, so none draws.
    let broken = |r: &&&CraftingRecipe| !r.rewards.rewards.is_empty() && !draws(&r.rewards);
    assert_eq!(recipes.iter().filter(broken).count(), 0);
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

/// Phase 5 Task 15b: every placed node arrives with its tools and its drop lists, and what a node needs is
/// there: a level list, a stance of a gathering player, items that can be given.
#[tokio::test]
async fn every_gathering_node_is_loaded_and_can_be_worked() {
    let (_db, c) = content().await;
    let gathering = &c.gathering;
    assert_eq!(gathering.tools().count(), 979);
    // the 4,519 placed nodes of build 2026-12-23 (12-04: 3,387), their 22,775 tool entries and 130,831 drops,
    // plus the official overlay (`ro_content::gathering::official`): two Legendary entries (8,972 in all) at
    // each of the 4,486 nodes that list a tool, each with the drops of its best entry (62,576), and the Ancient
    // pools of 100 in place of the 13 Ancient nodes' lists (828 more).
    let nodes: Vec<_> = gathering.all_nodes().collect();
    assert_eq!(nodes.len(), 4_519);
    let entries = || nodes.iter().flat_map(|(_, node)| &node.tools);
    assert_eq!(entries().count(), 22_775 + 8_972);
    assert_eq!(
        entries().map(|entry| entry.drops.len()).sum::<usize>(),
        130_831 + 62_576 + 828
    );
    // Level 1 trees and one boss tree take the bare hands (262 entries in build 2026-12-23, 172 in 12-04).
    assert_eq!(entries().filter(|entry| entry.tool.is_none()).count(), 262);
    // Trees and ore of level 50 list no tool: nobody can gather them (`InvalidDropData`); no source gives their
    // drops, so the overlay adds no Legendary entry there.
    assert_eq!(nodes.iter().filter(|(_, n)| n.tools.is_empty()).count(), 33);
    for (level, node) in &nodes {
        let name = &node.actor_name;
        assert!(
            c.professions.levels_of(node.kind).is_some(),
            "{level} {name}"
        );
        assert!((3..=10).contains(&u8::from(node.stance)), "{level} {name}");
        assert!(node.turns > 0 && node.maximum_players > 0, "{level} {name}");
        assert!(node.respawn_s > 0.0, "{level} {name}");
        for entry in &node.tools {
            assert!(entry.turn_s >= 2.0, "{level} {name}");
            for item in entry.drops.iter().filter_map(|drop| drop.item) {
                let def = c.items.get(item).unwrap();
                assert!(def.is_stack() && !def.is_pseudo(), "{item:?}");
                assert!(c.items.is_reachable(item), "{item:?}");
            }
            // A listed tool finds its own entry.
            if let Some(tool) = entry.tool {
                let tool = gathering.tool(tool).unwrap();
                assert_eq!(tool.kind, node.kind, "{level} {name}");
                assert_eq!(gathering.entry(node, tool), Some(entry), "{level} {name}");
            }
        }
    }
    // Every node has a point of its kind to stand at, but for Arden Valley, whose nodes stay in place.
    let homeless: BTreeSet<&str> = nodes
        .iter()
        .filter(|(level, node)| {
            let points = gathering.points(level);
            !points.iter().any(|p| p.spawn_type == node.spawn_type)
        })
        .map(|(level, _)| *level)
        .collect();
    assert_eq!(
        homeless.into_iter().collect::<Vec<_>>(),
        ["/Game/Maps/ArdenValley/L_65LVLMap"]
    );
    // the ObjetRandomPoint_C of L_Dorion in build 2026-12-23 (12-04: 384)
    assert_eq!(gathering.points("/Game/Maps/Dorion/L_Dorion").len(), 414);
    // The items the open quests need come from nodes that list nothing else.
    for item in [
        616_100_000,
        616_500_000,
        616_900_000,
        650_005_020,
        650_005_030,
    ] {
        let single = entries().any(|entry| {
            !entry.drops.is_empty() && entry.drops.iter().all(|d| d.item == Some(ItemId(item)))
        });
        assert!(single, "{item}");
    }
}

/// K288: where the recordings measured a node class's respawn (`content.gathering_respawn_measured`), its median
/// is the respawn of every node of the class; a class without a sample (a lower bound only) keeps the level's
/// `SpawnTime` of each node.
#[tokio::test]
async fn a_measured_respawn_wins_over_the_level_spawn_time() {
    let (db, before) = content().await;
    let times = |c: &ro_content::Content, class: &str| -> BTreeSet<u32> {
        c.gathering
            .all_nodes()
            .filter(|(_, n)| n.class == class)
            .map(|(_, n)| n.respawn_s.to_bits())
            .collect()
    };
    let (measured, bounded) = ("CopperMine1_C", "Skin_Zebra_C");
    let measured_before = times(&before, measured);
    assert!(!measured_before.is_empty(), "vacuum guard");
    assert!(
        !measured_before.contains(&123.5_f32.to_bits()),
        "vacuum guard"
    );
    let level = times(&before, bounded);
    assert!(!level.is_empty(), "vacuum guard");
    sqlx::query(
        "INSERT INTO content.gathering_respawn_measured VALUES \
         ('CopperMine1_C', 3, 100.0, 123.5, 150.0, NULL, DATE '2026-12-22', 'observed', 'a test'), \
         ('Skin_Zebra_C', 0, NULL, NULL, NULL, 999.0, DATE '2026-12-22', 'guessed', 'a test') \
         ON CONFLICT (node_class) DO UPDATE SET samples = excluded.samples, \
         minimum_seconds = excluded.minimum_seconds, median_seconds = excluded.median_seconds, \
         maximum_seconds = excluded.maximum_seconds, lower_bound_seconds = excluded.lower_bound_seconds",
    )
    .execute(db.pool())
    .await
    .unwrap();
    let after = ro_content::load_content(db.pool()).await.unwrap();
    assert_eq!(
        times(&after, measured),
        BTreeSet::from([123.5_f32.to_bits()])
    );
    assert_eq!(times(&after, bounded), level, "a lower bound is not used");
}

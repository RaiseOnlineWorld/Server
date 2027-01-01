//! The official gathering values the client's level data does not carry (Phase 11 forum work package 4,
//! `docs/research/guide/forum-2026-12-29.md` Part 4), laid over the imported rows by the loader ([`apply`])
//! before the table is built. Values the forum states and the user did not overturn are applied with their
//! source (K411, last sentence).
//!
//! | What | Source | Rule |
//! |---|---|---|
//! | the Legendary tools' turn | forum F 30893 (2026-07-14, edited 2026-07-16, staff table) | every node that lists a tool gets an entry for each Legendary tool family of its profession ([`LEGENDARY_TOOL_LEVEL`]): the official time of its material level ([`legendary_turn_s`]), the experience and the drops of its best listed entry; never slower than that entry (ours, for the few nodes whose own times are below the table) |
//! | the Ancient nodes' experience | forum F 30986 (2026-10-01, staff), K411 (16) | [`ANCIENT_EXPERIENCE`] on every entry, in place of the level data's 500 |
//! | the Ancient nodes' pools | forum F 30986 | the seven official pools ([`ANCIENT_POOLS`]): each item stands in the list as often as its rate out of 100, so one turn draws it with that chance (K239 (4)) |
//!
//! A Mythic tool (`ItemLevel` 50) still takes the best entry not above it ([`super::GatheringTable::entry`],
//! `guessed`), which is now the Legendary one. The 33 Death Valley nodes without any listed tool
//! (`BP_Lvl50Craft_GoldenRainTree_C`, `BP_Lvl50Craft_DreamTree_C`, `Mythril_C`) stay closed: the official
//! table gives their Legendary time, but no source gives their drops or experience
//! (`.superpowers/sdd/notes/p11-fw4.md`, recording steps).

use std::collections::BTreeMap;

use ro_protocol::enums::{CraftSytemType, ItemFlag};
use ro_util::ItemId;

use super::{FAMILY, GatheringNode, GatheringRows, NodeDrop, NodeTool, tool_family};

/// `ItemLevel` of the Legendary tools (`GATHERING_TOOLS`: `ItemQuality` 36, `LegendaryArmorWeapon`; the
/// Legendary fishing rod has the same level, F 31235).
pub const LEGENDARY_TOOL_LEVEL: i32 = 40;

/// The Legendary tool's turn, seconds, by material level 1 ..= 5 (`ObjectLevel`), per gathering profession
/// (F 30893). Level 5 is gathered with a Legendary tool only in the official table.
const LEGENDARY_TURN_S: [(CraftSytemType, [f64; 5]); 7] = [
    (CraftSytemType::WoodCutter, [7.0, 8.0, 9.0, 10.0, 15.0]),
    (CraftSytemType::MineCraft, [10.0, 12.0, 14.0, 15.0, 21.0]),
    (CraftSytemType::Harvesting, [6.0, 6.0, 6.0, 7.0, 10.0]),
    // The profession of the hammers (kind 152): quarrying.
    (CraftSytemType::FarmCraft, [10.0, 12.0, 12.0, 15.0, 21.0]),
    (CraftSytemType::Herbalism, [4.0, 5.0, 6.0, 7.0, 10.0]),
    (CraftSytemType::Skinning, [7.0, 8.0, 8.0, 10.0, 15.0]),
    (CraftSytemType::Archaeology, [7.0, 8.0, 8.0, 10.0, 12.0]),
];

/// The experience of one turn at an Ancient node (F 30986; K411 (16) chose it over the client's 500).
pub const ANCIENT_EXPERIENCE: i64 = 1_000;

/// The sum the rates of an Ancient pool are shares of: percent.
pub const ANCIENT_RATE_SUM: u32 = 100;

/// The official pool of one Ancient node (F 30986): its Blueprint class and each item with its rate out of
/// [`ANCIENT_RATE_SUM`]. The items are named in the forum by their material; the numbers are the client's
/// rows of those names (`ITEMEXT`, build 2026-12-23): "Holy Tree" is Holywood, "Goldenrain" GoldenRain Wood,
/// the scraps the `Scrap …` rows of kind 95.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AncientPool {
    /// The node's Blueprint class (`map_gathering_node.node_class`).
    pub class: &'static str,
    /// Item and rate.
    pub items: &'static [(ItemId, u32)],
}

/// The seven Ancient nodes of Death Valley, one per gathering profession (F 30986; their level rows ask for
/// grand master level 3).
pub const ANCIENT_POOLS: [AncientPool; 7] = [
    AncientPool {
        // Ancient Tree.
        class: "Agac_BOSS_C",
        items: &[
            (ItemId(650_001_030), 25), // Aspen Wood
            (ItemId(650_001_040), 25), // Birch Wood
            (ItemId(650_013_014), 20), // GoldenRain Wood
            (ItemId(650_001_050), 12), // Holywood
            (ItemId(650_001_060), 8),  // Firefly Wood
            (ItemId(650_001_070), 6),  // Soulsage
            (ItemId(650_013_010), 4),  // Dreamwood
        ],
    },
    AncientPool {
        // Ancient Excavation Site.
        class: "Excavation_Site_BOSS_C",
        items: &[
            (ItemId(650_012_310), 15), // Rare Amber
            (ItemId(650_012_340), 15), // Rare Emerald
            (ItemId(650_012_320), 15), // Rare Ruby
            (ItemId(650_012_330), 15), // Rare Amethyst
            (ItemId(650_012_290), 15), // Rare Sapphire
            (ItemId(650_012_280), 15), // Rare Topaz
            (ItemId(650_012_350), 10), // Rare Obsidian
        ],
    },
    AncientPool {
        // Ancient Stone.
        class: "Stone_BOSS_C",
        items: &[
            (ItemId(650_003_060), 25), // Stoneblock
            (ItemId(650_011_030), 25), // Marble (the row the level's own list uses)
            (ItemId(650_011_020), 20), // Granite (the same)
            (ItemId(650_013_021), 10), // Onyx
            (ItemId(650_007_220), 5),  // Sphere of Fire
            (ItemId(650_007_230), 5),  // Sphere of Water
            (ItemId(650_007_240), 5),  // Sphere of Air
            (ItemId(650_007_250), 5),  // Poison Essence
        ],
    },
    AncientPool {
        // Ancient Mine.
        class: "Mine_BOSS_C",
        items: &[
            (ItemId(650_002_030), 25), // Titanium Ore
            (ItemId(650_002_040), 25), // Gold Ore
            (ItemId(650_013_018), 20), // Mythril Ore
            (ItemId(650_002_060), 12), // Silver Dust
            (ItemId(650_002_050), 8),  // Gold Dust
            (ItemId(650_013_017), 5),  // Mythril Dust
            (ItemId(910_256_000), 5),  // Scrap Metal
        ],
    },
    AncientPool {
        // Ancient Beast.
        class: "Skin_BOSS_C",
        items: &[
            (ItemId(650_008_040), 25), // Tiger Hide
            (ItemId(650_008_080), 10), // Leopard Hide
            (ItemId(650_008_050), 20), // Bear Hide
            (ItemId(650_008_090), 5),  // Elephant Hide
            (ItemId(650_013_025), 15), // Rhino Hide
            (ItemId(650_013_015), 5),  // Mammoth Hide
            (ItemId(910_254_000), 10), // Scrap Fabric
            (ItemId(910_255_000), 10), // Scrap Leather
        ],
    },
    AncientPool {
        // Ancient Basket.
        class: "Toplama_BOSS_C",
        items: &[
            (ItemId(650_005_030), 18), // Tomato
            (ItemId(650_005_050), 12), // Onion
            (ItemId(650_005_080), 7),  // Lemon
            (ItemId(650_014_108), 3),  // Lime
            (ItemId(650_005_090), 10), // Garlic
            (ItemId(650_005_110), 10), // Pepper
            (ItemId(650_014_100), 10), // Avocado
            (ItemId(650_014_102), 10), // Lettuce
            (ItemId(650_014_101), 10), // Eggplant
            (ItemId(650_006_280), 10), // Egg
        ],
    },
    AncientPool {
        // Ancient Bush.
        class: "Herbalism_BOSS_C",
        items: &[
            (ItemId(650_011_050), 20), // Cranberry
            (ItemId(650_011_120), 20), // Sage
            (ItemId(650_011_130), 15), // Valerian
            (ItemId(650_011_140), 15), // Vervain
            (ItemId(650_014_105), 10), // Rosemary
            (ItemId(650_014_107), 10), // Thyme (the material, not the quest herb 616900000)
            (ItemId(650_014_104), 10), // Parsley
        ],
    },
];

/// The Legendary tool's official turn for a node of `kind` and material level `level`; `None` for a
/// profession or a level the table has no column for (fishing, a level outside 1 ..= 5).
pub fn legendary_turn_s(kind: CraftSytemType, level: i32) -> Option<f64> {
    let index = usize::try_from(level.checked_sub(1)?).ok()?;
    LEGENDARY_TURN_S
        .iter()
        .find(|(of, _)| *of == kind)
        .and_then(|(_, times)| times.get(index).copied())
}

/// The official pool of a node of the Blueprint class `class`; `None` for a node that is no Ancient one.
pub fn ancient_pool(class: &str) -> Option<&'static AncientPool> {
    ANCIENT_POOLS.iter().find(|pool| pool.class == class)
}

/// A node's drop list of `pool`: each item as often as its rate.
fn pool_drops(pool: &AncientPool) -> Vec<NodeDrop> {
    pool.items
        .iter()
        .flat_map(|(item, rate)| {
            std::iter::repeat_n(
                NodeDrop {
                    item: Some(*item),
                    flag: ItemFlag::ItemFlagNone,
                },
                usize::try_from(*rate).unwrap_or(0),
            )
        })
        .collect()
}

/// Lays the official values over the imported `rows` (see the module's table).
pub fn apply(rows: &mut GatheringRows) {
    let levels: BTreeMap<ItemId, i32> = rows
        .tools
        .iter()
        .map(|tool| (tool.item, tool.level))
        .collect();
    // The Legendary families of each profession, by the item of their step +0.
    let mut legendary: Vec<(CraftSytemType, ItemId)> = rows
        .tools
        .iter()
        .filter(|tool| tool.level == LEGENDARY_TOOL_LEVEL)
        .filter_map(|tool| {
            let first = tool_family(tool.item).checked_mul(FAMILY)?;
            Some((tool.kind, ItemId(first)))
        })
        .collect();
    legendary.sort_by_key(|(kind, item)| (u8::from(*kind), item.0));
    legendary.dedup();
    for (_, node) in &mut rows.nodes {
        if let Some(pool) = ancient_pool(&node.class) {
            for entry in &mut node.tools {
                entry.experience = ANCIENT_EXPERIENCE;
                entry.drops = pool_drops(pool);
            }
        }
        add_legendary(node, &legendary, &levels);
    }
}

/// The Legendary entries of `node`, one per family of its profession it does not list yet.
fn add_legendary(
    node: &mut GatheringNode,
    legendary: &[(CraftSytemType, ItemId)],
    levels: &BTreeMap<ItemId, i32>,
) {
    let Some(official) = legendary_turn_s(node.kind, node.level) else {
        return;
    };
    // The best listed tool: the highest level, then the quickest.
    let best = node
        .tools
        .iter()
        .filter_map(|entry| Some((entry, *levels.get(&entry.tool?)?)))
        .max_by(|(a, a_level), (b, b_level)| {
            a_level
                .cmp(b_level)
                .then_with(|| b.turn_s.total_cmp(&a.turn_s))
        })
        .map(|(entry, _)| entry.clone());
    let Some(best) = best else {
        return;
    };
    for (kind, item) in legendary {
        let is_listed = node
            .tools
            .iter()
            .any(|entry| entry.tool.map(tool_family) == Some(tool_family(*item)));
        if *kind != node.kind || is_listed {
            continue;
        }
        node.tools.push(NodeTool {
            tool: Some(*item),
            experience: best.experience,
            turn_s: official.min(best.turn_s),
            drops: best.drops.clone(),
        });
    }
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::super::{GatheringTable, GatheringTool};
    use super::*;

    const MINE: CraftSytemType = CraftSytemType::MineCraft;
    const ORE: ItemId = ItemId(650_002_010);
    /// A Unique pickaxe (`ItemLevel` 30).
    const UNIQUE_PICK: i32 = 191_394_000;
    /// The two Legendary pickaxe families (`ItemLevel` 40), at +3 and +0.
    const LEGENDARY_PICK: i32 = 191_398_003;
    const LEGENDARY_PICK_TWO: i32 = 191_399_000;
    /// A Mythic pickaxe (`ItemLevel` 50).
    const MYTHIC_PICK: i32 = 191_400_000;

    fn tool(item: i32, kind: CraftSytemType, level: i32) -> GatheringTool {
        GatheringTool {
            item: ItemId(item),
            kind,
            level,
            player_levels: (1, 100),
            profession_levels: (1, 60),
            speed_percent: 0,
            experience_percent: 0,
        }
    }

    fn entry(item: i32, turn_s: f64) -> NodeTool {
        NodeTool {
            tool: Some(ItemId(item)),
            experience: 60,
            turn_s,
            drops: vec![
                NodeDrop {
                    item: Some(ORE),
                    flag: ItemFlag::ItemFlagNone,
                };
                2
            ],
        }
    }

    fn mine(name: &str, level: i32, tools: Vec<NodeTool>) -> GatheringNode {
        GatheringNode {
            level,
            tools,
            ..GatheringNode::bare(name, MINE, Vec3::ZERO)
        }
    }

    /// The table of `nodes` after [`apply`], with the pickaxes and a Legendary axe (another profession).
    fn applied(nodes: Vec<GatheringNode>) -> GatheringTable {
        let mut rows = GatheringRows {
            tools: vec![
                tool(UNIQUE_PICK, MINE, 30),
                tool(LEGENDARY_PICK, MINE, LEGENDARY_TOOL_LEVEL),
                tool(LEGENDARY_PICK_TWO, MINE, LEGENDARY_TOOL_LEVEL),
                tool(MYTHIC_PICK, MINE, 50),
                tool(
                    191_358_000,
                    CraftSytemType::WoodCutter,
                    LEGENDARY_TOOL_LEVEL,
                ),
            ],
            nodes: nodes
                .into_iter()
                .map(|node| ("/Game/Test".to_owned(), node))
                .collect(),
            ..GatheringRows::default()
        };
        apply(&mut rows);
        GatheringTable::new(rows)
    }

    fn turn(table: &GatheringTable, node: &str, item: i32) -> Option<f64> {
        let node = table.node("/Game/Test", node)?;
        let worn = table.tool(ItemId(item))?;
        table.entry(node, worn).map(|entry| entry.turn_s)
    }

    /// F 30893: a Legendary pickaxe turns a level-1 ore in 10 s and a level-4 one in 15 s, where the Unique
    /// takes 12 s and 18 s; each Legendary family has its own entry, with the Unique entry's experience and
    /// drops.
    #[test]
    fn a_legendary_tool_takes_the_official_time_of_the_material_level() {
        let table = applied(vec![
            mine("Low_C_1", 1, vec![entry(UNIQUE_PICK, 12.0)]),
            mine("High_C_1", 4, vec![entry(UNIQUE_PICK, 18.0)]),
        ]);
        assert_eq!(
            turn(&table, "Low_C_1", UNIQUE_PICK),
            Some(12.0),
            "vacuum guard"
        );
        assert_eq!(turn(&table, "Low_C_1", LEGENDARY_PICK), Some(10.0));
        assert_eq!(turn(&table, "Low_C_1", LEGENDARY_PICK_TWO), Some(10.0));
        assert_eq!(turn(&table, "High_C_1", LEGENDARY_PICK), Some(15.0));
        let node = table.node("/Game/Test", "High_C_1").unwrap();
        assert_eq!(
            node.tools.len(),
            3,
            "the Unique entry and two Legendary families"
        );
        let worn = table.tool(ItemId(LEGENDARY_PICK)).unwrap();
        let legendary = table.entry(node, worn).unwrap();
        assert_eq!(
            legendary.tool,
            Some(ItemId(191_398_000)),
            "the family at +0"
        );
        assert_eq!(legendary.experience, 60);
        assert_eq!(legendary.drops, entry(UNIQUE_PICK, 0.0).drops);
        assert!(
            node.tools
                .iter()
                .all(|entry| entry.tool.map(tool_family) != Some(191_358)),
            "no axe at an ore"
        );
    }

    /// The Mythic tool has no row of its own: the best entry not above it, now the Legendary one.
    #[test]
    fn a_mythic_tool_takes_the_legendary_entry() {
        let table = applied(vec![mine("Ore_C_1", 2, vec![entry(UNIQUE_PICK, 14.0)])]);
        assert_eq!(turn(&table, "Ore_C_1", MYTHIC_PICK), Some(12.0));
    }

    /// A node whose own time is below the official table keeps it for the Legendary tool (ours); a node listing
    /// a Legendary family keeps its own entry; a node without any listed tool gets none.
    #[test]
    fn a_legendary_entry_is_never_slower_and_never_replaces_a_listed_one() {
        let table = applied(vec![
            mine("Quick_C_1", 1, vec![entry(UNIQUE_PICK, 3.0)]),
            mine(
                "Listed_C_1",
                1,
                vec![entry(UNIQUE_PICK, 12.0), entry(191_398_000, 9.0)],
            ),
            mine("Empty_C_1", 5, Vec::new()),
        ]);
        assert_eq!(turn(&table, "Quick_C_1", LEGENDARY_PICK), Some(3.0));
        assert_eq!(turn(&table, "Listed_C_1", LEGENDARY_PICK), Some(9.0));
        assert_eq!(turn(&table, "Listed_C_1", LEGENDARY_PICK_TWO), Some(10.0));
        let empty = table.node("/Game/Test", "Empty_C_1").unwrap();
        assert!(empty.tools.is_empty(), "no drops to copy: still closed");
    }

    #[test]
    fn the_official_table_has_a_time_for_each_gathering_profession_and_level() {
        assert_eq!(legendary_turn_s(CraftSytemType::WoodCutter, 1), Some(7.0));
        assert_eq!(legendary_turn_s(CraftSytemType::MineCraft, 5), Some(21.0));
        assert_eq!(legendary_turn_s(CraftSytemType::Archaeology, 5), Some(12.0));
        assert_eq!(legendary_turn_s(CraftSytemType::Herbalism, 2), Some(5.0));
        assert_eq!(legendary_turn_s(CraftSytemType::FishCraft, 1), None);
        assert_eq!(legendary_turn_s(MINE, 0), None);
        assert_eq!(legendary_turn_s(MINE, 6), None);
    }

    /// F 30986, K411 (16): an Ancient node teaches 1000 a turn with every tool, and its list is the official
    /// pool, each item as often as its rate; Legendary entries copy both.
    #[test]
    fn an_ancient_node_teaches_1000_and_draws_from_its_official_pool() {
        let ancient = GatheringNode {
            class: "Mine_BOSS_C".to_owned(),
            ..mine("Mine_BOSS_C_1", 4, vec![entry(UNIQUE_PICK, 8.0)])
        };
        let table = applied(vec![
            ancient,
            mine("Plain_C_1", 4, vec![entry(UNIQUE_PICK, 18.0)]),
        ]);
        let plain = table.node("/Game/Test", "Plain_C_1").unwrap();
        assert!(
            plain.tools.iter().all(|entry| entry.experience == 60),
            "vacuum guard: an ordinary node keeps its own"
        );
        let node = table.node("/Game/Test", "Mine_BOSS_C_1").unwrap();
        assert_eq!(node.tools.len(), 3);
        for entry in &node.tools {
            assert_eq!(entry.experience, ANCIENT_EXPERIENCE);
            assert_eq!(entry.drops.len(), 100);
            let count = |item: i32| {
                entry
                    .drops
                    .iter()
                    .filter(|drop| drop.item == Some(ItemId(item)))
                    .count()
            };
            assert_eq!(count(650_002_030), 25, "Titanium Ore");
            assert_eq!(count(650_013_018), 20, "Mythril Ore");
            assert_eq!(count(910_256_000), 5, "Scrap Metal");
            assert_eq!(count(650_002_010), 0, "the level's Copper Ore is gone");
        }
    }

    #[test]
    fn every_ancient_pool_is_out_of_100_and_names_seven_classes() {
        let mut classes: Vec<&str> = ANCIENT_POOLS.iter().map(|pool| pool.class).collect();
        classes.sort_unstable();
        classes.dedup();
        assert_eq!(classes.len(), 7);
        for pool in &ANCIENT_POOLS {
            let sum: u32 = pool.items.iter().map(|(_, rate)| rate).sum();
            assert_eq!(sum, ANCIENT_RATE_SUM, "{}", pool.class);
        }
        assert!(ancient_pool("Agac_BOSS_C").is_some());
        assert!(ancient_pool("Agac_C").is_none());
    }
}

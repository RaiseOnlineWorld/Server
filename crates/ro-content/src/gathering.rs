//! Gathering (Phase 5 Task 15b; `docs/phase-5/re-gathering.md`): the tools (`content.gathering_tool`),
//! the placed nodes of the levels with their tool and drop lists (`content.map_gathering_node`,
//! `map_gathering_node_tool`, `map_gathering_node_drop`), the operator's own drop chances
//! (`content.gathering_item`, `gathering_item_group`; empty in the build) and the tools' bonuses of the
//! client's game database (`content.gathering_tool_bonus`, K265 (1)), and which of their items are quest items
//! ([`quest_item`], K298 (2)). The official values the levels do not carry (the Legendary tools' times, the
//! Ancient nodes) are laid over the imported rows by [`official::apply`].

pub mod official;
mod quest_item;

use std::collections::{BTreeMap, BTreeSet};

use glam::Vec3;
use ro_protocol::enums::{CraftSytemType, ItemFlag, PlayerResHpType};
use ro_util::ItemId;

use crate::Placement;

pub use quest_item::quest_only_items;

/// The upgrade step is the last three digits of a tool's number: `+0` … `+10` are one family (979 of 979
/// rows: `item_grade` equals `item_id % 1000`).
const FAMILY: i32 = 1_000;

/// The sum the chances of an operator's drop group are shares of.
pub const DROP_RATE_SUM: u32 = 10_000;

/// The number of `tool` without its upgrade step.
pub fn tool_family(tool: ItemId) -> i32 {
    tool.0.div_euclid(FAMILY)
}

/// One tool at one upgrade step (`GatheringTools`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GatheringTool {
    /// `Id`: the item.
    pub item: ItemId,
    /// `CraftingType`: the profession it is for.
    pub kind: CraftSytemType,
    /// `ItemLevel`: 1, 10, 20, 30, 40 or 50.
    pub level: i32,
    /// `PlayerLevelMin` and `PlayerLevelMax`.
    pub player_levels: (i32, i32),
    /// `GatheringLevelMin` and `GatheringLevelMax`: levels of the profession.
    pub profession_levels: (i32, i32),
    /// `SpeedBonus`, percent.
    pub speed_percent: i32,
    /// `XPBonus`, percent.
    pub experience_percent: i32,
}

/// The speed and experience percent a tool gives a turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ToolBonus {
    /// `SpeedBonus`, percent.
    pub speed_percent: i32,
    /// `XPBonus`, percent.
    pub experience_percent: i32,
}

/// One entry of a node's drop list (`CarftDropItem`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NodeDrop {
    /// `ItemId`; `None` for 0, nothing.
    pub item: Option<ItemId>,
    /// `FlagItem`.
    pub flag: ItemFlag,
}

/// What one kind of tool gets out of a node (`CareerRequiredItems`).
#[derive(Debug, Clone, PartialEq)]
pub struct NodeTool {
    /// `EquipItemID`: the item of the tool asset, at step +0; `None` for the bare hands.
    pub tool: Option<ItemId>,
    /// `GainXP`: profession experience of one turn.
    pub experience: i64,
    /// `DropTime`: how long one turn takes, taken as seconds (`guessed`).
    pub turn_s: f64,
    /// `DropItem`, in its order; an item stands in it as often as it weighs (decided, K239 (4)).
    pub drops: Vec<NodeDrop>,
}

/// The least and the most a player must have for a node; 0 = no bound.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Bounds {
    /// `Min…ForPosses`.
    pub least: i32,
    /// `Max…ForPosses`.
    pub most: i32,
}

/// One placed node (`NativeObjeActor`).
#[derive(Debug, Clone, PartialEq)]
pub struct GatheringNode {
    /// The actor name in the level.
    pub actor_name: String,
    /// `ActorClass`: its Blueprint class.
    pub class: String,
    /// Where the level places it: beside the others of its kind, outside the played area. The server moves
    /// it to a [`GatheringPoint`].
    pub placement: Placement,
    /// `GameObjectSpawnType`: the points it may stand at ([`GatheringPoint::spawn_type`]).
    pub spawn_type: i16,
    /// `ObjectDropID`.
    pub object: i32,
    /// `ObjectDropZone`: the zone number of its drops.
    pub drop_zone: i32,
    /// `CraftingType`.
    pub kind: CraftSytemType,
    /// `ObjectLevel`, 1 ..= 5.
    pub level: i32,
    /// `AnimType`: the stance of a player that gathers here.
    pub stance: PlayerResHpType,
    /// `IsReSpawn`.
    pub comes_back: bool,
    /// How long an emptied node stays away, in seconds: the median the recordings measured for its class
    /// (`content.gathering_respawn_measured`, K288), else the level's `SpawnTime` (`guessed`).
    pub respawn_s: f32,
    /// `TurnItemMaxCount`: the turns it holds.
    pub turns: u8,
    /// `MaxPlayerPosses`.
    pub maximum_players: usize,
    /// The gear score it asks for.
    pub gear_score: Bounds,
    /// The action points it asks for.
    pub action_points: Bounds,
    /// The grand master level it asks for.
    pub grand_master_level: Bounds,
    /// `PlayerEquipItems`, in its order.
    pub tools: Vec<NodeTool>,
}

/// A place where nodes appear (`ObjetRandomPoint_C`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GatheringPoint {
    /// Its location in the level.
    pub location: Vec3,
    /// `ObjeSpawnType`: the nodes with this `GameObjectSpawnType` use it.
    pub spawn_type: i16,
    /// `MaxObjeSpawn`: the nodes it takes at once.
    pub capacity: u32,
}

/// One item of an operator's drop group (`GATHERING_ITEM_GROUP`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OperatorDrop {
    /// `MinZoneID` and `MaxZoneID`: the drop zones it applies to.
    pub zones: (i32, i32),
    /// `ItemId`.
    pub item: ItemId,
    /// `ItemCount`.
    pub count: u32,
    /// `ItemFlag`.
    pub flag: ItemFlag,
    /// `Droprate`: the share of [`DROP_RATE_SUM`] (`guessed`, as `Droprate` of a craft reward). The column
    /// `verified_on` says when it was measured (K239); the server does not need it.
    pub rate: u32,
}

/// Which drop group an operator gives an object (`GATHERING_ITEM`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OperatorRule {
    /// `ObjectId`.
    pub object: i32,
    /// `EquipItem`: the tool it applies to, any upgrade step; `None` for every tool.
    pub tool: Option<ItemId>,
    /// `iItem`: the group of the turn (`guessed`).
    pub group: i32,
}

/// The rows of a [`GatheringTable`].
#[derive(Debug, Default)]
pub struct GatheringRows {
    /// The tools.
    pub tools: Vec<GatheringTool>,
    /// The nodes with their level.
    pub nodes: Vec<(String, GatheringNode)>,
    /// The points with their level.
    pub points: Vec<(String, GatheringPoint)>,
    /// The operator's rules, in their order.
    pub rules: Vec<OperatorRule>,
    /// The operator's drops with their group, in their order.
    pub drops: Vec<(i32, OperatorDrop)>,
    /// The rows of `GATHERING_TOOLBONUS` (`content.gathering_tool_bonus`), by the tool's item.
    pub tool_bonuses: Vec<(ItemId, ToolBonus)>,
    /// The quest items ([`quest_only_items`]). The loader of the table leaves it empty: they come from the
    /// quests, recipes and shops, which `load` sets afterwards ([`GatheringTable::set_quest_items`]).
    pub quest_items: Vec<ItemId>,
}

/// The tools, the nodes and the operator's chances.
#[derive(Debug, Default)]
pub struct GatheringTable {
    tools: BTreeMap<ItemId, GatheringTool>,
    nodes: BTreeMap<String, BTreeMap<String, GatheringNode>>,
    points: BTreeMap<String, Vec<GatheringPoint>>,
    rules: Vec<OperatorRule>,
    drops: BTreeMap<i32, Vec<OperatorDrop>>,
    tool_bonuses: BTreeMap<ItemId, ToolBonus>,
    quest_items: BTreeSet<ItemId>,
}

impl GatheringTable {
    /// The table of `rows`.
    pub fn new(rows: GatheringRows) -> Self {
        let mut nodes: BTreeMap<String, BTreeMap<String, GatheringNode>> = BTreeMap::new();
        for (level, node) in rows.nodes {
            nodes
                .entry(level)
                .or_default()
                .insert(node.actor_name.clone(), node);
        }
        let mut points: BTreeMap<String, Vec<GatheringPoint>> = BTreeMap::new();
        for (level, point) in rows.points {
            points.entry(level).or_default().push(point);
        }
        let mut drops: BTreeMap<i32, Vec<OperatorDrop>> = BTreeMap::new();
        for (group, drop) in rows.drops {
            drops.entry(group).or_default().push(drop);
        }
        Self {
            tools: rows.tools.into_iter().map(|t| (t.item, t)).collect(),
            nodes,
            points,
            rules: rows.rules,
            drops,
            tool_bonuses: rows.tool_bonuses.into_iter().collect(),
            quest_items: rows.quest_items.into_iter().collect(),
        }
    }

    /// Whether `item` is a quest item: a turn gives it by a chance that can miss (K298 (2)).
    pub fn is_quest_item(&self, item: ItemId) -> bool {
        self.quest_items.contains(&item)
    }

    /// Takes `items` as the quest items, in place of those before.
    pub fn set_quest_items(&mut self, items: BTreeSet<ItemId>) {
        self.quest_items = items;
    }

    /// The bonus `tool` gives a turn (K401 (1), P9-264; replaces K269 (2)'s sum): its own row of
    /// `GATHERING_TOOLS` (the numbers the client's window shows) where it names a bonus, else its row of
    /// `GATHERING_TOOLBONUS`, else none. The two tables are never added: each alone equals the official
    /// legendary tool table (forum F 30895, 2026-07-15), and the sum doubled it. The two timed recordings agree
    /// (`docs/phase-5/re-gathering.md` section 1d: an Enhanced Rare Sickle +6 at its own 20 %).
    pub fn bonus_of(&self, tool: &GatheringTool) -> ToolBonus {
        let own = ToolBonus {
            speed_percent: tool.speed_percent,
            experience_percent: tool.experience_percent,
        };
        if own != ToolBonus::default() {
            return own;
        }
        self.tool_bonuses
            .get(&tool.item)
            .copied()
            .unwrap_or_default()
    }

    /// The tool `item`; `None` for an item that is no gathering tool.
    pub fn tool(&self, item: ItemId) -> Option<&GatheringTool> {
        self.tools.get(&item)
    }

    /// Every tool.
    pub fn tools(&self) -> impl Iterator<Item = &GatheringTool> {
        self.tools.values()
    }

    /// The node `actor_name` of the level `level_path`.
    pub fn node(&self, level_path: &str, actor_name: &str) -> Option<&GatheringNode> {
        self.nodes.get(level_path)?.get(actor_name)
    }

    /// The nodes of the level `level_path`, in actor-name order.
    pub fn nodes(&self, level_path: &str) -> impl Iterator<Item = &GatheringNode> {
        self.nodes
            .get(level_path)
            .into_iter()
            .flat_map(BTreeMap::values)
    }

    /// The points of the level `level_path`.
    pub fn points(&self, level_path: &str) -> &[GatheringPoint] {
        self.points.get(level_path).map_or(&[], Vec::as_slice)
    }

    /// Every node with its level.
    pub fn all_nodes(&self) -> impl Iterator<Item = (&str, &GatheringNode)> {
        self.nodes
            .iter()
            .flat_map(|(level, nodes)| nodes.values().map(move |node| (level.as_str(), node)))
    }

    /// What `tool` gets out of `node`. The entry of its own family at any upgrade step (the Legendary tools,
    /// level 40, have theirs from [`official::apply`]); for a tool no node lists (the Mythic tools, level 50)
    /// the entry of the best listed tool that is not above its level, the quickest of these (`guessed`).
    /// `None` when every listed tool is above it: the lists leave out the tools that are too low.
    pub fn entry<'n>(&self, node: &'n GatheringNode, tool: &GatheringTool) -> Option<&'n NodeTool> {
        let family = tool_family(tool.item);
        let listed = || {
            node.tools
                .iter()
                .filter_map(|entry| Some((entry, entry.tool?)))
        };
        listed()
            .find(|(_, item)| tool_family(*item) == family)
            .or_else(|| {
                listed()
                    .filter_map(|(entry, item)| Some((entry, item, self.tool(item)?.level)))
                    .filter(|(_, _, level)| *level <= tool.level)
                    .max_by(|(a, _, a_level), (b, _, b_level)| {
                        a_level
                            .cmp(b_level)
                            .then_with(|| b.turn_s.total_cmp(&a.turn_s))
                    })
                    .map(|(entry, item, _)| (entry, item))
            })
            .map(|(entry, _)| entry)
    }

    /// The operator's drops of `node` for the tool `tool`, in their order; `None` without a rule, when the
    /// node's own list holds.
    pub fn operator_drops(
        &self,
        node: &GatheringNode,
        tool: Option<ItemId>,
    ) -> Option<Vec<OperatorDrop>> {
        let family = tool.map(tool_family);
        let rule = self.rules.iter().find(|rule| {
            rule.object == node.object && rule.tool.is_none_or(|t| Some(tool_family(t)) == family)
        })?;
        let drops = self.drops.get(&rule.group).map_or(&[][..], Vec::as_slice);
        Some(
            drops
                .iter()
                .filter(|drop| (drop.zones.0..=drop.zones.1).contains(&node.drop_zone))
                .copied()
                .collect(),
        )
    }
}

#[cfg(any(test, feature = "test-support"))]
impl GatheringNode {
    /// A node of `kind` at `at` with one turn, no tool and no condition, for the tests to fill in. Its Blueprint
    /// class is the actor's name without its number, as the levels name their nodes (`Herbalism_C_1` of
    /// `Herbalism_C`), else the name with `_C`: since client build 2026-12-17 a node is spawned from its own class
    /// (`udp.gathering_node.placed_is_spawned`), so a node without one cannot be set up.
    pub fn bare(actor_name: &str, kind: CraftSytemType, at: Vec3) -> Self {
        let class = match actor_name.rsplit_once('_') {
            Some((head, number))
                if head.ends_with("_C")
                    && !number.is_empty()
                    && number.bytes().all(|b| b.is_ascii_digit()) =>
            {
                head.to_owned()
            }
            _ => format!("{actor_name}_C"),
        };
        Self {
            actor_name: actor_name.to_owned(),
            class,
            placement: Placement {
                location_cm: at,
                rotation: crate::Rotation {
                    pitch_deg: 0.0,
                    yaw_deg: 0.0,
                    roll_deg: 0.0,
                },
            },
            spawn_type: 0,
            object: 0,
            drop_zone: 0,
            kind,
            level: 1,
            stance: PlayerResHpType::PlayerUserIsMining,
            comes_back: true,
            respawn_s: 0.0,
            turns: 1,
            maximum_players: 1,
            gear_score: Bounds::default(),
            action_points: Bounds::default(),
            grand_master_level: Bounds::default(),
            tools: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINE: CraftSytemType = CraftSytemType::MineCraft;

    fn tool(item: i32, level: i32) -> GatheringTool {
        GatheringTool {
            item: ItemId(item),
            kind: MINE,
            level,
            player_levels: (1, 100),
            profession_levels: (1, 60),
            speed_percent: 0,
            experience_percent: 0,
        }
    }

    fn entry(item: Option<i32>, turn_s: f64) -> NodeTool {
        NodeTool {
            tool: item.map(ItemId),
            experience: 50,
            turn_s,
            drops: Vec::new(),
        }
    }

    fn node(tools: Vec<NodeTool>) -> GatheringNode {
        GatheringNode {
            object: 6_000,
            drop_zone: 7_000,
            tools,
            ..GatheringNode::bare("Copper_1", MINE, Vec3::ZERO)
        }
    }

    /// The pickaxes 1 to 4 and one of level 40, as the real numbers are built.
    fn table(rules: Vec<OperatorRule>, drops: Vec<(i32, OperatorDrop)>) -> GatheringTable {
        GatheringTable::new(GatheringRows {
            tools: vec![
                tool(191_392_000, 1),
                tool(191_391_000, 10),
                tool(191_391_007, 10),
                tool(191_393_000, 20),
                tool(191_394_000, 30),
                tool(191_398_003, 40),
            ],
            rules,
            drops,
            ..GatheringRows::default()
        })
    }

    /// K401 (1), P9-264: the two tool tables are never added. A tool whose own row names a bonus gives it, even
    /// where its `GATHERING_TOOLBONUS` row holds the same (the legendary tools: not doubled) or another one; a
    /// tool whose own row names none gives its `GATHERING_TOOLBONUS` row; one with neither gives nothing.
    #[test]
    fn a_tool_gives_its_own_bonus_else_its_bonus_row_never_both() {
        let legendary = GatheringTool {
            speed_percent: 25,
            experience_percent: 10,
            ..tool(191_391_007, 10)
        };
        let plain = GatheringTool {
            speed_percent: 0,
            experience_percent: 0,
            ..tool(191_391_000, 10)
        };
        let bare = GatheringTool {
            speed_percent: 0,
            experience_percent: 0,
            ..tool(191_391_001, 10)
        };
        let same = ToolBonus {
            speed_percent: 25,
            experience_percent: 10,
        };
        let row = ToolBonus {
            speed_percent: 40,
            experience_percent: 0,
        };
        let table = GatheringTable::new(GatheringRows {
            tools: vec![legendary, plain, bare],
            tool_bonuses: vec![(legendary.item, same), (plain.item, row)],
            ..GatheringRows::default()
        });
        assert_eq!(table.bonus_of(&legendary), same, "not doubled");
        assert_eq!(
            table.bonus_of(&plain),
            row,
            "the row where its own is empty"
        );
        assert_eq!(table.bonus_of(&bare), ToolBonus::default());
        let other = GatheringTable::new(GatheringRows {
            tools: vec![legendary],
            tool_bonuses: vec![(legendary.item, row)],
            ..GatheringRows::default()
        });
        assert_eq!(
            other.bonus_of(&legendary),
            same,
            "its own wins over another row"
        );
    }

    /// K298 (2): a quest item is one a quest asks for and nothing else uses (no recipe, no shop).
    #[test]
    fn a_quest_item_is_asked_for_by_a_quest_and_used_by_nothing_else() {
        let herb = ItemId(616_500_000);
        let potato = ItemId(650_005_020);
        let worm = ItemId(650_007_010);
        let ore = ItemId(650_004_010);
        let asked = [herb, potato, worm, herb];
        // The potato is a cooking material, the worm is sold, the ore no quest asks for.
        let used = [potato, worm, ore];
        let quest = quest_only_items(asked, used);
        assert_eq!(quest, BTreeSet::from([herb]));
        let mut table = table(Vec::new(), Vec::new());
        assert!(!table.is_quest_item(herb), "vacuum guard: none before");
        table.set_quest_items(quest);
        assert!(table.is_quest_item(herb));
        assert!(!table.is_quest_item(potato));
        assert!(!table.is_quest_item(ore));
    }

    #[test]
    fn a_tool_finds_its_family_or_the_best_entry_below_it() {
        let table = table(Vec::new(), Vec::new());
        let node = node(vec![
            entry(None, 20.0),
            entry(Some(191_391_000), 18.0),
            entry(Some(191_393_000), 15.0),
            entry(Some(191_394_000), 12.0),
        ]);
        for (item, expected) in [
            (191_391_000, Some(18.0)),
            // +7 of the same pickaxe.
            (191_391_007, Some(18.0)),
            (191_394_000, Some(12.0)),
            // Listed nowhere: the best one below it.
            (191_398_003, Some(12.0)),
            // Below every listed one; the bare hands' entry is not for a tool.
            (191_392_000, None),
        ] {
            let worn = table.tool(ItemId(item)).unwrap();
            let found = table.entry(&node, worn).map(|entry| entry.turn_s);
            assert_eq!(found, expected, "{item}");
        }
    }

    #[test]
    fn an_operators_rule_replaces_the_list_in_its_zones_and_for_its_tool() {
        let drop = |zones, item| OperatorDrop {
            zones,
            item: ItemId(item),
            count: 1,
            flag: ItemFlag::ItemFlagNone,
            rate: 5_000,
        };
        let rule = |tool: Option<i32>, group| OperatorRule {
            object: 6_000,
            tool: tool.map(ItemId),
            group,
        };
        let table = table(
            vec![rule(Some(191_391_000), 1), rule(None, 2)],
            vec![
                (1, drop((7_000, 7_000), 1)),
                (1, drop((1_000, 2_000), 2)),
                (2, drop((0, 20_000), 3)),
            ],
        );
        let node = node(Vec::new());
        let items = |tool: Option<i32>| -> Vec<i32> {
            let drops = table.operator_drops(&node, tool.map(ItemId)).unwrap();
            drops.iter().map(|drop| drop.item.0).collect()
        };
        assert_eq!(items(Some(191_391_007)), [1]);
        assert_eq!(items(Some(191_393_000)), [3]);
        assert_eq!(items(None), [3]);
        let other = GatheringNode {
            object: 6_001,
            ..node
        };
        assert_eq!(table.operator_drops(&other, None), None);
    }
}

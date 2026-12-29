//! What players can reach once the quest phase is accepted: the open zones, who stands and spawns there,
//! and every item that something there gives.

use std::collections::{BTreeMap, BTreeSet};

use ro_content::event::SpawnAction;
use ro_content::quest::QuestTasks;
use ro_content::{BoxMode, ClassVerdict, Content, DropReward, SellingGroupId, SpawnPointDef};
use ro_util::{ItemId, NpcId, ZoneId};

/// The zones players can enter without an event or a dungeon entry (Phase 5 Tasks 5 to 5c).
pub const OPEN_ZONES: [(ZoneId, &str); 9] = [
    (ZoneId(1000), "Protean"),
    (ZoneId(2000), "Lunaskar"),
    (ZoneId(3000), "Haddar"),
    (ZoneId(3500), "Arden Valley"),
    (ZoneId(4000), "Hagard"),
    (ZoneId(5000), "Narungard"),
    (ZoneId(6000), "Death Valley"),
    (ZoneId(7000), "Dorion"),
    (ZoneId(19_000), "Narun Tower"),
];
/// The server number whose crafting list counts; the list of every server is always in it.
const SERVER: i64 = 1;

pub fn zone_name(zone: ZoneId) -> Option<&'static str> {
    let mut zones = OPEN_ZONES.iter();
    zones.find(|(open, _)| *open == zone).map(|(_, name)| *name)
}

/// Who is in the open zones.
#[derive(Debug, Default)]
pub struct Open {
    /// Every zone and its default level.
    pub levels: Vec<(ZoneId, String)>,
    /// The NPCs that stand.
    pub npcs: BTreeSet<(NpcId, ZoneId)>,
    /// The monsters that spawn and can fight, with their zones.
    pub monsters: BTreeMap<NpcId, BTreeSet<ZoneId>>,
}

/// Whether a zone server spawns the point when it starts.
fn spawns(point: &SpawnPointDef) -> bool {
    point.is_enabled
        && point.group.is_enabled
        && point.group.is_level_group
        && point.class.phase3_verdict() == ClassVerdict::Spawned
}

/// The spawn groups the events `running` add while they run (`content.event_spawn`, action `add`).
fn added_by<'c>(content: &'c Content, running: &[&str]) -> BTreeSet<&'c str> {
    let events = running.iter().map(|code| {
        let event = content.events.by_code(code);
        event.unwrap_or_else(|| panic!("no event {code}"))
    });
    events
        .flat_map(|event| content.events.spawns(event.id))
        .filter(|spawn| spawn.action == SpawnAction::Add)
        .map(|spawn| spawn.spawn_group.as_str())
        .collect()
}

/// Whether a zone server spawns the point while the groups `added` stand as well: a point of such a group spawns
/// like a level point.
fn spawns_with(point: &SpawnPointDef, added: &BTreeSet<&str>) -> bool {
    spawns(point)
        || (point.is_enabled
            && point.group.is_enabled
            && added.contains(point.group.code.as_str())
            && point.class.phase3_verdict() == ClassVerdict::Spawned)
}

impl Open {
    pub fn of(content: &Content) -> Self {
        Self::with_events(content, &[])
    }

    /// Who is in the open zones while the events `running` run: the groups they add stand too.
    pub fn with_events(content: &Content, running: &[&str]) -> Self {
        let added = added_by(content, running);
        let mut open = Self::default();
        for (zone, name) in OPEN_ZONES {
            let level = content.zones.default_level(zone);
            let level = level.unwrap_or_else(|| panic!("{name} is open and has no default level"));
            open.levels.push((zone, level.level_path.clone()));
            let actors = content.npcs.level_actors(&level.level_path);
            let npcs = actors.iter().filter_map(|actor| actor.npc_id);
            open.npcs.extend(npcs.map(|npc| (npc, zone)));
            let points = content.spawns.for_level(&level.level_path);
            for point in points.iter().filter(|point| spawns_with(point, &added)) {
                for entry in &point.entries {
                    if content.npc_stats.is_combat_ready(entry.npc) {
                        open.monsters.entry(entry.npc).or_default().insert(zone);
                    }
                }
            }
        }
        open
    }
}

/// How an item can be had. The first way that is found is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Way {
    Monster,
    Shop,
    Node,
    Fishing,
    Quest,
    Chest,
    Craft,
}

impl Way {
    pub fn text(self) -> &'static str {
        match self {
            Self::Monster => "monster",
            Self::Shop => "shop",
            Self::Node => "gathering",
            Self::Fishing => "fishing",
            Self::Quest => "quest reward",
            Self::Chest => "chest",
            Self::Craft => "crafting",
        }
    }
}

/// Every item with a source in the open zones.
#[derive(Debug)]
pub struct Sources(BTreeMap<ItemId, Way>);

impl Sources {
    pub fn has(&self, item: ItemId) -> bool {
        self.0.contains_key(&item)
    }

    pub fn way(&self, item: ItemId) -> Option<Way> {
        self.0.get(&item).copied()
    }

    pub fn of(content: &Content) -> Self {
        Self::of_open(content, &Open::of(content))
    }

    /// Every item with a source among those that are in the open zones as `open` holds them.
    pub fn of_open(content: &Content, open: &Open) -> Self {
        let mut sources = Self(BTreeMap::new());
        sources.monsters(content, open);
        sources.shops(content, open);
        sources.nodes_and_fish(content, open);
        // A chest, a recipe and a quest give something only to who has what they ask for.
        loop {
            let before = sources.0.len();
            sources.quests(content);
            sources.chests(content);
            sources.recipes(content);
            if sources.0.len() == before {
                return sources;
            }
        }
    }

    fn add(&mut self, item: ItemId, way: Way) {
        self.0.entry(item).or_insert(way);
    }

    fn monsters(&mut self, content: &Content, open: &Open) {
        for npc in open.monsters.keys() {
            let mode = content.npc_stats.get(*npc).and_then(|stat| stat.box_mode);
            if mode.is_some_and(|mode| mode.value == BoxMode::NoDrops) {
                continue;
            }
            let Some(table) = content.drops.table_for(*npc) else {
                continue;
            };
            for slot in table.slots.iter().filter(|slot| slot.can_fire()) {
                match slot.reward {
                    DropReward::Item(item) => self.add(item, Way::Monster),
                    DropReward::Group(group) => {
                        let members = content.drops.group(group).unwrap_or_default();
                        for member in members.iter().filter(|member| member.is_active) {
                            self.add(member.member.item, Way::Monster);
                        }
                    }
                }
            }
        }
    }

    fn shops(&mut self, content: &Content, open: &Open) {
        for (npc, _) in &open.npcs {
            let Some(seed) = content.npcs.init_seed(*npc) else {
                continue;
            };
            let group = SellingGroupId(seed.selling_group);
            if content.shops.is_test_shop(group) {
                continue;
            }
            for item in content
                .shops
                .list(group)
                .into_iter()
                .flat_map(|l| l.items())
            {
                self.add(item, Way::Shop);
            }
        }
    }

    fn nodes_and_fish(&mut self, content: &Content, open: &Open) {
        for (_, level) in &open.levels {
            for node in content.gathering.nodes(level) {
                // A node with several items draws one of them, each with the same chance.
                let drops = node.tools.iter().flat_map(|tool| &tool.drops);
                for item in drops.filter_map(|drop| drop.item) {
                    self.add(item, Way::Node);
                }
            }
        }
        for (level, area) in content.fishing.areas() {
            if !open.levels.iter().any(|(_, open)| open == level) {
                continue;
            }
            for (asset, _) in area.fish.iter().flatten() {
                if let Some(fish) = content.fishing.fish(asset) {
                    self.add(fish.item, Way::Fishing);
                }
            }
        }
    }

    fn quests(&mut self, content: &Content) {
        for quest in content.quests.iter() {
            let is_possible = quest.ends_at_other_npc
                || match &quest.tasks {
                    QuestTasks::Kill(_) => true,
                    QuestTasks::Bring(tasks) => tasks.iter().all(|task| self.has(task.item)),
                };
            if content.quests.is_offered(quest.id) && is_possible {
                for reward in &quest.rewards.items {
                    self.add(reward.item, Way::Quest);
                }
            }
        }
    }

    fn chests(&mut self, content: &Content) {
        let held: Vec<ItemId> = self.0.keys().copied().collect();
        for chest in held {
            let lots = content.chests.lots(chest).unwrap_or_default();
            for lot in lots.iter().filter(|lot| lot.can_be_given()) {
                match lot.reward {
                    DropReward::Item(item) => self.add(item, Way::Chest),
                    DropReward::Group(group) => {
                        for member in content.chests.group(group).unwrap_or_default() {
                            self.add(member.item, Way::Chest);
                        }
                    }
                }
            }
        }
    }

    fn recipes(&mut self, content: &Content) {
        for recipe in content.professions.recipes() {
            let is_shown = content.professions.offered(&recipe.asset, SERVER).is_some();
            if is_shown && recipe.inputs.iter().all(|input| self.has(input.item)) {
                for item in recipe.rewards.rewards.iter().filter_map(|r| r.item) {
                    self.add(item, Way::Craft);
                }
            }
        }
    }
}

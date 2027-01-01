//! The Phase 3 spawn report (D-10 as ruled 2026-12-12; study S4): what spawns per level, one line
//! per class and one per left-out entry, boss point and dungeon slot, and the monster lines counted
//! over the spawnable monsters ([`crate::SpawnTable::spawnable`], [`crate::Content::spawnable_report`]).

use std::collections::BTreeMap;
use std::fmt;

use ro_util::NpcId;

use crate::npc_stat::NpcStatTable;
use crate::spawn::{ClassVerdict, SpawnPointDef, SpawnPointId, SpawnerClass};

/// Why an entry of a spawned class is not spawned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryDrop {
    /// The monster has no `npc_stat` row with level, maximum HP, damage and defense.
    NotCombatReady,
    /// The entry's times are NULL: a report line, never a default.
    Untimed,
}

/// One line of a level's spawn report.
#[derive(Debug, Clone, PartialEq)]
pub enum SpawnReportLine {
    /// The points of one class in the level groups.
    Class {
        /// The class.
        class: SpawnerClass,
        /// Its points in enabled level groups.
        points: usize,
        /// Of those, the points that spawn.
        spawnable: usize,
        /// Points that are disabled, or whose level group is disabled.
        disabled: usize,
        /// Phase 3's verdict on the class.
        verdict: ClassVerdict,
    },
    /// The points of one class in event groups (no zone spawns the group): time bosses and
    /// hour-window bosses, switched on by events in Phase 7.
    EventGroup {
        /// The class.
        class: SpawnerClass,
        /// Number of points.
        points: usize,
    },
    /// An entry of a spawned class that is left out.
    Entry {
        /// The point.
        point: SpawnPointId,
        /// The monster.
        npc: NpcId,
        /// Why.
        reason: EntryDrop,
    },
    /// A `bossSpawner_C` point of a level group with its locations.
    BossPoint {
        /// The point.
        point: SpawnPointId,
        /// The monsters of its entries.
        npcs: Vec<NpcId>,
        /// Number of random locations.
        locations: usize,
        /// Whether it spawns.
        spawnable: bool,
    },
    /// A `dungeonSpawner_C` point of a level group: listed, not spawned (reported to the controller).
    DungeonPoint(SpawnPointId),
}

impl fmt::Display for SpawnReportLine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Class {
                class,
                points,
                spawnable,
                disabled,
                verdict,
            } => write!(
                f,
                "class {class}: {points} points, {spawnable} spawnable, {disabled} disabled ({verdict:?})"
            ),
            Self::EventGroup { class, points } => {
                write!(f, "event groups: {points} {class} points (not spawned)")
            }
            Self::Entry { point, npc, reason } => {
                write!(f, "entry {point} npc {}: {reason:?}", npc.0)
            }
            Self::BossPoint {
                point,
                npcs,
                locations,
                spawnable,
            } => {
                let npcs: Vec<i32> = npcs.iter().map(|n| n.0).collect();
                write!(
                    f,
                    "boss point {point} npc {npcs:?}: {locations} locations, spawnable {spawnable}"
                )
            }
            Self::DungeonPoint(point) => write!(f, "dungeon point {point}: listed, not spawned"),
        }
    }
}

/// The monster lines of a level (study S4), counted over the level's spawnable monsters; filled by
/// [`SpawnableReport::add_monster_lines`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MonsterLines {
    /// The distinct spawnable monsters.
    pub monsters: Vec<NpcId>,
    /// Templates whose reaction to a hit is to flee.
    pub flee: Vec<NpcId>,
    /// Templates with scripted agree turns (inert in Phase 3, K140 U-1).
    pub turns: Vec<NpcId>,
    /// Templates of the Family assist group (`idle_group_type`).
    pub family: Vec<NpcId>,
    /// Templates that switch from AttackMelee to AttackRanged.
    pub ranged_switch: Vec<NpcId>,
    /// Templates whose aggro distance exceeds their give-up distance.
    pub aggro_beyond_give_up: Vec<NpcId>,
    /// Templates with a non-zero `box_life`.
    pub box_life: Vec<NpcId>,
    /// Spawnable monsters without an AI profile.
    pub without_profile: Vec<NpcId>,
}

/// The spawn report of one level.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LevelSpawnReport {
    /// The points that spawn, each with only its spawnable entries.
    pub spawnable: Vec<SpawnPointDef>,
    /// The report lines: one per class, then the entry, boss and dungeon lines.
    pub lines: Vec<SpawnReportLine>,
    /// The monster lines.
    pub monsters: MonsterLines,
}

/// The spawn report of every level ([`SpawnTable::spawnable`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SpawnableReport {
    /// Per level path.
    pub levels: BTreeMap<String, LevelSpawnReport>,
}

impl SpawnableReport {
    /// The report of `level_path`, if it holds points.
    pub fn level(&self, level_path: &str) -> Option<&LevelSpawnReport> {
        self.levels.get(level_path)
    }

    /// Fills the monster lines of every level from the AI profiles and the templates.
    pub fn add_monster_lines(
        &mut self,
        profiles: &crate::ai::AiProfileTable,
        npcs: &crate::npc::NpcTable,
    ) {
        for level in self.levels.values_mut() {
            level.monsters = monster_lines(&level.spawnable, profiles, npcs);
        }
    }
}

pub(crate) fn level_report<'a>(
    points: impl IntoIterator<Item = &'a SpawnPointDef>,
    stats: &NpcStatTable,
) -> LevelSpawnReport {
    let mut report = LevelSpawnReport::default();
    let mut classes: BTreeMap<SpawnerClass, (usize, usize, usize)> = BTreeMap::new();
    let mut event_groups: BTreeMap<SpawnerClass, usize> = BTreeMap::new();
    let mut detail = Vec::new();
    for point in points {
        if !point.group.is_level_group {
            *event_groups.entry(point.class).or_default() += 1;
            continue;
        }
        let counts = classes.entry(point.class).or_default();
        counts.0 += 1;
        if !point.is_enabled || !point.group.is_enabled {
            counts.2 += 1;
            continue;
        }
        let verdict = point.class.phase3_verdict();
        if verdict == ClassVerdict::ListedNotSpawned {
            detail.push(SpawnReportLine::DungeonPoint(point.id.clone()));
        }
        if verdict == ClassVerdict::Stands && !point.untimed_entries.is_empty() {
            counts.1 += 1;
        }
        // The placed pawns of the world events keep their event verdict but stand with their level (K390 (3)).
        // So do the monuments and portals (K415 (10)).
        if verdict != ClassVerdict::Spawned
            && !point.class.is_event_pawn()
            && !point.class.stands_with_its_level()
        {
            continue;
        }
        let mut kept = point.clone();
        kept.entries.retain(|e| stats.is_combat_ready(e.npc));
        for npc in &point.untimed_entries {
            detail.push(SpawnReportLine::Entry {
                point: point.id.clone(),
                npc: *npc,
                reason: EntryDrop::Untimed,
            });
        }
        kept.untimed_entries.clear();
        for entry in &point.entries {
            if !stats.is_combat_ready(entry.npc) {
                detail.push(SpawnReportLine::Entry {
                    point: point.id.clone(),
                    npc: entry.npc,
                    reason: EntryDrop::NotCombatReady,
                });
            }
        }
        let spawnable = !kept.entries.is_empty();
        if point.class == SpawnerClass::Boss {
            detail.push(SpawnReportLine::BossPoint {
                point: point.id.clone(),
                npcs: point
                    .entries
                    .iter()
                    .map(|e| e.npc)
                    .chain(point.untimed_entries.iter().copied())
                    .collect(),
                locations: point.locations.len(),
                spawnable,
            });
        }
        if spawnable {
            counts.1 += 1;
            report.spawnable.push(kept);
        }
    }
    for (class, (points, spawnable, disabled)) in classes {
        report.lines.push(SpawnReportLine::Class {
            class,
            points,
            spawnable,
            disabled,
            verdict: class.phase3_verdict(),
        });
    }
    for (class, points) in event_groups {
        report
            .lines
            .push(SpawnReportLine::EventGroup { class, points });
    }
    report.lines.extend(detail);
    report
}

fn monster_lines(
    spawnable: &[SpawnPointDef],
    profiles: &crate::ai::AiProfileTable,
    npcs: &crate::npc::NpcTable,
) -> MonsterLines {
    let mut lines = MonsterLines::default();
    let mut monsters: Vec<NpcId> = spawnable
        .iter()
        .flat_map(|p| p.entries.iter().map(|e| e.npc))
        .collect();
    monsters.sort_unstable();
    monsters.dedup();
    for npc in &monsters {
        if npcs.template(*npc).is_some_and(|t| t.box_life.0 != 0.0) {
            lines.box_life.push(*npc);
        }
        let Some(profile) = profiles.get(*npc) else {
            lines.without_profile.push(*npc);
            continue;
        };
        if profile.on_damage == crate::ai::DamageReaction::Flee {
            lines.flee.push(*npc);
        }
        if !profile.turns.is_empty() {
            lines.turns.push(*npc);
        }
        if profile.group.kind == crate::ai::TagTrigerGroup::Family {
            lines.family.push(*npc);
        }
        if profile.switches_to_ranged() {
            lines.ranged_switch.push(*npc);
        }
        if profile.aggro_exceeds_give_up() {
            lines.aggro_beyond_give_up.push(*npc);
        }
    }
    lines.monsters = monsters;
    lines
}

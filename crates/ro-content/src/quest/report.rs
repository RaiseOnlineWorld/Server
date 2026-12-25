//! What stands in the way of each quest in the loaded world: the work list of "all 727 quests, one by
//! one" (Phase 5 Task 19). A quest here is whole in itself, or the load would have failed; it needs an
//! NPC, a monster or a decision.
//!
//! "The world" is the default level of every zone, whether a game server serves it or not. Where the
//! items of the bring quests come from is not looked at here (Phase 5 Task 15a).

use std::collections::{BTreeMap, BTreeSet};

use ro_util::{NpcId, QuestId};

use super::registration::{RegistrationType, ZoneBase};
use super::{KillTarget, Quest, QuestCatalog, QuestProblem, TaskIndex};
use crate::spawn::{ClassVerdict, SpawnPointDef};
use crate::{Content, Nation};

/// Something to know about one quest.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum QuestNotice {
    /// A known mistake of the official data ([`super::KNOWN_ERRORS_GAP`]).
    #[error("known mistake of the data: {0}")]
    KnownError(QuestProblem),
    /// A disabled registration names a quest without data.
    #[error("registration {0} is disabled, and the quest has no data")]
    RegistrationWithoutQuest(i32),
    /// A row of `content.quest_offer_switch` that cannot switch the quest on.
    #[error("a row of content.quest_offer_switch switches it on, but has no effect")]
    SwitchWithoutEffect,
    /// A row of `content.quest_rule_override` names a quest without data.
    #[error("a row of content.quest_rule_override changes it, but the quest has no data")]
    OverrideWithoutQuest,
    /// The nation has no quest that opens this one.
    #[error("nation {nation:?} can finish no quest in the place of quest {}", .previous.0)]
    NoPrevious {
        /// The quest the data names.
        previous: QuestId,
        /// The nation that is shut out.
        nation: Nation,
    },
    /// The quest is offered, the ones before it are not.
    #[error("nation {nation:?} is not offered quest {}, which comes first", .previous.0)]
    PreviousNotOffered {
        /// The quest the data names.
        previous: QuestId,
        /// The nation that is shut out.
        nation: Nation,
    },
    /// No registration and no switch: it needs a row in `content.quest_offer_switch`.
    #[error("no NPC is registered for it")]
    NotRegistered,
    /// None of the NPCs that start it stands in its zone.
    #[error("its start NPC stands nowhere in its zone: {0:?}")]
    StartNpcMissing(Vec<NpcId>),
    /// It ends at another NPC, and no registration names one.
    #[error("no registration names the NPC that ends it")]
    NoEndNpc,
    /// None of the NPCs that end it stands in its zone.
    #[error("its end NPC stands nowhere in its zone: {0:?}")]
    EndNpcMissing(Vec<NpcId>),
    /// None of the monsters of a task spawns.
    #[error("no monster of kill task {} spawns: {monsters:?}", .task.0)]
    MonstersMissing {
        /// The task.
        task: TaskIndex,
        /// Its monsters.
        monsters: Vec<NpcId>,
    },
    /// Monsters of a task have a place, but none has the values to fight.
    #[error("no monster of kill task {} has its values: {monsters:?}", .task.0)]
    MonstersWithoutStats {
        /// The task.
        task: TaskIndex,
        /// Its monsters that have a place.
        monsters: Vec<NpcId>,
    },
    /// The task counts only between two hours whose clock is not known.
    #[error("kill task {} counts only in some hours, whose clock is not known", .task.0)]
    HourWindow {
        /// The task.
        task: TaskIndex,
    },
}

impl QuestNotice {
    /// The kind of the notice as a fixed text, for the boot log.
    pub(crate) fn kind(&self) -> &'static str {
        match self {
            Self::KnownError(_) => "a known mistake of the data (G-P5-07)",
            Self::RegistrationWithoutQuest(_) => "a disabled registration, but no quest data",
            Self::SwitchWithoutEffect => "switched on, but without effect",
            Self::OverrideWithoutQuest => "its rule is changed, but the quest has no data",
            Self::NoPrevious { .. } => "a nation has no quest that opens it",
            Self::PreviousNotOffered { .. } => "the quest before it is not offered",
            Self::NotRegistered => "no NPC is registered for it",
            Self::StartNpcMissing(_) => "its start NPC stands nowhere",
            Self::NoEndNpc => "no NPC is registered to end it",
            Self::EndNpcMissing(_) => "its end NPC stands nowhere",
            Self::MonstersMissing { .. } => "the monsters of a task do not spawn",
            Self::MonstersWithoutStats { .. } => "the monsters of a task have no values",
            Self::HourWindow { .. } => "a task with hours whose clock is not known",
        }
    }
}

/// Where a quest belongs in the report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum QuestZone {
    /// The zone of its first start registration, active or not; base 0 is "every zone".
    Zone(ZoneBase),
    /// The quest wheel.
    Wheel,
    /// It has no registration.
    Unregistered,
}

/// A quest with something in its way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestFinding {
    /// The quest.
    pub quest: QuestId,
    /// Its key.
    pub key: String,
    /// Whether it can be taken.
    pub is_offered: bool,
    /// Everything in its way.
    pub notices: Vec<QuestNotice>,
}

/// The quests of one zone.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QuestZoneReport {
    /// All of them.
    pub quests: usize,
    /// The ones that can be taken.
    pub offered: usize,
    /// The ones without a finding.
    pub clean: usize,
    /// The others, in id order.
    pub findings: Vec<QuestFinding>,
}

/// The quests by zone.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QuestReport {
    /// One entry per zone with a quest.
    pub zones: BTreeMap<QuestZone, QuestZoneReport>,
}

impl QuestReport {
    /// Every finding, zone by zone.
    pub fn findings(&self) -> impl Iterator<Item = &QuestFinding> {
        self.zones.values().flat_map(|zone| &zone.findings)
    }
}

/// Who is where in the default levels.
#[derive(Debug, Default)]
struct World {
    /// The NPCs and monsters that stand or spawn, by the base of their zone.
    places: BTreeSet<(NpcId, ZoneBase)>,
    /// The monsters an open level spawns.
    monsters: BTreeSet<NpcId>,
}

impl World {
    fn of(content: &Content) -> Self {
        let mut world = Self::default();
        for level in content.zones.default_levels() {
            let base = ZoneBase::of(level.zone_id);
            let actors = content.npcs.level_actors(&level.level_path);
            for npc in actors.iter().filter_map(|actor| actor.npc_id) {
                world.places.insert((npc, base));
            }
            let events = content.spawns.event_npcs(&level.level_path);
            world.places.extend(events.map(|(_, npc)| (npc, base)));
            let points = content.spawns.for_level(&level.level_path);
            for point in points.iter().filter(|point| spawns(point)) {
                for entry in &point.entries {
                    world.places.insert((entry.npc, base));
                    world.monsters.insert(entry.npc);
                }
            }
        }
        world
    }

    fn has(&self, npc: NpcId, zone: ZoneBase) -> bool {
        if zone == ZoneBase::EVERY_ZONE {
            let every = (npc, ZoneBase(i32::MIN))..=(npc, ZoneBase(i32::MAX));
            self.places.range(every).next().is_some()
        } else {
            self.places.contains(&(npc, zone))
        }
    }
}

/// Whether the zone server spawns the point's timed entries when it starts.
pub(super) fn spawns(point: &SpawnPointDef) -> bool {
    point.is_enabled
        && point.group.is_enabled
        && point.group.is_level_group
        && point.class.phase3_verdict() == ClassVerdict::Spawned
}

impl Content {
    /// The quests by zone, each with everything that stands in its way.
    pub fn quest_report(&self) -> QuestReport {
        let world = World::of(self);
        let mut report = QuestReport::default();
        for quest in self.quests.iter() {
            let is_offered = self.quests.is_offered(quest.id);
            let notices = self.quest_notices(quest, &world);
            let zone = report
                .zones
                .entry(self.quests.zone_of(quest.id))
                .or_default();
            zone.quests += 1;
            zone.offered += usize::from(is_offered);
            if notices.is_empty() {
                zone.clean += 1;
            } else {
                zone.findings.push(QuestFinding {
                    quest: quest.id,
                    key: quest.key.to_string(),
                    is_offered,
                    notices,
                });
            }
        }
        report
    }

    fn quest_notices(&self, quest: &Quest, world: &World) -> Vec<QuestNotice> {
        let mut notices = self
            .quests
            .notices
            .get(&quest.id)
            .cloned()
            .unwrap_or_default();
        self.npc_notices(quest, world, &mut notices);
        for (index, task) in quest.tasks.kill_tasks() {
            if task.hours.is_some() {
                notices.push(QuestNotice::HourWindow { task: index });
            }
            let monsters: Vec<NpcId> = task
                .targets
                .iter()
                .filter_map(|target| match target {
                    KillTarget::Monster(npc) => Some(*npc),
                    KillTarget::LunaskarPlayer | KillTarget::ProteanPlayer => None,
                })
                .collect();
            if monsters.len() < task.targets.len() {
                // A player is a target: the task can always be counted.
                continue;
            }
            let placed: Vec<NpcId> = monsters
                .iter()
                .copied()
                .filter(|npc| world.monsters.contains(npc))
                .collect();
            if placed.is_empty() {
                notices.push(QuestNotice::MonstersMissing {
                    task: index,
                    monsters,
                });
            } else if !placed
                .iter()
                .any(|npc| self.npc_stats.is_combat_ready(*npc))
            {
                notices.push(QuestNotice::MonstersWithoutStats {
                    task: index,
                    monsters: placed,
                });
            }
        }
        notices
    }

    fn npc_notices(&self, quest: &Quest, world: &World, notices: &mut Vec<QuestNotice>) {
        let missing = |places: &[(NpcId, ZoneBase)]| -> Option<Vec<NpcId>> {
            let stands = places.iter().any(|(npc, zone)| world.has(*npc, *zone));
            (!stands).then(|| places.iter().map(|(npc, _)| *npc).collect())
        };
        let zone = self.quests.zone_of(quest.id);
        let starts = self.quests.start_places(quest.id);
        if starts.is_empty() {
            if zone != QuestZone::Wheel {
                notices.push(QuestNotice::NotRegistered);
            }
            return;
        }
        if let Some(npcs) = missing(&starts) {
            notices.push(QuestNotice::StartNpcMissing(npcs));
        }
        if quest.ends_at_other_npc {
            let ends = self.quests.end_places(quest.id);
            if ends.is_empty() {
                notices.push(QuestNotice::NoEndNpc);
            } else if let Some(npcs) = missing(&ends) {
                notices.push(QuestNotice::EndNpcMissing(npcs));
            }
        }
    }
}

impl QuestCatalog {
    /// Where `quest` belongs in the report.
    pub fn zone_of(&self, quest: QuestId) -> QuestZone {
        let mut rows = self.registrations.iter().filter(|row| row.quest == quest);
        rows.find_map(|row| match row.kind {
            RegistrationType::Start => Some(QuestZone::Zone(row.zone)),
            RegistrationType::WheelSolo | RegistrationType::WheelParty => Some(QuestZone::Wheel),
            RegistrationType::End | RegistrationType::CollectionRace => None,
        })
        .unwrap_or(QuestZone::Unregistered)
    }

    /// The places that start `quest`; for a quest that is not offered, the places its disabled
    /// registrations name.
    fn start_places(&self, quest: QuestId) -> Vec<(NpcId, ZoneBase)> {
        let places: Vec<_> = self.offers.start_places(quest).collect();
        if places.is_empty() {
            return self.registered(quest, RegistrationType::Start);
        }
        places
    }

    /// The places that end the delivery `quest`, as [`QuestCatalog::start_places`].
    fn end_places(&self, quest: QuestId) -> Vec<(NpcId, ZoneBase)> {
        let places: Vec<_> = self.offers.end_places(quest).collect();
        if places.is_empty() && !self.is_offered(quest) {
            return self.registered(quest, RegistrationType::End);
        }
        places
    }

    fn registered(&self, quest: QuestId, kind: RegistrationType) -> Vec<(NpcId, ZoneBase)> {
        self.registrations
            .iter()
            .filter(|row| row.quest == quest && row.kind == kind)
            .filter_map(|row| Some((row.npc?, row.zone)))
            .collect()
    }
}

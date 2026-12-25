//! Which quests of the wheel can be done in the zones a server serves. The player cannot choose what the
//! wheel gives, so a quest whose monsters stand only in a closed zone would be a lost spin.

use std::collections::BTreeSet;

use ro_util::{NpcId, QuestId, ZoneId};

use super::report::spawns;
use super::{KillTarget, Quest};
use crate::Content;

impl Content {
    /// The quests the wheel may give to one player or to a party on a server that serves the zones
    /// `serves` names, in id order: those of [`super::QuestCatalog::wheel`] of which every kill task has a
    /// player or a monster that spawns in a served zone among its targets. Not for the tick: it looks
    /// through every spawn point of the served levels, and its answer changes only with the content and
    /// the served zones.
    ///
    /// The quests left out are the caller's to log: a spawn group that is switched off takes its quests
    /// off the wheel, and so does a zone whose entry is closed (Phase 5 Task 5b: only a GM goes in).
    pub fn wheel_quests(&self, party: bool, serves: impl Fn(ZoneId) -> bool) -> Vec<QuestId> {
        let monsters: BTreeSet<NpcId> = self
            .zones
            .default_levels()
            .filter(|level| serves(level.zone_id) && !self.zones.is_entry_closed(level.zone_id))
            .flat_map(|level| self.spawns.for_level(&level.level_path))
            .filter(|point| spawns(point))
            .flat_map(|point| point.entries.iter().map(|entry| entry.npc))
            .collect();
        let can_be_done = |quest: &Quest| {
            quest.tasks.kill_tasks().all(|(_, task)| {
                task.targets.iter().any(|target| match target {
                    KillTarget::Monster(npc) => monsters.contains(npc),
                    KillTarget::LunaskarPlayer | KillTarget::ProteanPlayer => true,
                })
            })
        };
        self.quests
            .wheel(party)
            .iter()
            .copied()
            .filter(|id| self.quests.quest(*id).is_some_and(can_be_done))
            .collect()
    }
}

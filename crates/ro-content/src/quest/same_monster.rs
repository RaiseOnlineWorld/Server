//! Monsters the quests name by a template that stands in no level, and the template that stands there
//! instead. One row per monster, so every kill task that names the first counts the second as well; no
//! quest is named here.

use ro_util::NpcId;

use super::{KillTarget, Quest, QuestTasks};
use crate::npc::NpcTable;

/// The template a quest names, and the one the level places (`guessed`).
///
/// Frost Fist and Fire Fist: 20112 and 20113 have no level in the client's monster table, 30009 and 30014
/// stand on the floors 4 and 5 of Narun Tower under the same names (`docs/phase-5/re-peer-answers.md`,
/// R20). The names are the evidence. The `SSID` the note rests on is not: 339 of the 1,104 rows of
/// build 2026-12-04 hold the same 8916 (`docs/data/tables/npc_template.md`, `ssid`).
pub(super) const PLACED_AS: [(NpcId, NpcId); 2] =
    [(NpcId(20112), NpcId(30009)), (NpcId(20113), NpcId(30014))];

/// Adds to each kill task of `quest` the placed template of every monster it names by the other one, if
/// the content has it. The targets the data names stay, in their order.
pub(super) fn add_placed(quest: &mut Quest, npcs: &NpcTable) {
    let QuestTasks::Kill(tasks) = &mut quest.tasks else {
        return;
    };
    for task in tasks {
        for (named, placed) in PLACED_AS {
            let placed_target = KillTarget::Monster(placed);
            if task.targets.contains(&KillTarget::Monster(named))
                && !task.targets.contains(&placed_target)
                && npcs.template(placed).is_some()
            {
                task.targets.push(placed_target);
            }
        }
    }
}

//! What a quest script may read of its player (Phase 5 Task 9a, [`super::script::QuestContext`]): copies made
//! before the call, for every hook alike.

use ro_content::quest::{Quest, QuestCatalog, QuestTasks, TaskIndex};
use ro_util::{ItemId, QuestId};

use super::log::QuestLog;
use super::script::{QuestContext, QuestNeeds, ScriptQuestState};
use crate::item::Container;
use crate::player::Player;

/// The context of a call for `quest`: what the quest's own data names and what its script `needs` besides.
pub fn script_context(
    player: &Player,
    quest: &Quest,
    needs: Option<&QuestNeeds>,
    catalog: &QuestCatalog,
) -> QuestContext {
    let brought = quest.tasks.bring_tasks().iter().map(|task| task.item);
    let given = quest.rewards.items.iter().map(|reward| reward.item);
    let needed = needs.into_iter().flat_map(|needs| &needs.items).copied();
    let mut items: Vec<ItemId> = brought.chain(given).chain(needed).collect();
    items.sort_unstable();
    items.dedup();

    let previous = quest.previous.map(|previous| previous.quest);
    let needed = needs.into_iter().flat_map(|needs| &needs.quests).copied();
    let mut quests: Vec<QuestId> = [quest.id]
        .into_iter()
        .chain(previous)
        .chain(needed)
        .collect();
    quests.sort_unstable();
    quests.dedup();

    let log = &player.quests;
    let count = match &quest.tasks {
        QuestTasks::Kill(tasks) => tasks.len(),
        QuestTasks::Bring(tasks) => tasks.len(),
    };
    let counters = log.get(quest.id).map(|accepted| accepted.tasks);
    let counter = |task: TaskIndex| {
        counters
            .and_then(|counters| counters.get(usize::from(task.0)).copied())
            .unwrap_or(0)
    };
    QuestContext {
        level: player.level,
        class: player.class,
        nation: player.nation,
        items: items
            .into_iter()
            .map(|item| (item, carried(player, item)))
            .collect(),
        quests: quests
            .into_iter()
            .map(|id| (id, state_of(log, id, catalog)))
            .collect(),
        tasks: u8::try_from(count).unwrap_or(u8::MAX),
        progress: quest
            .tasks
            .kill_tasks()
            .map(|(task, _)| (task, counter(task)))
            .collect(),
    }
}

/// The pieces of `item` in the inventory.
fn carried(player: &Player, item: ItemId) -> u32 {
    player
        .inventory
        .iter(Container::Inventory)
        .filter(|(_, held)| held.item == item)
        .fold(0, |sum, (_, held)| sum.saturating_add(held.amount))
}

/// The state of the quest `id`. Finished is what the accept rules call finished, so the copy of the other
/// nation counts; accepted is the quest itself.
fn state_of(log: &QuestLog, id: QuestId, catalog: &QuestCatalog) -> ScriptQuestState {
    if log.get(id).is_some() {
        return ScriptQuestState::Accepted;
    }
    let is_finished = match catalog.quest(id) {
        Some(quest) => log.has_finished(quest),
        // A quest this build does not have any more.
        None => log.completed().any(|finished| finished.quest == id),
    };
    if is_finished {
        ScriptQuestState::Completed
    } else {
        ScriptQuestState::None
    }
}

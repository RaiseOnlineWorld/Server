//! The chains of previous quests. A quest waits for the **hash** of its previous quest, and a player
//! can only finish quests of their own nation, so the chains are followed per nation and by hash, as
//! the client does, not along the quest numbers: five quests of build 2026-12-04 name the copy of the
//! other nation.

use std::collections::{BTreeMap, BTreeSet};

use ro_util::{QuestHash, QuestId};

use super::registration::Offers;
use super::{BrokenQuest, Quest, QuestNotice, QuestProblem};
use crate::Nation;

/// The nations of players.
const NATIONS: [Nation; 2] = [Nation::Karus, Nation::Elmorad];

/// The quests a player of `nation` can come to when only the quests that `counts` accepts exist.
fn reachable(
    quests: &BTreeMap<QuestId, Quest>,
    nation: Nation,
    counts: impl Fn(&Quest) -> bool,
) -> BTreeSet<QuestId> {
    let mut reached = BTreeSet::new();
    let mut finished: BTreeSet<QuestHash> = BTreeSet::new();
    let mut waiting: Vec<&Quest> = quests
        .values()
        .filter(|quest| quest.is_for(nation) && counts(quest))
        .collect();
    loop {
        let before = waiting.len();
        waiting.retain(|quest| {
            let is_free = quest
                .previous
                .is_none_or(|previous| previous.hash.is_some_and(|hash| finished.contains(&hash)));
            if is_free {
                reached.insert(quest.id);
                finished.insert(quest.hash);
            }
            !is_free
        });
        if waiting.len() == before {
            return reached;
        }
    }
}

/// The circle that `start` waits for, closed by its first quest; `None` when the chain ends at a
/// previous quest that no player of `nation` can take. `start` must not be reachable.
fn circle(
    quests: &BTreeMap<QuestId, Quest>,
    nation: Nation,
    start: &Quest,
) -> Option<Vec<QuestId>> {
    let mut path = vec![start.id];
    let mut current = start;
    loop {
        let wanted = current.previous?.hash?;
        current = quests
            .values()
            .find(|quest| quest.hash == wanted && quest.is_for(nation))?;
        let first = path.iter().position(|id| *id == current.id);
        path.push(current.id);
        if let Some(first) = first {
            return Some(path.split_off(first));
        }
    }
}

/// Every quest that waits for a circle of previous quests.
pub(super) fn circles(quests: &BTreeMap<QuestId, Quest>) -> Vec<BrokenQuest> {
    let mut found: BTreeMap<QuestId, Vec<QuestId>> = BTreeMap::new();
    for nation in NATIONS {
        let reached = reachable(quests, nation, |_| true);
        for quest in quests.values() {
            if quest.is_for(nation)
                && !reached.contains(&quest.id)
                && let Some(circle) = circle(quests, nation, quest)
            {
                found.entry(quest.id).or_insert(circle);
            }
        }
    }
    found
        .into_iter()
        .filter_map(|(id, circle)| {
            Some(BrokenQuest {
                quest: id,
                key: quests.get(&id)?.key.to_string(),
                problem: QuestProblem::Circle(circle),
            })
        })
        .collect()
}

/// The quests a nation can never take because of the quests before them: one of those is gone or
/// belongs to the other nation, or, for a quest that is offered, is not offered itself.
pub(super) fn notices(
    quests: &BTreeMap<QuestId, Quest>,
    offers: &Offers,
) -> Vec<(QuestId, QuestNotice)> {
    let mut notices = Vec::new();
    for nation in NATIONS {
        let reached = reachable(quests, nation, |_| true);
        let offered = reachable(quests, nation, |quest| offers.is_offered(quest.id));
        for quest in quests.values().filter(|quest| quest.is_for(nation)) {
            let Some(previous) = quest.previous else {
                continue;
            };
            let previous = previous.quest;
            if !reached.contains(&quest.id) {
                notices.push((quest.id, QuestNotice::NoPrevious { previous, nation }));
            } else if offers.is_offered(quest.id) && !offered.contains(&quest.id) {
                let notice = QuestNotice::PreviousNotOffered { previous, nation };
                notices.push((quest.id, notice));
            }
        }
    }
    notices
}

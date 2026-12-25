//! A GM's operation on the quests of a player (Phase 5 Task 17, [`crate::gm::QuestOrder`]; apply phase).
//!
//! **The reset** takes every quest of the player out, accepted and finished ones, in one job: with the hashes
//! of the daily reset it is the only way a finished quest can be done again (K228 (1)). It is refused while
//! an accept, a turn-in or another reset is under way. Points of a finished quest that no save holds yet come
//! first: the reset is accepted, a save is asked for, and the quests go as soon as it is confirmed, usually
//! within a second. A player who leaves in that second keeps its quests; the log says that the reset waited.

use std::sync::Arc;

use ro_db::QuestChange;

use super::Instance;
use crate::gm::{GmRefusal, GmReply, QuestOrder};
use crate::unit::PlayerId;

impl Instance {
    /// Carries out `order` on the quests of player `id`.
    pub(super) fn gm_quests(&mut self, id: PlayerId, order: QuestOrder) -> GmReply {
        let Some(placed) = self.players.get(id) else {
            return GmReply::NotHere;
        };
        if placed.is_leaving() || placed.transfer_pending() {
            return GmReply::Refused(GmRefusal::Busy);
        }
        match order {
            QuestOrder::FillCounters => self.fill_quest_counters(id),
            QuestOrder::Reset => self.order_quest_reset(id),
        }
    }

    /// Every kill task of every accepted quest is done (how far the operation raises them is `guessed`). A
    /// quest being turned in is full already.
    fn fill_quest_counters(&mut self, id: PlayerId) -> GmReply {
        let content = Arc::clone(&self.session.content);
        let Some(placed) = self.players.get(id) else {
            return GmReply::NotHere;
        };
        let log = &placed.player.quests;
        let accepted: Vec<_> = log.accepted().iter().map(|quest| quest.quest).collect();
        for quest in accepted
            .into_iter()
            .filter_map(|id| content.quests.quest(id))
        {
            let mut is_changed = false;
            for (task, asked) in quest.tasks.kill_tasks() {
                is_changed |= self.raise_counter(id, quest, task, asked.kills);
            }
            if is_changed {
                self.tell_quest_entry(id, quest.id);
            }
        }
        GmReply::Done
    }

    fn order_quest_reset(&mut self, id: PlayerId) -> GmReply {
        let Some(placed) = self.players.get_mut(id) else {
            return GmReply::NotHere;
        };
        if placed.player.quests.is_busy() {
            return GmReply::Refused(GmRefusal::Busy);
        }
        placed.is_quest_reset_ordered = true;
        self.ordered_quest_reset(id);
        let waits = self
            .players
            .get(id)
            .filter(|placed| placed.is_quest_reset_ordered);
        if let Some(placed) = waits {
            tracing::info!(
                character_id = placed.player.character.0,
                "GM: the quest reset waits until the points of a finished quest are saved"
            );
            self.save_progression(id);
        }
        GmReply::Done
    }

    /// Starts the reset a GM ordered for player `id`, if one waits and nothing holds a quest any more.
    pub(super) fn ordered_quest_reset(&mut self, id: PlayerId) {
        let Some(placed) = self
            .players
            .get_mut(id)
            .filter(|placed| placed.is_quest_reset_ordered)
        else {
            return;
        };
        let log = &mut placed.player.quests;
        let plan = log.begin_reset(|_, _| true);
        if plan.waiting > 0 {
            log.reset_released(&plan.quests);
            return;
        }
        placed.is_quest_reset_ordered = false;
        if plan.quests.is_empty() {
            return;
        }
        if !self.queue_quest_job(id, QuestChange::Reset(plan.quests.clone()), false)
            && let Some(placed) = self.players.get_mut(id)
        {
            placed.player.quests.reset_released(&plan.quests);
            placed.is_quest_reset_ordered = true;
        }
    }
}

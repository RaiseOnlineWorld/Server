//! The quest history in the running instance (K388, P9-356, [`crate::quest::history`]): an accept or an abandon
//! that the apply phase carried out is handed to the server's writer without waiting (R-ARCH-1).

use ro_protocol::enums::QuestLogEvent;
use ro_util::{NpcId, QuestId};
use tokio::sync::mpsc;

use super::Instance;
use crate::quest::history::QuestHistoryEntry;
use crate::unit::PlayerId;

impl Instance {
    /// From now on every accept and abandon of a quest goes to `log` (the server's writer of `game.quest_log`).
    /// Without it nothing is written. Before the instance runs.
    pub fn set_quest_history(&mut self, log: mpsc::Sender<QuestHistoryEntry>) {
        self.quest_history = Some(log);
    }

    /// Apply phase: player `id` accepted (given by `npc`) or abandoned `quest`. Never waits; a full or closed
    /// queue loses the line, which is logged.
    pub(super) fn note_quest_history(
        &self,
        id: PlayerId,
        quest: QuestId,
        event: QuestLogEvent,
        npc: Option<NpcId>,
    ) {
        let Some(log) = &self.quest_history else {
            return;
        };
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let entry = QuestHistoryEntry {
            character: placed.player.character,
            quest,
            event,
            npc,
            zone: self.def.zone,
            at_ms: self.clock.unix_millis(),
        };
        if log.try_send(entry).is_err() {
            tracing::error!(
                character_id = entry.character.0,
                quest_id = quest.0,
                "not written to the quest history: the queue is full or closed"
            );
        }
    }
}

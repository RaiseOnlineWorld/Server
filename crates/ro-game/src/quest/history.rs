//! The durable quest history (K388, P9-356; `docs/data/tables/quest_log.md`): the two events the client logs with
//! `Quest.QuestCancelAndAddLog` (type 1 at an accept, with the NPC that gave the quest; type 2 at an abandon,
//! `docs/phase-5/re-quests.md` R10 (b)). The instance hands each event over in the apply phase that takes the
//! quest into the player's log or out of it, never for a refused request, and never waits: one task of the server
//! writes the rows of `game.quest_log`.

use ro_protocol::enums::QuestLogEvent;
use ro_util::{CharacterId, NpcId, QuestId, ZoneId};

/// One accept or abandon, as the server writes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuestHistoryEntry {
    /// The character.
    pub character: CharacterId,
    /// The quest.
    pub quest: QuestId,
    /// Accepted or abandoned.
    pub event: QuestLogEvent,
    /// The NPC that gave the quest, for an accept; `None` for an abandon and for an accept without an NPC.
    pub npc: Option<NpcId>,
    /// The zone of the instance.
    pub zone: ZoneId,
    /// The server's wall clock at the event, in Unix milliseconds (injected clock, R-ARCH-8).
    pub at_ms: i64,
}

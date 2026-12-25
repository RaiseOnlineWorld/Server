//! A GM's operation on the quests of a character (Phase 5 Task 17): `Server_GmQuestOperation(strPlayerName,
//! OpType)`. The client's panel has no body for it, only the enum `EQuestOperationType` (`re-quests.md`,
//! R10), so what the operations do in detail is ours; the character's instance does it
//! (`instance::quest_gm`).

use ro_protocol::enums::EQuestOperationType;

use super::GmError;

/// What a GM does with the quests of a character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuestOrder {
    /// `UpdateKillCounters`: the kill counters of the accepted quests become full (`guessed`: the client says
    /// only that the counters are updated).
    FillCounters,
    /// `ResetQuests`: the accepted and the finished quests are gone.
    Reset,
}

impl QuestOrder {
    /// The order `operation` asks for.
    ///
    /// # Errors
    /// [`GmError::OutOfRange`] for `None`, which is no operation.
    pub const fn of(operation: EQuestOperationType) -> Result<Self, GmError> {
        match operation {
            EQuestOperationType::UpdateKillCounters => Ok(Self::FillCounters),
            EQuestOperationType::ResetQuests => Ok(Self::Reset),
            EQuestOperationType::None => Err(GmError::OutOfRange("quest operation")),
        }
    }

    /// The order's name, for the logs.
    pub const fn name(self) -> &'static str {
        match self {
            Self::FillCounters => "quest_fill_counters",
            Self::Reset => "quest_reset",
        }
    }
}

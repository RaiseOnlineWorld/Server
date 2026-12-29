//! Quests: the rules over the data of `ro_content::quest` (Phase 5).
//!
//! [`log`] is the quest log of a player: what is accepted, what was finished, and what of it the
//! database does not hold yet. [`rules`] says who may take which quest. [`script`] is the border to the
//! quest scripts: what the instance asks a script and what a script may answer; [`context`] is what a script
//! reads. [`delivery`] is the items of an accept, [`turn_in`] what a finished quest takes and gives,
//! [`wheel`] the quests a player spins for. [`progress`] says which quests a kill counts for, [`schedule`]
//! when a quest runs out, comes again or is reset, [`slot_teleport`] is the paid way to the monsters of a
//! task. [`wire`] writes the quest records. [`skill`] is the skill quests: a skill opened with its book.
//! [`unlocks`] is the set of the skills opened so far and which of them are open now.

pub mod context;
pub mod delivery;
pub mod history;
mod items;
pub mod log;
pub mod progress;
pub mod rules;
pub mod schedule;
pub mod script;
pub mod skill;
pub mod slot_teleport;
pub mod turn_in;
pub mod unlocks;
pub mod wheel;
pub mod wire;

use ro_protocol::enums::EQuestSystemType;
use ro_protocol::ue::ObjectRef;
use ro_util::{Gold, ItemId, QuestId};

/// A quest request of a player's client. The references are the client's, never trusted.
#[derive(Debug, Clone, PartialEq)]
pub enum QuestRpc {
    /// `AcceptQuest(Quest, QuestNpc)`.
    Accept {
        /// The quest's asset.
        quest: Option<ObjectRef>,
        /// The NPC that offers it.
        npc: Option<ObjectRef>,
    },
    /// `Server_TeleportQuestSlot(QuestData, QuestIndex, MonsterId)`.
    TeleportToSlot {
        /// The quest's asset.
        quest: Option<ObjectRef>,
        /// The place of the task in its list.
        task: i32,
        /// The monster chosen; 0 for a task that brings items.
        monster: i32,
    },
    /// `ServerGiveQuest(Quest)`: the player gives the quest up; the name is misleading.
    Abandon {
        /// The quest's asset.
        quest: Option<ObjectRef>,
    },
    /// `TurnInQuest(Quest, RewardIndex, QuestNpc, IsRemote)`.
    TurnIn {
        /// The quest's asset.
        quest: Option<ObjectRef>,
        /// The place of the chosen reward; the engine leaves a 0 out.
        reward: i32,
        /// The NPC; `None` when the request is made from afar (`IsRemote`), which names none.
        npc: Option<ObjectRef>,
        /// `IsRemote`.
        is_remote: bool,
    },
    /// `Server_CanSpinRandomDynamicQuest(QuestSystemType)`: may the wheel be opened.
    CanSpin {
        /// The quest system; the window sends the wheel's.
        system: EQuestSystemType,
    },
    /// `Server_GetRandomDynamicQuest(bIsParty, QuestSystemType)`: a spin.
    Spin {
        /// A quest for a party.
        is_party: bool,
        /// The quest system, as in [`Self::CanSpin`].
        system: EQuestSystemType,
    },
}

/// What the client and the scripts still get once the transaction of an accept or a turn-in committed
/// ([`crate::item::TxnNotice::Quest`]). What the log takes over is in the transaction itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestNotice {
    /// The quest.
    pub quest: QuestId,
    /// The client gets the items of a turn-in as picked up, those of an accept not.
    pub is_turn_in: bool,
    /// The kinds of items it takes: their slots lose pieces, every other changed slot gains.
    pub taken: Vec<ItemId>,
    /// The gold it gives; told after the quest's own record.
    pub gold: Gold,
    /// `GoldCarryCap`.
    pub cap: Gold,
    /// What the script asked for: progress and texts are carried out after the commit.
    pub actions: Vec<script::QuestAction>,
    /// The quest has experience, and the client's switch refused it ([`turn_in`]).
    pub is_experience_off: bool,
    /// The NPC that gave an accepted quest, for the quest history (K388); `None` for a turn-in.
    pub npc: Option<ro_util::NpcId>,
}

/// A quest effect of the instance (R-ARCH-2). The later tasks of the phase add their cases.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuestEffect {
    /// The rules and the quest's script agreed. Apply asks the rules once more, takes the quest into the
    /// list and carries out what the script asked for besides.
    Accept {
        /// The quest.
        quest: QuestId,
        /// Where it was asked for.
        place: rules::AcceptPlace,
        /// The requests of the script.
        actions: Vec<script::QuestAction>,
    },
    /// The player gives the quest up (`ServerGiveQuest`).
    Abandon {
        /// The quest.
        quest: QuestId,
    },
}

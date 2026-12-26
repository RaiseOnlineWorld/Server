//! The border between the instance and the quest scripts (K214 (1), spec section 12).
//!
//! The instance knows only [`QuestScripts`]; `ro-script` implements it with Luau and
//! [`DataOnlyScripts`] answers without any script. Every accept and every turn-in goes through the
//! quest's Lua entry: `quest.simple` hands the quest over to the data-driven Rust function by answering
//! [`ScriptAnswer::Standard`]. Kills are counted without Lua.
//!
//! A script never changes state (R-ARCH-11): it reads the copies in a [`QuestContext`] and answers with
//! a [`ScriptAnswer`], whose [`QuestAction`]s the apply phase checks again and carries out.

use ro_content::quest::TaskIndex;
use ro_content::{Nation, PlayerClass};
use ro_util::{ItemId, QuestId};

/// The moment of a quest at which a script may speak.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum QuestHook {
    /// After every Rust check of an accept has passed. The script can only refuse.
    CanAccept,
    /// While the transaction of an accept is planned. Every quest passes here.
    Accepted,
    /// After a kill was credited to the quest. The credit never waits for the script.
    Killed,
    /// Before the tasks of a turn-in are checked; every other check has passed. The script can refuse,
    /// or waive a task.
    CanTurnIn,
    /// While the transaction of a turn-in is planned; every check has passed. Every quest passes here.
    TurnedIn,
}

impl QuestHook {
    /// Every hook, in the order a quest meets them.
    pub const ALL: [Self; 5] = [
        Self::CanAccept,
        Self::Accepted,
        Self::Killed,
        Self::CanTurnIn,
        Self::TurnedIn,
    ];
}

/// The state of a quest as a script sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptQuestState {
    /// Neither accepted nor completed.
    None,
    /// In the accepted list.
    Accepted,
    /// In the completed list and not accepted again.
    Completed,
}

/// What a script asks about besides what the quest's own data names; declared in its file, so the
/// instance can copy the values before the call.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QuestNeeds {
    /// Items whose count goes into [`QuestContext::items`].
    pub items: Vec<ItemId>,
    /// Quests whose state goes into [`QuestContext::quests`].
    pub quests: Vec<QuestId>,
}

/// The copies a script reads. A question about an item or a quest that is not listed here is a script
/// error, so the instance lists what the data names **and** what [`QuestScripts::needs`] adds.
#[derive(Debug, Clone, PartialEq)]
pub struct QuestContext {
    /// The player's level.
    pub level: i32,
    /// The player's class.
    pub class: PlayerClass,
    /// The player's nation.
    pub nation: Nation,
    /// How many of each item the inventory holds: the quest's bring and reward items and the declared
    /// ones, each listed even when the count is 0.
    pub items: Vec<(ItemId, u32)>,
    /// The state of the quest itself, of its lock quest and of the declared quests, each listed even
    /// when it is [`ScriptQuestState::None`].
    pub quests: Vec<(QuestId, ScriptQuestState)>,
    /// How many tasks the quest has, kill or bring.
    pub tasks: u8,
    /// The counter of each kill task, after the credit in [`QuestHook::Killed`]; empty for a quest
    /// that wants items.
    pub progress: Vec<(TaskIndex, i32)>,
}

/// What a script asks the server to do. The apply phase checks every number again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuestAction {
    /// Give an item in the transaction of the accept or the turn-in; if it does not fit, that
    /// transaction is refused as a whole. At an accept the rule of the delivery items holds: it is given
    /// only when the player holds none, and bound, so that abandoning and accepting again earns nothing.
    GiveItem {
        /// An item of the catalog.
        item: ItemId,
        /// At least 1.
        count: u32,
    },
    /// Take an item in the same transaction; if the player holds fewer, it is refused as a whole.
    TakeItem {
        /// An item of the catalog.
        item: ItemId,
        /// At least 1.
        count: u32,
    },
    /// Count a task of this turn-in as done and take nothing for it. Only from [`QuestHook::CanTurnIn`].
    WaiveTask {
        /// A task of this quest.
        task: TaskIndex,
    },
    /// Raise the counter of a kill task; it stops at its target.
    AddProgress {
        /// A kill task of this quest.
        task: TaskIndex,
        /// At least 1.
        amount: i32,
    },
    /// A system message to the player.
    Say(String),
}

/// What a script answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScriptAnswer {
    /// Do what the data says (the standard accept or turn-in), and these requests with it, in the order
    /// the script made them. For a plain quest the list is empty.
    Standard(Vec<QuestAction>),
    /// The quest is not accepted or not turned in; the text tells the player why. Only from
    /// [`QuestHook::CanAccept`] and [`QuestHook::CanTurnIn`].
    Refuse(String),
}

/// Why a script gave no answer. The request is refused; a kill is credited all the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum QuestScriptError {
    /// No script registers the quest.
    #[error("no script registers the quest")]
    Missing,
    /// The script failed (it was logged where it failed) or its host is being rebuilt.
    #[error("the quest script failed")]
    Failed,
    /// The script time of this tick is used up: ask again in the next tick.
    #[error("the script time of this tick is used up")]
    OverBudget,
}

/// Builds a fresh script host after an error that left the old one unusable. It takes too long for a
/// tick: the instance runs it on `spawn_blocking` and swaps the result in at the start of a tick.
/// `None` when the build failed.
pub type ScriptRebuild = Box<dyn FnOnce() -> Option<Box<dyn QuestScripts>> + Send>;

/// Where an instance hears that the server uses newer scripts (`reloadlua`, Phase 5 Task 12b).
pub trait ScriptFeed: Send {
    /// The build of a host over the newest scripts, once each time they changed; `None` while the instance
    /// has them already. The instance asks at the start of every tick, so this neither waits nor works;
    /// it runs the build as a [`ScriptRebuild`].
    fn newer(&mut self) -> Option<ScriptRebuild>;
}

/// The scripts an instance starts with, and where it hears of newer ones.
pub struct FollowedScripts {
    /// The host over the scripts in use now.
    pub scripts: Box<dyn QuestScripts>,
    /// Knows which scripts `scripts` was made from, so nothing between the two is missed.
    pub feed: Box<dyn ScriptFeed>,
}

/// The quest scripts of one instance.
pub trait QuestScripts: Send {
    /// A new tick starts: the script time of the tick is available again.
    fn begin_tick(&mut self);

    /// Whether the instance must [`call`](Self::call) at `hook`: always at [`QuestHook::Accepted`] and
    /// [`QuestHook::TurnedIn`], at the others only when the quest's script has that hook. When `false`,
    /// the answer is an empty [`ScriptAnswer::Standard`] and no context is needed.
    fn handles(&self, quest: QuestId, hook: QuestHook) -> bool;

    /// What the [`QuestContext`] of this quest must hold besides what its data names; `None` when the
    /// script declares nothing.
    fn needs(&self, quest: QuestId) -> Option<&QuestNeeds>;

    /// Whether `calls` further calls still fit into the script time of this tick. An accept and a turn-in
    /// ask it for all their hooks before the first one, so a request that has to wait asks no hook twice
    /// ("every turn-in asks the script once"). Without a budget there is always room.
    fn has_room(&self, _calls: u64) -> bool {
        true
    }

    /// Asks the script.
    ///
    /// # Errors
    /// [`QuestScriptError`]; nothing the script asked for before it failed is kept.
    fn call(
        &mut self,
        hook: QuestHook,
        quest: QuestId,
        context: &QuestContext,
    ) -> Result<ScriptAnswer, QuestScriptError>;

    /// The work that replaces this host, once after an error made it unusable. The instance asks after
    /// a [`QuestScriptError::Failed`].
    fn take_rebuild(&mut self) -> Option<ScriptRebuild> {
        None
    }
}

/// No scripts at all: every quest runs from its data.
#[derive(Debug, Clone, Copy, Default)]
pub struct DataOnlyScripts;

impl QuestScripts for DataOnlyScripts {
    fn begin_tick(&mut self) {}

    fn handles(&self, _quest: QuestId, _hook: QuestHook) -> bool {
        false
    }

    fn needs(&self, _quest: QuestId) -> Option<&QuestNeeds> {
        None
    }

    fn call(
        &mut self,
        _hook: QuestHook,
        _quest: QuestId,
        _context: &QuestContext,
    ) -> Result<ScriptAnswer, QuestScriptError> {
        Ok(ScriptAnswer::Standard(Vec::new()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_only_scripts_leave_everything_to_the_data() {
        let mut scripts: Box<dyn QuestScripts> = Box::new(DataOnlyScripts);
        let context = QuestContext {
            level: 1,
            class: PlayerClass::Warrior,
            nation: Nation::Karus,
            items: Vec::new(),
            quests: Vec::new(),
            tasks: 0,
            progress: Vec::new(),
        };
        scripts.begin_tick();
        for hook in QuestHook::ALL {
            assert!(!scripts.handles(QuestId(1), hook));
            assert_eq!(
                scripts.call(hook, QuestId(1), &context),
                Ok(ScriptAnswer::Standard(Vec::new()))
            );
        }
        assert!(scripts.needs(QuestId(1)).is_none());
        assert!(scripts.take_rebuild().is_none());
    }
}

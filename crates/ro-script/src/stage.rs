//! What the functions of the scripts work on at the moment: the VM's functions are made once, the call
//! they serve changes.

use std::sync::{Mutex, MutexGuard, PoisonError};

use mlua::Function;
use ro_game::quest::script::QuestHook;
use ro_util::ItemId;

use crate::api::HookRun;

/// The hooks a script defines.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct HookSet(u8);

impl HookSet {
    const fn bit(hook: QuestHook) -> u8 {
        match hook {
            QuestHook::CanAccept => 1,
            QuestHook::Accepted => 1 << 1,
            QuestHook::Killed => 1 << 2,
            QuestHook::CanTurnIn => 1 << 3,
            QuestHook::TurnedIn => 1 << 4,
        }
    }

    pub(crate) fn insert(&mut self, hook: QuestHook) {
        self.0 |= Self::bit(hook);
    }

    pub(crate) const fn contains(self, hook: QuestHook) -> bool {
        self.0 & Self::bit(hook) != 0
    }

    pub(crate) const fn is_empty(self) -> bool {
        self.0 == 0
    }
}

/// One `quest.simple` or `quest.define` of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Registration {
    pub(crate) key: String,
    /// `None` for a plain quest.
    pub(crate) special: Option<Definition>,
}

/// What `quest.define` declared.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Definition {
    pub(crate) hooks: HookSet,
    pub(crate) items: Vec<ItemId>,
    pub(crate) quests: Vec<String>,
}

/// The work in progress.
#[derive(Default)]
pub(crate) enum Stage {
    /// None.
    #[default]
    Idle,
    /// A file is loaded: its registrations are collected.
    Registering(Vec<Registration>),
    /// A quest's file runs again for one quest: `quest.simple` or `quest.define` of that quest hands it
    /// over to the data.
    Entering {
        key: String,
        hook: QuestHook,
        /// The entry of the quest was reached.
        handed_over: bool,
        /// Its function for the hook, if it has one.
        found: Option<Function>,
    },
    /// A hook runs.
    Running(HookRun),
}

/// The stage of one VM: of its quest scripts, or of its event scripts. The lock is never contended (the VM and its host live in one task) and never
/// held while Lua runs.
#[derive(Default)]
pub(crate) struct StageCell<S = Stage>(Mutex<S>);

impl<S> StageCell<S> {
    pub(crate) fn lock(&self) -> MutexGuard<'_, S> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Starts `stage` and returns the one before.
    pub(crate) fn replace(&self, stage: S) -> S {
        std::mem::replace(&mut *self.lock(), stage)
    }
}

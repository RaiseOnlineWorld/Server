//! The script host of one instance: [`LuaScripts`] implements `QuestScripts`.

use std::sync::Arc;
use std::time::Duration;

use ro_game::quest::script::{
    QuestAction, QuestContext, QuestHook, QuestNeeds, QuestScriptError, QuestScripts, ScriptAnswer,
    ScriptRebuild,
};
use ro_util::{Clock, QuestId};

use crate::api::{ApiError, HookRun, hook_name};
use crate::error::{FailureKind, ScriptError};
use crate::index::QuestIndex;
use crate::limits::ScriptLimits;
use crate::loader::{QuestEntry, ScriptSet, ScriptSources};
use crate::report::Reporter;
use crate::stage::{Stage, StageCell};
use crate::vm::{RunBudget, Vm};

/// Whether the VM can be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Health {
    Good,
    /// It ran out of memory; nobody has taken the rebuild yet.
    Damaged,
    /// The rebuild is under way.
    Rebuilding,
}

/// The quest scripts of one instance: the shared [`ScriptSet`] and a VM of its own.
pub struct LuaScripts {
    set: Arc<ScriptSet>,
    vm: Vm,
    stage: Arc<StageCell>,
    clock: Arc<dyn Clock>,
    tick_steps: u64,
    tick_time: Duration,
    health: Health,
    reporter: Reporter,
}

impl LuaScripts {
    /// The host of one instance over a loaded set. It opens a VM (well under a millisecond, but not work
    /// for a tick).
    ///
    /// # Errors
    /// [`ScriptError::Host`] when the VM cannot be set up.
    pub fn new(set: Arc<ScriptSet>, clock: Arc<dyn Clock>) -> Result<Self, ScriptError> {
        let stage = Arc::new(StageCell::default());
        let vm = Vm::new(set.limits.vm_bytes, Arc::clone(&clock), &stage)
            .map_err(|error| ScriptError::Host(error.to_string()))?;
        Ok(Self {
            set,
            vm,
            stage,
            clock,
            tick_steps: 0,
            tick_time: Duration::ZERO,
            health: Health::Good,
            reporter: Reporter::default(),
        })
    }

    /// [`ScriptSet::compile`] and [`Self::new`] in one, for a single instance.
    ///
    /// # Errors
    /// Those of both.
    pub fn build(
        sources: &ScriptSources,
        index: QuestIndex,
        limits: ScriptLimits,
        clock: Arc<dyn Clock>,
    ) -> Result<Self, ScriptError> {
        let set = ScriptSet::compile(sources, index, limits, Arc::clone(&clock))?;
        Self::new(set, clock)
    }

    /// Runs the quest's file and, if it has one, its function for `hook`.
    fn enter(
        &mut self,
        set: &ScriptSet,
        entry: &QuestEntry,
        hook: QuestHook,
        context: &QuestContext,
    ) -> Result<ScriptAnswer, QuestScriptError> {
        let Some(file) = set.files.get(entry.file) else {
            return Err(QuestScriptError::Missing);
        };
        let limits = &set.limits;
        let budget = RunBudget {
            steps: limits.call_steps,
            backstop: limits.call_backstop,
            bytes: limits.call_bytes,
        };
        self.stage.replace(Stage::Entering {
            key: entry.key.clone(),
            hook,
            handed_over: false,
            found: None,
        });
        let stage = &self.stage;
        let (used, result) = self.vm.run(&file.path, budget, |vm| {
            vm.execute(&file.path, &file.bytecode)?;
            let Stage::Entering {
                handed_over: true,
                found,
                ..
            } = stage.replace(Stage::Idle)
            else {
                return Err(mlua::Error::external(ApiError::NoEntry(entry.key.clone())));
            };
            let Some(function) = found else {
                return Ok(());
            };
            stage.replace(Stage::Running(HookRun {
                hook,
                context: context.clone(),
                index: Arc::clone(&set.index),
                actions: Vec::new(),
                refusal: None,
                cost_left: limits.call_cost,
                most_actions: limits.call_actions,
            }));
            function.call::<()>(vm.context())
        });
        self.tick_steps = self.tick_steps.saturating_add(used.steps);
        self.tick_time = self.tick_time.saturating_add(used.time);
        // Whatever happened, nothing of this player stays behind.
        let ended = self.stage.replace(Stage::Idle);

        if let Err(failure) = result {
            if failure.kind == FailureKind::Memory {
                self.health = Health::Damaged;
            }
            let place = (entry.file, file.path.as_str());
            let now = self.clock.now();
            self.reporter
                .failed(now, place, &entry.key, hook_name(hook), &failure);
            return Err(QuestScriptError::Failed);
        }
        Ok(match ended {
            Stage::Running(HookRun {
                refusal: Some(text),
                ..
            }) => ScriptAnswer::Refuse(text),
            Stage::Running(run) => ScriptAnswer::Standard(run.actions),
            _ => ScriptAnswer::Standard(Vec::new()),
        })
    }
}

impl QuestScripts for LuaScripts {
    fn begin_tick(&mut self) {
        self.tick_steps = 0;
        self.tick_time = Duration::ZERO;
    }

    fn handles(&self, quest: QuestId, hook: QuestHook) -> bool {
        // Every accept and every turn-in goes through the quest's entry (K214 (1)).
        if matches!(hook, QuestHook::Accepted | QuestHook::TurnedIn) {
            return true;
        }
        self.set
            .entries
            .get(&quest)
            .and_then(|entry| entry.special.as_ref())
            .is_some_and(|special| special.hooks.contains(hook))
    }

    fn needs(&self, quest: QuestId) -> Option<&QuestNeeds> {
        let special = self.set.entries.get(&quest)?.special.as_ref()?;
        Some(&special.needs)
    }

    fn has_room(&self, calls: u64) -> bool {
        let limits = &self.set.limits;
        let wanted = limits.call_steps.saturating_mul(calls);
        self.tick_steps.saturating_add(wanted) <= limits.tick_steps
            && self.tick_time < limits.tick_time
    }

    fn call(
        &mut self,
        hook: QuestHook,
        quest: QuestId,
        context: &QuestContext,
    ) -> Result<ScriptAnswer, QuestScriptError> {
        let set = Arc::clone(&self.set);
        let entry = set.entries.get(&quest).ok_or(QuestScriptError::Missing)?;
        if !self.handles(quest, hook) {
            return Ok(ScriptAnswer::Standard(Vec::<QuestAction>::new()));
        }
        if self.health != Health::Good {
            // One broken script must not stop the plain quests while the VM is replaced: what their line
            // says is known.
            return match entry.special {
                None => Ok(ScriptAnswer::Standard(Vec::new())),
                Some(_) => Err(QuestScriptError::Failed),
            };
        }
        if !self.has_room(1) {
            return Err(QuestScriptError::OverBudget);
        }
        self.enter(&set, entry, hook, context)
    }

    fn take_rebuild(&mut self) -> Option<ScriptRebuild> {
        if self.health != Health::Damaged {
            return None;
        }
        self.health = Health::Rebuilding;
        Some(host_build(Arc::clone(&self.set), Arc::clone(&self.clock)))
    }
}

/// The work that opens a host over `set`, for an instance that swaps it in at the start of a tick.
pub(crate) fn host_build(set: Arc<ScriptSet>, clock: Arc<dyn Clock>) -> ScriptRebuild {
    Box::new(move || match LuaScripts::new(set, clock) {
        Ok(scripts) => Some(Box::new(scripts) as Box<dyn QuestScripts>),
        Err(error) => {
            tracing::error!(%error, "a script host could not be opened, the instance keeps its old one");
            None
        }
    })
}

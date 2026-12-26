//! The event scripts of one instance: [`LuaEvents`] implements `EventScripts`.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::time::Duration;

use mlua::{IntoLuaMulti, Lua, MultiValue, Table};
use ro_game::event::script::{
    EventHook, EventRebuild, EventRequest, EventScriptError, EventScripts, EventView, Subject,
    Winner,
};
use ro_util::Clock;

use super::functions::EventCall;
use super::registration::{EventDefinition, EventStage, install};
use super::{Unit, Who, event_hook_name};
use crate::api::ApiError;
use crate::error::{FailureKind, ScriptError};
use crate::limits::ScriptLimits;
use crate::loader::{ScriptFile, ScriptSources, check_registrations, run_files};
use crate::report::Reporter;
use crate::stage::StageCell;
use crate::vm::{RunBudget, Vm};

/// The most requests of one hook of an event (`guessed`, plan decision D2).
const MOST_REQUESTS: usize = 32;

/// The limits of the event scripts: those of the quests, with room for more requests.
pub fn event_limits() -> ScriptLimits {
    ScriptLimits {
        call_actions: MOST_REQUESTS,
        ..ScriptLimits::default()
    }
}

/// The entry of an event with hooks.
#[derive(Debug)]
struct SpecialEvent {
    /// Its place in [`EventSet::files`].
    file: usize,
    definition: EventDefinition,
}

/// Every event script, compiled and checked against the catalog. Immutable; the instances share one.
#[derive(Debug)]
pub struct EventSet {
    files: Vec<ScriptFile>,
    events: usize,
    /// The events with hooks, by code. A plain one is not here: nothing of it ever runs.
    special: HashMap<String, SpecialEvent>,
    limits: ScriptLimits,
}

fn open_vm(
    limits: &ScriptLimits,
    clock: Arc<dyn Clock>,
    stage: &Arc<StageCell<EventStage>>,
) -> Result<Vm, ScriptError> {
    Vm::build(limits.vm_bytes, clock, &[], |lua, environment| {
        install(lua, environment, stage)
    })
    .map_err(|error| ScriptError::Host(error.to_string()))
}

impl EventSet {
    /// Compiles every file, runs it once to collect its registrations, and checks that every event of
    /// `codes` is registered exactly once. Blocking work: never in a tick.
    ///
    /// # Errors
    /// The first broken file with its line, or every registration problem at once.
    pub fn compile(
        sources: &ScriptSources,
        codes: &BTreeSet<String>,
        limits: ScriptLimits,
        clock: Arc<dyn Clock>,
    ) -> Result<Arc<Self>, ScriptError> {
        limits.validate()?;
        let stage = Arc::new(StageCell::default());
        let vm = open_vm(&limits, clock, &stage)?;
        let (files, found) = run_files(
            sources,
            &limits,
            &vm,
            || {
                stage.replace(EventStage::Registering(Vec::new()));
            },
            || match stage.replace(EventStage::Idle) {
                EventStage::Registering(registrations) => registrations,
                _ => Vec::new(),
            },
        )?;
        let registered = found
            .iter()
            .map(|(file, registration)| (*file, registration.code.as_str()));
        check_registrations(
            &files,
            registered,
            &codes.iter().map(String::as_str).collect(),
        )?;
        let events = found.len();
        let special = found
            .into_iter()
            .filter_map(|(file, registration)| {
                let definition = registration.special?;
                Some((registration.code, SpecialEvent { file, definition }))
            })
            .collect();
        Ok(Arc::new(Self {
            files,
            events,
            special,
            limits,
        }))
    }

    /// The number of files.
    pub fn files(&self) -> usize {
        self.files.len()
    }

    /// The number of registered events.
    pub fn events(&self) -> usize {
        self.events
    }

    /// The number of events with hooks.
    pub fn special_events(&self) -> usize {
        self.special.len()
    }
}

/// Whether the VM can be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Health {
    Good,
    /// It ran out of memory; nobody has taken the rebuild yet.
    Damaged,
    /// The rebuild is under way.
    Rebuilding,
}

/// The event scripts of one instance: the shared [`EventSet`] and a VM of its own.
pub struct LuaEvents {
    set: Arc<EventSet>,
    vm: Vm,
    stage: Arc<StageCell<EventStage>>,
    clock: Arc<dyn Clock>,
    tick_steps: u64,
    tick_time: Duration,
    health: Health,
    reporter: Reporter,
}

impl LuaEvents {
    /// The host of one instance over a loaded set.
    ///
    /// # Errors
    /// [`ScriptError::Host`] when the VM cannot be set up.
    pub fn new(set: Arc<EventSet>, clock: Arc<dyn Clock>) -> Result<Self, ScriptError> {
        let stage = Arc::new(StageCell::default());
        let vm = open_vm(&set.limits, Arc::clone(&clock), &stage)?;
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

    /// Runs the event's file and its function for `hook`.
    fn enter(
        &mut self,
        set: &EventSet,
        (code, event): (&str, &SpecialEvent),
        hook: EventHook,
        view: &EventView,
    ) -> Result<Vec<EventRequest>, EventScriptError> {
        let Some(file) = set.files.get(event.file) else {
            return Err(EventScriptError::Failed);
        };
        let limits = &set.limits;
        let budget = RunBudget {
            steps: limits.call_steps,
            backstop: limits.call_backstop,
            bytes: limits.call_bytes,
        };
        self.stage.replace(EventStage::Entering {
            code: code.to_owned(),
            hook,
            found: None,
        });
        let stage = &self.stage;
        let (used, result) = self.vm.run(&file.path, budget, |vm| {
            vm.execute(&file.path, &file.bytecode)?;
            let EventStage::Entering {
                found: Some(function),
                ..
            } = stage.replace(EventStage::Idle)
            else {
                return Err(mlua::Error::external(ApiError::NoEntry(code.to_owned())));
            };
            let arguments = arguments(vm.lua(), vm.context(), &view.subject)?;
            stage.replace(EventStage::Running(EventCall {
                hook,
                code: code.to_owned(),
                view: view.clone(),
                texts: Arc::clone(&event.definition.texts),
                requests: Vec::new(),
                cost_left: limits.call_cost,
                most_requests: limits.call_actions,
            }));
            function.call::<()>(arguments)
        });
        self.tick_steps = self.tick_steps.saturating_add(used.steps);
        self.tick_time = self.tick_time.saturating_add(used.time);
        // Whatever happened, nothing of this call stays behind.
        let ended = self.stage.replace(EventStage::Idle);

        if let Err(failure) = result {
            if failure.kind == FailureKind::Memory {
                self.health = Health::Damaged;
            }
            let place = (event.file, file.path.as_str());
            self.reporter.failed(
                self.clock.now(),
                place,
                code,
                event_hook_name(hook),
                &failure,
            );
            return Err(EventScriptError::Failed);
        }
        Ok(match ended {
            EventStage::Running(call) => call.requests,
            _ => Vec::new(),
        })
    }
}

/// `ev` and what the hook is about.
fn arguments(lua: &Lua, ev: &Table, subject: &Subject) -> mlua::Result<MultiValue> {
    let ev = ev.clone();
    match subject {
        Subject::Run => ev.into_lua_multi(lua),
        Subject::Stage(number) => (ev, *number).into_lua_multi(lua),
        Subject::Timer(name) => (ev, name.as_str()).into_lua_multi(lua),
        Subject::Player(who) => (ev, lua.create_userdata(Who(*who))?).into_lua_multi(lua),
        Subject::Unit { unit, killer } => {
            let unit = lua.create_userdata(Unit(unit.clone()))?;
            let killer = killer
                .map(|who| lua.create_userdata(Who(who)))
                .transpose()?;
            (ev, unit, killer).into_lua_multi(lua)
        }
        Subject::Result(winner) => (ev, result_name(*winner)).into_lua_multi(lua),
    }
}

/// How the hook `ended` reads a result.
const fn result_name(winner: Winner) -> &'static str {
    match winner {
        Winner::Team(1) => "team_1",
        Winner::Team(_) => "team_2",
        Winner::Player(_) => "player",
        Winner::Draw => "draw",
        Winner::Nobody => "nobody",
    }
}

impl EventScripts for LuaEvents {
    fn begin_tick(&mut self) {
        self.tick_steps = 0;
        self.tick_time = Duration::ZERO;
    }

    fn handles(&self, code: &str, hook: EventHook) -> bool {
        self.set
            .special
            .get(code)
            .is_some_and(|event| event.definition.hooks.contains(hook))
    }

    fn call(
        &mut self,
        code: &str,
        hook: EventHook,
        view: &EventView,
    ) -> Result<Vec<EventRequest>, EventScriptError> {
        let set = Arc::clone(&self.set);
        let Some(event) = set
            .special
            .get(code)
            .filter(|event| event.definition.hooks.contains(hook))
        else {
            return Ok(Vec::new());
        };
        if self.health != Health::Good {
            return Err(EventScriptError::Failed);
        }
        let limits = &set.limits;
        if self.tick_steps.saturating_add(limits.call_steps) > limits.tick_steps
            || self.tick_time >= limits.tick_time
        {
            return Err(EventScriptError::OverBudget);
        }
        self.enter(&set, (code, event), hook, view)
    }

    fn take_rebuild(&mut self) -> Option<EventRebuild> {
        if self.health != Health::Damaged {
            return None;
        }
        self.health = Health::Rebuilding;
        let set = Arc::clone(&self.set);
        let clock = Arc::clone(&self.clock);
        Some(Box::new(move || match Self::new(set, clock) {
            Ok(scripts) => Some(Box::new(scripts) as Box<dyn EventScripts>),
            Err(error) => {
                tracing::error!(%error, "the event script host could not be rebuilt");
                None
            }
        }))
    }
}

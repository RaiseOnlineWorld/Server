//! One Luau VM and the only way to run something in it: [`Vm::run`], inside the limits.

use std::sync::Arc;
use std::time::Duration;

use mlua::chunk::ChunkMode;
use mlua::{Lua, LuaOptions, StdLib, Table, VmState};
use ro_util::Clock;

use crate::api::{self, ApiError};
use crate::error::{Failure, FailureKind};
use crate::library;
use crate::limits::{Meter, StopReason, Used};
use crate::stage::StageCell;

/// What one run may use.
#[derive(Debug, Clone, Copy)]
pub(crate) struct RunBudget {
    pub(crate) steps: u64,
    pub(crate) backstop: Duration,
    /// Memory the run may add.
    pub(crate) bytes: usize,
}

/// A sandboxed VM. It holds the library and the API, never a script: a script lives for one run.
pub(crate) struct Vm {
    lua: Lua,
    environment: Table,
    context: Table,
    meter: Arc<Meter>,
    bytes: usize,
}

impl Vm {
    /// Builds a VM whose functions work on `stage`.
    pub(crate) fn new(
        bytes: usize,
        clock: Arc<dyn Clock>,
        stage: &Arc<StageCell>,
    ) -> mlua::Result<Self> {
        Self::with_globals(bytes, clock, stage, &[])
    }

    /// [`Self::new`] with further base functions in the scripts' environment; for the tests that prove
    /// the limits hold even where a script could catch errors.
    pub(crate) fn with_globals(
        bytes: usize,
        clock: Arc<dyn Clock>,
        stage: &Arc<StageCell>,
        extra: &[&str],
    ) -> mlua::Result<Self> {
        Self::build(bytes, clock, extra, |lua, environment| {
            api::install(lua, environment, stage)
        })
    }

    /// Builds a VM whose API `install` puts into the environment; it returns the table every hook gets.
    pub(crate) fn build(
        bytes: usize,
        clock: Arc<dyn Clock>,
        extra: &[&str],
        install: impl FnOnce(&Lua, &Table) -> mlua::Result<Table>,
    ) -> mlua::Result<Self> {
        let libraries = library::OPENED
            .into_iter()
            .fold(StdLib::NONE, |all, library| all | library);
        let lua = Lua::new_with(libraries, LuaOptions::default())?;
        lua.set_memory_limit(bytes)?;

        let environment = library::environment(&lua, extra)?;
        let context = install(&lua, &environment)?;
        library::close(&lua, &environment, "the script environment")?;
        // The scripts never see the VM's own globals; frozen all the same.
        lua.sandbox(true)?;

        let meter = Arc::new(Meter::new(clock));
        let watch = Arc::clone(&meter);
        lua.set_interrupt(move |lua| {
            watch
                .step(|| {
                    lua.inspect_stack(0, |frame| frame.current_line())
                        .flatten()
                        .and_then(|line| u32::try_from(line).ok())
                })
                .map(|()| VmState::Continue)
                .map_err(|reason| mlua::Error::external(ApiError::Stopped(reason.message())))
        });
        Ok(Self {
            lua,
            environment,
            context,
            meter,
            bytes,
        })
    }

    /// Runs `work` for the script `file` inside `budget`. Whatever happens, the VM can run the next
    /// script afterwards.
    pub(crate) fn run<R>(
        &self,
        file: &str,
        budget: RunBudget,
        work: impl FnOnce(&Self) -> mlua::Result<R>,
    ) -> (Used, Result<R, Failure>) {
        if let Err(error) = self.make_room(budget.bytes) {
            return (Used::default(), Err(Failure::of(&error, file)));
        }
        self.meter.start(budget.steps, budget.backstop);
        let result = work(self);
        let used = self.meter.finish();
        let restored = self.lua.set_memory_limit(self.bytes);

        // A stop counts even when the script ended without an error.
        let result = match used.stop {
            Some(stop) => Err(Failure {
                kind: match stop.reason {
                    StopReason::Steps => FailureKind::Timeout,
                    StopReason::Time => FailureKind::Stalled,
                },
                line: stop.line,
                message: stop.reason.message().to_owned(),
            }),
            None => result
                .and_then(|value| restored.map(|_| value))
                .map_err(|error| Failure::of(&error, file)),
        };
        (used, result)
    }

    /// Lets the next run add `bytes`.
    fn make_room(&self, bytes: usize) -> mlua::Result<()> {
        // Garbage of earlier runs must not be charged to this one. The collector keeps the heap far
        // below this by itself, so a full collection is the exception.
        if self.lua.used_memory() > self.bytes / 2 {
            self.lua.gc_collect()?;
        }
        let most = self.lua.used_memory().saturating_add(bytes);
        self.lua.set_memory_limit(most.min(self.bytes))?;
        Ok(())
    }

    /// Runs the body of a compiled file, with fresh file-level locals. Only inside [`Self::run`].
    pub(crate) fn execute(&self, file: &str, bytecode: &[u8]) -> mlua::Result<()> {
        self.lua
            .load(bytecode)
            // Only bytecode of our own compiler comes here (`loader`), never a file's content.
            .set_mode(ChunkMode::Binary)
            // "=": the name stands in messages as it is.
            .set_name(format!("={file}"))
            .set_environment(self.environment.clone())
            .exec()
    }

    /// The VM, to make the arguments of a hook. Only inside [`Self::run`].
    pub(crate) fn lua(&self) -> &Lua {
        &self.lua
    }

    /// The `ctx` (quests) or `ev` (events) every hook gets.
    pub(crate) fn context(&self) -> &Table {
        &self.context
    }
}

#[cfg(test)]
#[path = "vm_tests.rs"]
mod tests;

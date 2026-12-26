//! The event scripts of the server: the folder they come from, and what is made of it. A reload reads and
//! checks the complete folder first; a broken file changes nothing. The event service then hands the new
//! scripts to the instances (`ro_game::world::event::service`).

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

use ro_game::event::script::{DataOnlyEvents, EventScriptSource, EventScripts};
use ro_util::Clock;

use super::host::{EventSet, LuaEvents, event_limits};
use crate::error::ScriptError;
use crate::loader::ScriptSources;

/// What a load brought.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventReport {
    /// The script files.
    pub files: usize,
    /// The registered events.
    pub events: usize,
    /// Those with hooks.
    pub special_events: usize,
}

/// One loaded set of event scripts; makes the host of each instance.
pub struct LuaEventSource {
    set: Arc<EventSet>,
    clock: Arc<dyn Clock>,
}

impl LuaEventSource {
    /// The source over `set`.
    pub fn new(set: Arc<EventSet>, clock: Arc<dyn Clock>) -> Self {
        Self { set, clock }
    }

    /// What it holds.
    pub fn report(&self) -> EventReport {
        EventReport {
            files: self.set.files(),
            events: self.set.events(),
            special_events: self.set.special_events(),
        }
    }
}

impl EventScriptSource for LuaEventSource {
    fn scripts(&self) -> Box<dyn EventScripts> {
        match LuaEvents::new(Arc::clone(&self.set), Arc::clone(&self.clock)) {
            Ok(scripts) => Box::new(scripts),
            Err(error) => {
                tracing::error!(%error, "no event scripts for an instance: its events run from the data");
                Box::new(DataOnlyEvents)
            }
        }
    }
}

/// The script folder of the server (`scripts/lua/events`).
pub struct EventScriptDesk {
    folder: PathBuf,
    codes: BTreeSet<String>,
    clock: Arc<dyn Clock>,
}

impl EventScriptDesk {
    /// The desk of `folder`, which has to register exactly the events of `codes`.
    pub fn new(folder: PathBuf, codes: BTreeSet<String>, clock: Arc<dyn Clock>) -> Self {
        Self {
            folder,
            codes,
            clock,
        }
    }

    /// Reads and checks the folder as it is now: at the boot and at every reload. Blocking work, never in a
    /// tick.
    ///
    /// # Errors
    /// [`ScriptError`]: the first broken file with its line, or every registration problem at once.
    pub fn load(&self) -> Result<LuaEventSource, ScriptError> {
        let sources = ScriptSources::read(&self.folder)?;
        let clock = Arc::clone(&self.clock);
        let set = EventSet::compile(&sources, &self.codes, event_limits(), clock)?;
        Ok(LuaEventSource::new(set, Arc::clone(&self.clock)))
    }
}

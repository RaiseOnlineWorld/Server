//! The scripts in use on the server, and their reload while it runs (the admin command `reloadlua`).
//!
//! [`ScriptDesk`] holds one numbered [`ScriptSet`]. A reload reads and checks the complete folder and only
//! then puts the new set in the old one's place; a broken file changes nothing. Every instance looks at the
//! number at the start of its tick ([`ScriptFeed`]), builds a host over a newer set off the tick and swaps
//! it in at a later one.
//!
//! **Nothing is handed out, so nobody can be forgotten:** the desk does not know the instances. One that
//! starts during a reload takes the set in use at that moment together with its number; when the reload
//! ends, the number differs and the instance follows like the others.
//!
//! **Two reloads at once** run one after the other, each reading the files anew, so the scripts in use at
//! the end are never those of the earlier reading.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use arc_swap::ArcSwap;
use ro_game::quest::script::{FollowedScripts, ScriptFeed, ScriptRebuild};
use ro_util::Clock;

use crate::error::ScriptError;
use crate::index::QuestIndex;
use crate::limits::ScriptLimits;
use crate::loader::{ScriptSet, ScriptSources};
use crate::quest::{LuaScripts, host_build};

/// A set and its number, 1 for the one of the boot. They change together.
#[derive(Debug)]
struct InUse {
    version: u64,
    set: Arc<ScriptSet>,
}

/// What a load brought.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScriptReport {
    /// 1 for the scripts of the boot, one more with every reload that succeeded.
    pub version: u64,
    /// The script files.
    pub files: usize,
    /// The registered quests.
    pub quests: usize,
    /// Those with hooks.
    pub special_quests: usize,
}

impl InUse {
    fn report(&self) -> ScriptReport {
        ScriptReport {
            version: self.version,
            files: self.set.files(),
            quests: self.set.quests(),
            special_quests: self.set.special_quests(),
        }
    }
}

/// The script folder of the server and the scripts in use.
pub struct ScriptDesk {
    folder: PathBuf,
    index: QuestIndex,
    limits: ScriptLimits,
    clock: Arc<dyn Clock>,
    in_use: Arc<ArcSwap<InUse>>,
    /// Held over a whole reload.
    reloading: Mutex<()>,
}

impl ScriptDesk {
    /// Loads the scripts of `folder` (`scripts/lua/quests`) against `index`. Blocking work, never in a tick.
    ///
    /// # Errors
    /// [`ScriptError`]: the first broken file with its line, or every registration problem at once.
    pub fn load(
        folder: PathBuf,
        index: QuestIndex,
        limits: ScriptLimits,
        clock: Arc<dyn Clock>,
    ) -> Result<Self, ScriptError> {
        let sources = ScriptSources::read(&folder)?;
        let set = ScriptSet::compile(&sources, index.clone(), limits, Arc::clone(&clock))?;
        Ok(Self {
            folder,
            index,
            limits,
            clock,
            in_use: Arc::new(ArcSwap::from_pointee(InUse { version: 1, set })),
            reloading: Mutex::new(()),
        })
    }

    /// Reads the folder again and puts its scripts in use. Blocking work that also waits for a reload under
    /// way: never in a tick, never on the async runtime's own threads.
    ///
    /// # Errors
    /// As [`Self::load`]; the scripts in use stay as they are.
    pub fn reload(&self) -> Result<ScriptReport, ScriptError> {
        // A reload that panicked had changed nothing: storing the set is its last step.
        let _one_at_a_time = self
            .reloading
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let set = ScriptSources::read(&self.folder).and_then(|sources| {
            let clock = Arc::clone(&self.clock);
            ScriptSet::compile(&sources, self.index.clone(), self.limits, clock)
        });
        let set = match set {
            Ok(set) => set,
            Err(error) => {
                tracing::warn!(%error, "the quest scripts were not reloaded, the old ones stay");
                return Err(error);
            }
        };
        let in_use = InUse {
            version: self.in_use.load().version.saturating_add(1),
            set,
        };
        let report = in_use.report();
        self.in_use.store(Arc::new(in_use));
        tracing::info!(
            version = report.version,
            files = report.files,
            quests = report.quests,
            special_quests = report.special_quests,
            "the quest scripts were reloaded"
        );
        Ok(report)
    }

    /// The scripts in use.
    pub fn report(&self) -> ScriptReport {
        self.in_use.load().report()
    }

    /// A host over the scripts in use for a new instance, and what tells it of newer ones.
    ///
    /// # Errors
    /// [`ScriptError::Host`] when the VM cannot be set up.
    pub fn host(&self) -> Result<FollowedScripts, ScriptError> {
        // One look: the number belongs to this very set.
        let in_use = self.in_use.load_full();
        let scripts = LuaScripts::new(Arc::clone(&in_use.set), Arc::clone(&self.clock))?;
        Ok(FollowedScripts {
            scripts: Box::new(scripts),
            feed: Box::new(Follower {
                in_use: Arc::clone(&self.in_use),
                seen: in_use.version,
                clock: Arc::clone(&self.clock),
            }),
        })
    }
}

/// The feed of one instance.
struct Follower {
    in_use: Arc<ArcSwap<InUse>>,
    /// The number of the set the instance has or is building.
    seen: u64,
    clock: Arc<dyn Clock>,
}

impl ScriptFeed for Follower {
    fn newer(&mut self) -> Option<ScriptRebuild> {
        let in_use = self.in_use.load();
        if in_use.version == self.seen {
            return None;
        }
        self.seen = in_use.version;
        Some(host_build(Arc::clone(&in_use.set), Arc::clone(&self.clock)))
    }
}

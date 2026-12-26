//! The quest scripts of an instance (Phase 5 Tasks 9a and 12b, [`crate::quest::script`]): asks them, and
//! replaces the host without holding a tick up, when an error made it unusable or when the server's
//! scripts were loaded again.
//!
//! Both replacements are built on `spawn_blocking` and swapped in at the start of a tick's apply phase,
//! before the accepts that wait for script time are asked again: such an accept starts from its first
//! check, with the new scripts. Newer scripts win over a rebuild of the old ones, and a rebuild that
//! finishes first does not stop the newer ones from following.

use tokio::sync::oneshot::{self, error::TryRecvError};

use crate::quest::script::{
    DataOnlyScripts, FollowedScripts, QuestContext, QuestHook, QuestNeeds, QuestScriptError,
    QuestScripts, ScriptAnswer, ScriptFeed, ScriptRebuild,
};
use ro_util::QuestId;

/// A host that is being built; `None` arrives when the build failed.
type Build = oneshot::Receiver<Option<Box<dyn QuestScripts>>>;

/// The host in use, and the ones being built in its place.
pub(super) struct ScriptHost {
    scripts: Box<dyn QuestScripts>,
    /// The same scripts in a fresh host, after a failure.
    rebuilt: Option<Build>,
    /// Where newer scripts come from; `None`: `scripts` stays.
    feed: Option<Box<dyn ScriptFeed>>,
    /// A host over newer scripts.
    renewed: Option<Build>,
}

impl Default for ScriptHost {
    /// Every quest runs from its data.
    fn default() -> Self {
        Self {
            scripts: Box::new(DataOnlyScripts),
            rebuilt: None,
            feed: None,
            renewed: None,
        }
    }
}

impl ScriptHost {
    /// Uses `scripts` from now on; a rebuild under way belongs to the old ones and is dropped.
    pub(super) fn replace(&mut self, scripts: Box<dyn QuestScripts>) {
        self.scripts = scripts;
        self.rebuilt = None;
    }

    /// Uses the server's scripts from now on, and every newer set of them.
    pub(super) fn follow(&mut self, followed: FollowedScripts) {
        self.replace(followed.scripts);
        self.feed = Some(followed.feed);
        self.renewed = None;
    }

    /// The start of a tick's apply phase: a finished replacement takes over, and the script time of the
    /// tick is there again.
    pub(super) fn begin_tick(&mut self) {
        if let Some(build) = self.feed.as_mut().and_then(|feed| feed.newer()) {
            // One still being built is older than this one.
            self.renewed = start(build);
        }
        if let Some(scripts) = finished(&mut self.renewed) {
            tracing::info!("the instance uses the new quest scripts");
            self.replace(scripts);
        } else if let Some(scripts) = finished(&mut self.rebuilt) {
            self.replace(scripts);
        }
        self.scripts.begin_tick();
    }

    /// Whether the script of `quest` wants to be asked at `hook`.
    pub(super) fn handles(&self, quest: QuestId, hook: QuestHook) -> bool {
        self.scripts.handles(quest, hook)
    }

    /// What the context of a call for `quest` must hold besides what the quest's data names.
    pub(super) fn needs(&self, quest: QuestId) -> Option<&QuestNeeds> {
        self.scripts.needs(quest)
    }

    /// Whether every hook of `hooks` the script of `quest` has a say at fits into this tick's script time
    /// ([`QuestScripts::has_room`]); asked before the first hook of a request.
    pub(super) fn has_room(&self, quest: QuestId, hooks: &[QuestHook]) -> bool {
        let calls = hooks
            .iter()
            .filter(|hook| self.scripts.handles(quest, **hook))
            .count();
        calls == 0
            || self
                .scripts
                .has_room(u64::try_from(calls).unwrap_or(u64::MAX))
    }

    /// The answer of the script of `quest` at `hook`; an empty standard answer when it has no say there.
    ///
    /// # Errors
    /// [`QuestScriptError`]; after a failure the host's replacement is under way, if it needs one.
    pub(super) fn ask(
        &mut self,
        hook: QuestHook,
        quest: QuestId,
        context: &QuestContext,
    ) -> Result<ScriptAnswer, QuestScriptError> {
        if !self.scripts.handles(quest, hook) {
            return Ok(ScriptAnswer::Standard(Vec::new()));
        }
        let answer = self.scripts.call(hook, quest, context);
        if answer == Err(QuestScriptError::Failed)
            && let Some(build) = self.scripts.take_rebuild()
        {
            self.rebuilt = start(build);
        }
        answer
    }
}

/// Runs `build` off the tick (R-ARCH-1).
fn start(build: ScriptRebuild) -> Option<Build> {
    let Ok(runtime) = tokio::runtime::Handle::try_current() else {
        tracing::error!("no runtime to build the quest scripts on; they stay as they are");
        return None;
    };
    let (done, built) = oneshot::channel();
    runtime.spawn_blocking(move || {
        // The instance may have ended or got other scripts meanwhile.
        let _ = done.send(build());
    });
    Some(built)
}

/// The host `build` made, once; a build that ended without one leaves the slot empty. The builder has
/// logged why: the scripts in use stay until the next reload.
fn finished(build: &mut Option<Build>) -> Option<Box<dyn QuestScripts>> {
    let built = match build.as_mut()?.try_recv() {
        Err(TryRecvError::Empty) => return None,
        Err(TryRecvError::Closed) => None,
        Ok(built) => built,
    };
    *build = None;
    built
}

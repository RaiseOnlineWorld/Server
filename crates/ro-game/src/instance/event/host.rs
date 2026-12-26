//! The event scripts of an instance (Phase 7 Task 6, [`crate::event::script`]): the hook calls that wait for
//! script time, in order, and the replacement of a host that an error made unusable, built off the tick.
//!
//! **A hook is never lost to a full tick.** What does not fit waits and is asked again; only a run that is
//! over drops what still waits for it. **An error** ends the one call and keeps nothing of it: the run goes
//! on, and its result comes from the data.

use std::collections::VecDeque;

use tokio::sync::oneshot;

use crate::event::run::RunKey;
use crate::event::script::{
    DataOnlyEvents, EventHook, EventRequest, EventScriptError, EventScripts, EventView, Subject,
};

/// The most hook calls that wait (`guessed`): a script that asks for more than its instance can run loses the
/// oldest, with an error line.
const MOST_WAITING: usize = 512;

/// A hook that is to be called.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct HookCall {
    pub(super) run: RunKey,
    pub(super) hook: EventHook,
    pub(super) subject: Subject,
}

/// The host in use, the one being built in its place, and what waits.
pub(super) struct EventHost {
    scripts: Box<dyn EventScripts>,
    rebuilt: Option<oneshot::Receiver<Option<Box<dyn EventScripts>>>>,
    waiting: VecDeque<HookCall>,
}

impl Default for EventHost {
    /// Every event runs from its data.
    fn default() -> Self {
        Self {
            scripts: Box::new(DataOnlyEvents),
            rebuilt: None,
            waiting: VecDeque::new(),
        }
    }
}

impl EventHost {
    /// Uses `scripts` from now on; a rebuild under way belongs to the old ones and is dropped.
    pub(super) fn replace(&mut self, scripts: Box<dyn EventScripts>) {
        self.scripts = scripts;
        self.rebuilt = None;
    }

    /// The start of the pass: a finished rebuild takes over, and the script time of the tick is there again.
    pub(super) fn begin_tick(&mut self) {
        if let Some(waiting) = &mut self.rebuilt {
            match waiting.try_recv() {
                Ok(Some(scripts)) => self.replace(scripts),
                Err(oneshot::error::TryRecvError::Empty) => {}
                // The builder has logged why. Events go on by the data until a reload.
                Ok(None) | Err(oneshot::error::TryRecvError::Closed) => self.rebuilt = None,
            }
        }
        self.scripts.begin_tick();
    }

    /// Whether the script of `code` has `hook`.
    pub(super) fn handles(&self, code: &str, hook: EventHook) -> bool {
        self.scripts.handles(code, hook)
    }

    /// Queues a call, when the script of `code` has the hook.
    pub(super) fn queue(&mut self, code: &str, call: HookCall) {
        if !self.handles(code, call.hook) {
            return;
        }
        if self.waiting.len() >= MOST_WAITING {
            tracing::error!(
                event = code,
                "too many event hooks wait: the oldest is dropped"
            );
            self.waiting.pop_front();
        }
        self.waiting.push_back(call);
    }

    /// The oldest call that waits.
    pub(super) fn next(&mut self) -> Option<HookCall> {
        self.waiting.pop_front()
    }

    /// Puts a call back that found no script time.
    pub(super) fn put_back(&mut self, call: HookCall) {
        self.waiting.push_front(call);
    }

    /// Drops what waits for `run`.
    pub(super) fn forget(&mut self, run: RunKey) {
        self.waiting.retain(|call| call.run != run);
    }

    /// Asks the script of `code`.
    ///
    /// # Errors
    /// [`EventScriptError`]; after a failure the host's replacement is under way, if it needs one.
    pub(super) fn ask(
        &mut self,
        code: &str,
        hook: EventHook,
        view: &EventView,
    ) -> Result<Vec<EventRequest>, EventScriptError> {
        let answer = self.scripts.call(code, hook, view);
        if answer == Err(EventScriptError::Failed) {
            self.start_rebuild();
        }
        answer
    }

    /// Builds the replacement off the tick (R-ARCH-1), if the host asks for one.
    fn start_rebuild(&mut self) {
        let Some(build) = self.scripts.take_rebuild() else {
            return;
        };
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            tracing::error!("no runtime to rebuild the event scripts on; they stay as they are");
            return;
        };
        let (done, rebuilt) = oneshot::channel();
        runtime.spawn_blocking(move || {
            // The instance may have ended or got other scripts meanwhile.
            let _ = done.send(build());
        });
        self.rebuilt = Some(rebuilt);
    }
}

//! Counts and logs the failures of running scripts: every one is counted, one line per file and second is
//! written.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use ro_game::quest::script::QuestHook;

use crate::api::hook_name;
use crate::error::Failure;

/// The metric of failed calls, label `kind`.
const ERRORS: &str = "ro_script_errors_total";
/// The time between two lines about one file.
const QUIET: Duration = Duration::from_secs(1);

/// The failures of one instance's scripts. It holds at most one entry per file.
#[derive(Debug, Default)]
pub(crate) struct Reporter {
    /// By the file's place in the set: when a line was written last, and the failures since.
    files: HashMap<usize, (Instant, u64)>,
}

impl Reporter {
    pub(crate) fn failed(
        &mut self,
        now: Instant,
        (place, file): (usize, &str),
        quest: &str,
        hook: QuestHook,
        failure: &Failure,
    ) {
        metrics::counter!(ERRORS, "kind" => failure.kind.as_str()).increment(1);
        let unlogged = match self.files.get_mut(&place) {
            Some((last, unlogged)) if now.saturating_duration_since(*last) < QUIET => {
                *unlogged = unlogged.saturating_add(1);
                return;
            }
            Some((_, unlogged)) => *unlogged,
            None => 0,
        };
        self.files.insert(place, (now, 0));
        tracing::error!(
            file,
            line = failure.line,
            quest,
            hook = hook_name(hook),
            kind = failure.kind.as_str(),
            reason = %failure.message,
            unlogged,
            "a quest script failed"
        );
    }
}

//! How long work has waited without an answer of the database (Phase 8 Task 11, K234 (3)).
//!
//! [`super::PersistHandle::is_degraded`] says that the last attempt could not reach the database. It
//! says nothing about a statement that hangs or that times out again and again, and nothing about how
//! long this has lasted. This clock does: it starts when work begins to wait in an empty writer, starts
//! again with every answer of the database to a write (a commit, or a refusal of an item transaction),
//! and stops when nothing waits. So a quiet server never looks like an outage, and a busy one never
//! hides one.
//!
//! A write the writer gives up (`Permanent`, or `Contended` too often) is no answer that anything can be
//! stored: a row that breaks a constraint is followed by the other characters' commits, a database
//! that takes no write at all is not.

use std::time::Duration;
use tokio::sync::watch;
use tokio::time::Instant;

/// Since when the writer's work has waited; `None` while nothing waits. Written by the writer alone.
#[derive(Debug)]
pub(super) struct StallClock(watch::Sender<Option<Instant>>);

impl Default for StallClock {
    fn default() -> Self {
        Self(watch::Sender::new(None))
    }
}

impl StallClock {
    /// The writer has work (`waits`) or none; work that waited already keeps its start.
    pub(super) fn work_waits(&self, waits: bool) {
        self.0.send_if_modified(|since| {
            if waits == since.is_some() {
                return false;
            }
            *since = waits.then(Instant::now);
            true
        });
    }

    /// The database answered a write: what still waits, waits from now on.
    pub(super) fn answered(&self) {
        self.0.send_if_modified(|since| {
            let Some(since) = since else {
                return false;
            };
            *since = Instant::now();
            true
        });
    }

    /// How long the work has waited.
    pub(super) fn stalled_for(&self) -> Duration {
        self.0.borrow().map_or(Duration::ZERO, |since| {
            Instant::now().saturating_duration_since(since)
        })
    }
}

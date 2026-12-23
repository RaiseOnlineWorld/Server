//! The open budget of a connection (spec 9.5, plan Review Focus 2): at most this many subjects
//! appear to one viewer per tick, nearest first; the rest wait for the next tick in the same order.
//! Disappears are never delayed. The engine has no such count (it spends a bandwidth budget by
//! `NetPriority` and distance), so the number is ours (guessed, `docs/phase-2/guessed-values.md`)
//! and comes from the configuration.

use serde::Deserialize;

/// How many subjects may appear to one connection in one tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpenBudget {
    /// Appears per connection per tick; more wait for the next tick.
    pub per_connection_per_tick: u16,
}

impl OpenBudget {
    /// Whether the budget lets anything appear (zero would defer every appear for ever).
    pub fn is_usable(&self) -> bool {
        self.per_connection_per_tick > 0
    }

    /// Splits a nearest-first list into the subjects that appear now and those that wait.
    pub(crate) fn split<T>(self, nearest_first: &[T]) -> (&[T], &[T]) {
        let now = usize::from(self.per_connection_per_tick).min(nearest_first.len());
        nearest_first.split_at(now)
    }
}

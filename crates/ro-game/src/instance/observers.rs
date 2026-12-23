//! The observer index of an instance (spec 9.5, Task 14): for every subject, the players that see
//! it. It is the reverse of the players' visible sets, so a subject's change reaches exactly its
//! observers without a scan of every player (Tasks 19–21 fan out through it; Phase 3 Task 20's
//! spawned NPCs write their movement states to their observers only, and an NPC without observers
//! writes nothing).
//!
//! Changed only in the apply phase, together with the visible set it mirrors (R-ARCH-2).

use crate::unit::{PlayerId, UnitRef};
use std::collections::BTreeMap;

/// Subject → the players that see it, each list in [`PlayerId`] order (deterministic fan-out).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Observers {
    by_subject: BTreeMap<UnitRef, Vec<PlayerId>>,
}

impl Observers {
    /// The players that see `subject`, in [`PlayerId`] order; empty when nobody does.
    pub fn observers_of(&self, subject: UnitRef) -> &[PlayerId] {
        self.by_subject.get(&subject).map_or(&[], Vec::as_slice)
    }

    /// The number of subjects somebody sees.
    pub fn subject_count(&self) -> usize {
        self.by_subject.len()
    }

    /// Every `(subject, viewer)` pair, subjects in [`UnitRef`] order, viewers in [`PlayerId`] order.
    pub fn pairs(&self) -> impl Iterator<Item = (UnitRef, PlayerId)> + '_ {
        self.by_subject
            .iter()
            .flat_map(|(subject, viewers)| viewers.iter().map(move |viewer| (*subject, *viewer)))
    }

    /// `viewer` now sees `subject`. Apply phase only.
    pub(crate) fn add(&mut self, subject: UnitRef, viewer: PlayerId) {
        let viewers = self.by_subject.entry(subject).or_default();
        if let Err(at) = viewers.binary_search(&viewer) {
            viewers.insert(at, viewer);
        }
    }

    /// `viewer` no longer sees `subject`. Apply phase only.
    pub(crate) fn remove(&mut self, subject: UnitRef, viewer: PlayerId) {
        if let Some(viewers) = self.by_subject.get_mut(&subject) {
            if let Ok(at) = viewers.binary_search(&viewer) {
                viewers.remove(at);
            }
            if viewers.is_empty() {
                self.by_subject.remove(&subject);
            }
        }
    }

    /// Nobody sees `subject` any more: its observers, in [`PlayerId`] order. Apply phase only.
    pub(crate) fn take(&mut self, subject: UnitRef) -> Vec<PlayerId> {
        self.by_subject.remove(&subject).unwrap_or_default()
    }
}

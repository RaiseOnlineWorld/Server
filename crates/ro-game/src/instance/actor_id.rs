//! Allocation of the runtime actor ids of an instance (K94 P5, `docs/phase-1/blockers.md` "K94 P5").
//!
//! The actor id is a session value: the instance gives every entry a new one, so two entries of the
//! same character never share an id, and nothing persists it. Ids are handed out in increasing order
//! and never reused while the instance runs, so a stale id of a player who left cannot name a new
//! one. The range is injected (configuration in the server, a fixed start in tests, R-ARCH-8).

use crate::unit::ActorId;
use serde::Deserialize;
use std::ops::RangeInclusive;

/// A range of runtime actor ids, `first..=last` (configuration, R-ARCH-8): the players' of an
/// instance, the level's placed NPCs' and the spawned NPCs' (K148). The three ranges are disjoint
/// in one numeric space: the client keys its actors by (kind, id) (`docs/phase-3/blockers.md`
/// "Actor id space (K147/K148)"), and placed NPCs and spawned monsters share a kind, so those two
/// must never overlap; the players' range is kept apart as well, as the official server never
/// repeats an id across kinds (`docs/phase-1/blockers.md` "K94 P5").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActorIdRange {
    /// The first id.
    pub first: u64,
    /// The last id (inclusive).
    pub last: u64,
}

impl ActorIdRange {
    /// The ids as a range.
    pub fn ids(self) -> RangeInclusive<u64> {
        self.first..=self.last
    }

    /// Whether the range holds no id (`first` above `last`).
    pub fn is_empty(self) -> bool {
        self.first > self.last
    }

    /// Whether the two ranges share an id; an empty range shares none.
    pub fn overlaps(self, other: Self) -> bool {
        !self.is_empty()
            && !other.is_empty()
            && self.first <= other.last
            && other.first <= self.last
    }
}

/// Every id of the range was handed out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the instance has no actor id left")]
pub struct ActorIdsExhausted;

/// Hands out the actor ids of one instance, in increasing order, each once.
#[derive(Debug, Clone)]
pub struct ActorIdAllocator {
    next: Option<u64>,
    last: u64,
}

impl ActorIdAllocator {
    /// Ids from `range` (inclusive); the part above `i64::MAX` is never used (an [`ActorId`] must
    /// fit the pawn's `IRep`).
    pub fn new(range: RangeInclusive<u64>) -> Self {
        let last = (*range.end()).min(i64::MAX.unsigned_abs());
        let first = *range.start();
        Self {
            next: (first <= last).then_some(first),
            last,
        }
    }

    /// The id [`Self::allocate`] hands out next, without taking it; `None` once the range is spent.
    pub fn peek(&self) -> Option<u64> {
        self.next
    }

    /// How many ids are left.
    pub fn remaining(&self) -> u64 {
        self.next
            .map_or(0, |next| self.last.saturating_sub(next).saturating_add(1))
    }

    /// The next id.
    ///
    /// # Errors
    /// [`ActorIdsExhausted`] once every id of the range was handed out.
    pub fn allocate(&mut self) -> Result<ActorId, ActorIdsExhausted> {
        let value = self.next.ok_or(ActorIdsExhausted)?;
        let id = ActorId::new(value).ok_or(ActorIdsExhausted)?;
        self.next = value.checked_add(1).filter(|n| *n <= self.last);
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn ids_are_handed_out_in_order_until_the_range_ends() {
        let mut ids = ActorIdAllocator::new(10..=11);
        assert_eq!(ids.allocate().unwrap().get(), 10);
        assert_eq!(ids.allocate().unwrap().get(), 11);
        assert_eq!(ids.allocate(), Err(ActorIdsExhausted));
        assert_eq!(ids.allocate(), Err(ActorIdsExhausted));
    }

    #[test]
    fn ranges_overlap_when_they_share_an_id() {
        let range = |first, last| ActorIdRange { first, last };
        assert!(range(257, 1023).overlaps(range(1023, 4095)));
        assert!(range(1024, 4095).overlaps(range(257, 1024)));
        assert!(range(1024, 4095).overlaps(range(2000, 2000)));
        assert!(!range(257, 1023).overlaps(range(1024, 4095)));
        assert!(!range(4096, 9999).overlaps(range(1024, 4095)));
        // An empty range holds no id, so it shares none.
        assert!(range(5, 4).is_empty());
        assert!(!range(5, 4).overlaps(range(0, 10)));
        assert!(!range(0, 10).overlaps(range(5, 4)));
    }

    #[test]
    fn the_remaining_ids_count_down_to_none() {
        let mut ids = ActorIdAllocator::new(1024..=1025);
        assert_eq!(ids.remaining(), 2);
        ids.allocate().unwrap();
        assert_eq!(ids.remaining(), 1);
        ids.allocate().unwrap();
        assert_eq!(ids.remaining(), 0);
    }

    #[test]
    fn an_empty_range_has_no_id() {
        let (first, last) = (5, 4);
        let mut ids = ActorIdAllocator::new(first..=last);
        assert_eq!(ids.allocate(), Err(ActorIdsExhausted));
    }

    #[test]
    fn no_id_above_the_irep_range_is_handed_out() {
        let top = i64::MAX.unsigned_abs();
        let mut ids = ActorIdAllocator::new(top..=u64::MAX);
        let id = ids.allocate().unwrap();
        assert_eq!(id.irep(), i64::MAX);
        assert_eq!(ids.allocate(), Err(ActorIdsExhausted));
        assert!(ActorId::new(top + 1).is_none());
    }
}

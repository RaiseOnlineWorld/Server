//! The players' server session slots of an instance (`NativePlayerState.SessionIdx`, catalog
//! 0x03/0x01 compact `session_idx`: "the player's server session slot index").
//!
//! A player takes the lowest free slot at its entry and frees it when it leaves, so slots stay
//! small and unique among the players present. Status `guessed` (R-PROTO-10,
//! `docs/phase-1/guessed-values.md`): the official server's allocation is not observable; the
//! lowest-free rule from [`FIRST_SESSION_SLOT`] follows the prototype
//! (`C:/riseonlinepoc/server/components/zone-tcp-server.js` `allocSessionSlot`,
//! `docs/account-character-store.md` "Session values").

use std::collections::BTreeSet;

/// The first slot handed out (guessed, see the module documentation).
pub const FIRST_SESSION_SLOT: u32 = 1;

/// Every slot is in use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the instance has no session slot left")]
pub struct SessionSlotsExhausted;

/// The session slots in use in one instance.
#[derive(Debug, Clone, Default)]
pub struct SessionSlots {
    used: BTreeSet<u32>,
}

impl SessionSlots {
    /// Takes the lowest free slot.
    ///
    /// # Errors
    /// [`SessionSlotsExhausted`] when every slot from [`FIRST_SESSION_SLOT`] is taken.
    pub fn allocate(&mut self) -> Result<u32, SessionSlotsExhausted> {
        // The used slots are sorted: the first gap after FIRST_SESSION_SLOT is the lowest free one.
        let mut candidate = FIRST_SESSION_SLOT;
        for &slot in self.used.range(FIRST_SESSION_SLOT..) {
            if slot != candidate {
                break;
            }
            candidate = candidate.checked_add(1).ok_or(SessionSlotsExhausted)?;
        }
        self.used.insert(candidate);
        Ok(candidate)
    }

    /// Frees `slot`; freeing a slot that is not in use changes nothing.
    pub fn release(&mut self, slot: u32) {
        self.used.remove(&slot);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn the_lowest_free_slot_is_taken_and_freed_slots_are_reused() {
        let mut slots = SessionSlots::default();
        assert_eq!(slots.allocate().unwrap(), 1);
        assert_eq!(slots.allocate().unwrap(), 2);
        assert_eq!(slots.allocate().unwrap(), 3);
        slots.release(2);
        assert_eq!(slots.allocate().unwrap(), 2);
        assert_eq!(slots.allocate().unwrap(), 4);
        slots.release(9);
        assert_eq!(slots.allocate().unwrap(), 5);
    }
}

//! Whose input an instance was handling when it panicked (Phase 8 Task 11).
//!
//! A panic closes the whole instance (R-ARCH-10), so one character whose stored row or whose requests
//! make the code panic would close a channel of 500 players at every entry. World holds such a
//! character back ([`crate::world::HELD_AFTER_PANICS`]); this module tells it which one it was.
//!
//! The tick is synchronous and runs on one thread, so the name is a thread-local mark: [`Handling`] sets
//! it for as long as the work for one character runs, and an unwind leaves it standing. The instance's
//! task reads it right after the unwind, on the same thread ([`take`]). It is no game state and nothing
//! in the game reads it.
//!
//! A panic outside every mark (the monsters, a shared pass) names nobody, and nobody is held back.

use ro_util::CharacterId;
use std::cell::Cell;

thread_local! {
    static SUSPECT: Cell<Option<CharacterId>> = const { Cell::new(None) };
}

/// Marks the work for one character until it is dropped; marks may be nested.
#[derive(Debug)]
#[must_use = "the mark ends when it is dropped"]
pub struct Handling {
    before: Option<CharacterId>,
}

impl Handling {
    /// From now on the work is `character`'s.
    pub fn of(character: CharacterId) -> Self {
        Self {
            before: SUSPECT.replace(Some(character)),
        }
    }
}

impl Drop for Handling {
    fn drop(&mut self) {
        // An unwind drops the inner mark first: it stays, and the outer ones leave it alone.
        if !std::thread::panicking() {
            SUSPECT.set(self.before);
        }
    }
}

/// The character whose work the caught panic interrupted, if any; the mark ends.
pub(super) fn take() -> Option<CharacterId> {
    SUSPECT.take()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::panic::{AssertUnwindSafe, catch_unwind};

    #[test]
    fn the_innermost_mark_survives_a_panic_and_none_survives_the_work() {
        {
            let _outer = Handling::of(CharacterId(1));
            let _inner = Handling::of(CharacterId(2));
        }
        assert_eq!(take(), None, "the work ended");
        let caught = catch_unwind(AssertUnwindSafe(|| {
            let _outer = Handling::of(CharacterId(1));
            let _inner = Handling::of(CharacterId(2));
            panic!("test: a bug");
        }));
        assert!(caught.is_err());
        assert_eq!(take(), Some(CharacterId(2)));
        assert_eq!(take(), None, "taken once");
        let caught = catch_unwind(AssertUnwindSafe(|| {
            drop(Handling::of(CharacterId(3)));
            panic!("test: a bug outside every mark");
        }));
        assert!(caught.is_err());
        assert_eq!(take(), None);
    }
}

//! The characters held back because they broke their instance (Phase 8 Task 11).
//!
//! A panic closes its instance and disconnects everybody in it (R-ARCH-10). When the instance was
//! handling the same character both times, two panics within [`PANIC_WINDOW`] hold that character back:
//! its selections and entries are refused until a GM releases it or the server restarts. In memory only:
//! the cause is a bug or a bad row, and a restart is the usual way a fix arrives.

use super::{World, WorldError};
use ro_db::CharacterRepo;
use ro_util::CharacterId;
use std::collections::{BTreeSet, HashMap};
use std::time::{Duration, Instant};

/// So many panics of its instance hold a character back (guessed).
pub const HELD_AFTER_PANICS: usize = 2;
/// The time the panics of one character are counted over (guessed).
pub const PANIC_WINDOW: Duration = Duration::from_secs(30 * 60);

/// Who broke an instance lately, and who is held back for it.
#[derive(Debug, Default)]
pub(super) struct HeldBack {
    /// The panics of the last [`PANIC_WINDOW`], by character.
    panics: HashMap<CharacterId, Vec<Instant>>,
    held: BTreeSet<CharacterId>,
}

impl HeldBack {
    /// An instance panicked at `now` while handling `character`. Whether it is held back from now on
    /// because of it.
    fn panicked(&mut self, character: CharacterId, now: Instant) -> bool {
        self.panics.retain(|_, at| {
            at.retain(|at| now.saturating_duration_since(*at) < PANIC_WINDOW);
            !at.is_empty()
        });
        let panics = self.panics.entry(character).or_default();
        panics.push(now);
        if panics.len() < HELD_AFTER_PANICS {
            return false;
        }
        self.panics.remove(&character);
        self.held.insert(character)
    }

    /// The characters held back, by id.
    pub(super) fn list(&self) -> Vec<CharacterId> {
        self.held.iter().copied().collect()
    }

    /// Lets `character` play again; whether it was held back. Its panics count from zero.
    pub(super) fn release(&mut self, character: CharacterId) -> bool {
        self.panics.remove(&character);
        self.held.remove(&character)
    }
}

impl<C: CharacterRepo + 'static> World<C> {
    /// Notes the character whose work an instance's panic interrupted.
    pub(super) fn note_culprit(&mut self, character: CharacterId, now: Instant) {
        if self.held_back.panicked(character, now) {
            tracing::error!(
                character_id = character.0,
                panics = HELD_AFTER_PANICS,
                window_s = PANIC_WINDOW.as_secs(),
                "a character made its instance panic again and is held back; release_character lets it play"
            );
        } else {
            tracing::error!(
                character_id = character.0,
                "an instance panicked while handling this character"
            );
        }
    }

    /// # Errors
    /// [`WorldError::HeldBack`] for a character that is held back.
    pub(super) fn may_enter(&self, character: CharacterId) -> Result<(), WorldError> {
        if self.held_back.held.contains(&character) {
            tracing::warn!(
                character_id = character.0,
                "entry refused: the character is held back"
            );
            return Err(WorldError::HeldBack(character));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALI: CharacterId = CharacterId(1);
    const KAAN: CharacterId = CharacterId(2);

    #[test]
    fn two_panics_within_the_window_hold_back() {
        let start = Instant::now();
        let at = |s: u64| start + Duration::from_secs(s);
        let mut held = HeldBack::default();
        assert!(!held.panicked(ALI, at(0)));
        assert!(!held.panicked(KAAN, at(1)), "each counts for itself");
        // The first panic is a window old: it no longer counts.
        let window = PANIC_WINDOW.as_secs();
        assert!(!held.panicked(ALI, at(window)));
        assert_eq!(held.panics.len(), 2, "Kaan's is one second younger");
        assert!(held.panicked(ALI, at(2 * window - 1)));
        assert_eq!(held.list(), [ALI]);
        assert!(held.panics.is_empty(), "bounded: old panics are forgotten");
    }

    #[test]
    fn a_released_character_starts_from_zero() {
        let now = Instant::now();
        let mut held = HeldBack::default();
        assert!(!held.panicked(ALI, now));
        assert!(held.panicked(ALI, now));
        assert!(held.release(ALI));
        assert!(!held.release(ALI));
        assert!(held.list().is_empty());
        assert!(!held.panicked(ALI, now));
    }
}

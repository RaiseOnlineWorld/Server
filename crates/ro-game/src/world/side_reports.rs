//! The violations the side services see (P9-288; Phase 8 plan Task 19: "a violation seen elsewhere arrives
//! as a message ... from a side service through `ro-server`'s wiring and `WorldHandle`"). World knows which
//! admission of the character is in the game and in which instance, and hands the violation there as an
//! [`InstanceInput::Violation`]; the instance compares the admission with the player's current one and its
//! rules judge it like an endpoint's report (`instance/policy.rs`).
//!
//! **Only a character in the game.** A character that is not in the game, or only being admitted, has no
//! admission an instance would take: the report is dropped. So nothing before a login counts, here too.

use super::World;
use crate::instance::InstanceInput;
use crate::violation::Violation;
use ro_db::CharacterRepo;
use ro_util::CharacterId;
use std::time::Instant;

impl<C: CharacterRepo + 'static> World<C> {
    /// `violation` of `character`, seen by a side service. Never waits: a full instance queue drops it.
    pub(super) fn on_side_violation(
        &self,
        character: CharacterId,
        mut violation: Violation,
        now: Instant,
    ) {
        let Some(in_game) = self.in_game.values().find(|p| p.character == character) else {
            tracing::debug!(
                character_id = character.0,
                kind = violation.kind.as_str(),
                "side-service violation of a character not in the game: dropped"
            );
            return;
        };
        let Some(registered) = self.registry.get(in_game.instance) else {
            return;
        };
        // The character is World's, whatever the report said.
        violation.context.character = Some(character);
        let report = InstanceInput::Violation {
            character,
            admission: in_game.admission,
            violation,
            at: now,
        };
        if registered.handle.tx.try_send(report).is_err() {
            tracing::debug!(
                character_id = character.0,
                kind = violation.kind.as_str(),
                "side-service violation dropped: the instance queue is full or closed"
            );
        }
    }
}

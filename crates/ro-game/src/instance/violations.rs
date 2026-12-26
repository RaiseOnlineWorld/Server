//! Where the instance records the violations of its players (R-SEC-3): every one of them goes through
//! [`ViolationRecorder`](crate::violation::ViolationRecorder), at the time of the tick that found it.

use super::Instance;
use crate::unit::PlayerId;
use crate::violation::{Severity, Violation, ViolationContext, ViolationKind};

impl Instance {
    /// Records `violation` and leaves it to the rules (`policy.rs`).
    pub(super) fn record_violation(&mut self, violation: &Violation) {
        self.policy.note(violation, self.tick_at);
        self.violations.record(violation, self.tick_at);
    }

    /// Records a violation of the client of player `id`.
    pub(super) fn record_client_violation(
        &mut self,
        id: PlayerId,
        kind: ViolationKind,
        severity: Severity,
        detail: &'static str,
    ) {
        let character = self.players.get(id).map(|placed| placed.player.character);
        self.record_violation(&Violation {
            kind,
            severity,
            context: ViolationContext {
                character,
                opcode: None,
                detail,
            },
        });
    }
}

//! Where a run stands (`EEVTRoomStatement`) and the only ways from one state to the next (Phase 7 Task 6).
//!
//! ```text
//! WaitingEvent → WaitingTeleport → WaitingStart → Started → WaitingPrepare → Running → Finished
//!                                                                          ↘ Paused → WaitingUnpause ↗
//! Finished → WatitingKickOut → Completed
//! ```
//!
//! Every state before `Finished` may also end at once: an operator stops the run, or everybody left.

use ro_protocol::enums::EevtRoomStatement as Statement;

/// The state of a run. It changes only by [`Self::advance`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoomState(Statement);

/// A step the table does not have. Nothing changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("a run does not go from {from:?} to {to:?}")]
pub struct NoSuchStep {
    /// Where it stands.
    pub from: Statement,
    /// Where it should have gone.
    pub to: Statement,
}

impl Default for RoomState {
    fn default() -> Self {
        Self(Statement::WaitingEvent)
    }
}

impl RoomState {
    /// The state itself.
    pub const fn statement(self) -> Statement {
        self.0
    }

    /// Whether the fight goes on: scores count and the clock runs.
    pub const fn is_running(self) -> bool {
        matches!(self.0, Statement::Running)
    }

    /// Whether the run is over: nothing of it changes the result any more.
    pub const fn is_over(self) -> bool {
        matches!(
            self.0,
            Statement::Finished | Statement::WatitingKickOut | Statement::Completed
        )
    }

    /// Goes on to `to`.
    ///
    /// # Errors
    /// [`NoSuchStep`]; the state stays.
    pub fn advance(&mut self, to: Statement) -> Result<(), NoSuchStep> {
        if !follows(self.0, to) {
            return Err(NoSuchStep { from: self.0, to });
        }
        self.0 = to;
        Ok(())
    }
}

/// Whether `to` comes after `from`.
const fn follows(from: Statement, to: Statement) -> bool {
    use Statement::{
        Completed, Finished, Paused, Running, Started, WaitingEvent, WaitingPrepare, WaitingStart,
        WaitingTeleport, WaitingUnpause, WatitingKickOut,
    };
    match from {
        WaitingEvent => matches!(to, WaitingTeleport | Finished),
        WaitingTeleport => matches!(to, WaitingStart | Finished),
        WaitingStart => matches!(to, Started | Finished),
        Started => matches!(to, WaitingPrepare | Finished),
        WaitingPrepare => matches!(to, Running | Finished),
        Running => matches!(to, Paused | Finished),
        Paused => matches!(to, WaitingUnpause | Finished),
        WaitingUnpause => matches!(to, Running | Finished),
        Finished => matches!(to, WatitingKickOut),
        WatitingKickOut => matches!(to, Completed),
        Completed => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Statement::{
        Completed, Finished, Paused, Running, Started, WaitingEvent, WaitingPrepare, WaitingStart,
        WaitingTeleport, WaitingUnpause, WatitingKickOut,
    };

    const ALL: [Statement; 11] = [
        WaitingEvent,
        WaitingTeleport,
        WaitingStart,
        Started,
        WaitingPrepare,
        Running,
        Paused,
        WaitingUnpause,
        Finished,
        WatitingKickOut,
        Completed,
    ];

    #[test]
    fn every_transition_outside_the_table_is_refused() {
        let way = [
            (WaitingEvent, WaitingTeleport),
            (WaitingTeleport, WaitingStart),
            (WaitingStart, Started),
            (Started, WaitingPrepare),
            (WaitingPrepare, Running),
            (Running, Paused),
            (Paused, WaitingUnpause),
            (WaitingUnpause, Running),
            (Finished, WatitingKickOut),
            (WatitingKickOut, Completed),
        ];
        let mut allowed = 0;
        for from in ALL {
            for to in ALL {
                let mut state = RoomState(from);
                let ends_early = to == Finished && !state.is_over();
                let expected = way.contains(&(from, to)) || ends_early;
                assert_eq!(state.advance(to).is_ok(), expected, "{from:?} {to:?}");
                assert_eq!(state.statement(), if expected { to } else { from });
                allowed += u32::from(expected);
            }
        }
        // ten steps of the way, and the end from the eight states before it
        assert_eq!(allowed, 18);
    }
}

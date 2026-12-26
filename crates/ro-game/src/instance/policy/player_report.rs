//! A player reports another one (`ServerReportingPlayer`, Phase 8 Task 20): one row in the history of the
//! reported account, for the GMs. Nothing follows by itself, and the reported player hears nothing: the
//! client's record for that (`ClientReceiveMacroReporting`) would name the reporter.

use super::super::Instance;
use crate::play_event::{PlayEvent, PlayEventKind};
use crate::unit::PlayerId;
use crate::violation::{Severity, Violation, ViolationContext, ViolationKind};
use ro_protocol::ue::ObjectRef;
use ro_util::AccountId;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// How long one report of a player about the same player counts. Guessed.
const SAME_AGAIN: Duration = Duration::from_secs(10 * 60);

/// The reports one player may make in that time. Guessed.
const MOST: usize = 10;

/// `ServerReportingPlayer(TargetPlayerCharacter, ReporterId)`, as the client sent it.
#[derive(Debug, Clone, PartialEq)]
pub struct ReportClaim {
    /// The pawn of the reported player.
    pub target: ObjectRef,
    /// Who reports, as the client says.
    pub reporter: i32,
}

/// Who reported whom, and when.
#[derive(Debug, Default)]
pub(super) struct Reports(HashMap<(AccountId, AccountId), Instant>);

impl Reports {
    /// Whether `by` may report `whom` at `now`; remembers it then.
    fn admit(&mut self, by: AccountId, whom: AccountId, now: Instant) -> bool {
        self.0
            .retain(|_, at| now.saturating_duration_since(*at) < SAME_AGAIN);
        let made = self.0.keys().filter(|(who, _)| *who == by).count();
        if made >= MOST || self.0.contains_key(&(by, whom)) {
            return false;
        }
        self.0.insert((by, whom), now);
        true
    }
}

impl Instance {
    /// Apply phase: `ServerReportingPlayer`.
    pub(in crate::instance) fn on_player_report(
        &mut self,
        id: PlayerId,
        claim: &ReportClaim,
        now: Instant,
    ) {
        let Some(reporter) = self.players.get(id).map(|placed| &placed.player) else {
            return;
        };
        let (by, character) = (reporter.account, reporter.character);
        // Which of its two numbers the client names is not proven; any other one is somebody else's.
        let own = [by.0, character.0].contains(&i64::from(claim.reporter));
        let target = self
            .player_of_pawn(&claim.target)
            .filter(|target| *target != id)
            .and_then(|target| self.players.get(target))
            .map(|placed| (placed.player.account, placed.player.character));
        let problem = match (own, target) {
            (false, _) => "report in the name of somebody else",
            (true, None) => "report of nobody in this channel",
            (true, Some((account, character))) => {
                if self.policy.player_reports.admit(by, account, now) {
                    self.note_play(PlayEvent {
                        account,
                        character,
                        what: PlayEventKind::Reported { by },
                    });
                }
                return;
            }
        };
        let violation = Violation {
            kind: ViolationKind::UnexpectedMessage,
            severity: Severity::Low,
            context: ViolationContext {
                character: Some(character),
                opcode: None,
                detail: problem,
            },
        };
        violation.count(self.violations.counters());
    }

    /// Hands an event to the history of its account. Never waits.
    pub(super) fn note_play(&self, event: PlayEvent) {
        let Some(log) = &self.policy.play_log else {
            return;
        };
        if log.try_send(event).is_err() {
            tracing::error!(
                account_id = event.account.0,
                "not written to the account's history: the queue is full or closed"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_player_is_reported_once_in_ten_minutes() {
        let start = Instant::now();
        let at = |s| start + Duration::from_secs(s);
        let mut reports = Reports::default();
        let (me, you) = (AccountId(1), AccountId(100));
        assert!(reports.admit(me, you, at(0)));
        assert!(!reports.admit(me, you, at(599)));
        assert!(reports.admit(AccountId(2), you, at(1)), "another reporter");
        assert!(reports.admit(me, you, at(600)));
        for other in 101..110 {
            assert!(reports.admit(me, AccountId(other), at(601)), "{other}");
        }
        assert!(!reports.admit(me, AccountId(110), at(602)), "ten at most");
    }
}

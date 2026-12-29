//! A player reports another one (`ServerReportingPlayer`, Phase 8 Task 20): one row in the history of the
//! reported account, for the GMs, and the report passed on to the reported player's client
//! (`ClientReceiveMacroReporting(ReporterId, IsGMReporter)`, P9-450). That client lists its reporters itself
//! and opens its macro-report captcha once [`crate::captcha::REPORTERS_FOR_CAPTCHA`] different players are on
//! the list (`docs/phase-9/re-matrix86-mmoplayercontroller.md` #18); the server keeps the same list
//! ([`crate::captcha::ReportedBy`]) and waits for the answer from then on. The client never shows the
//! reporter: `ReporterId` only keys its list; the server puts the reporting character's id there (K404 (1),
//! guessed). A report is passed on only while the server may ask the player for a macro captcha of its own:
//! not while it fishes, crafts or keeps its stall, not in Death Valley (patch notes 1.3.0 and 6.0.0), and not when
//! a development server turned the server's macro captchas off (K401 (3)); the report is noted in the history
//! all the same.

use super::super::Instance;
use crate::captcha::{OpenCaptcha, ReportedBy};
use crate::play_event::{PlayEvent, PlayEventKind};
use crate::unit::PlayerId;
use crate::violation::{Severity, Violation, ViolationContext, ViolationKind};
use ro_protocol::enums::ECaptchaType;
use ro_protocol::ue::ObjectRef;
use ro_util::{AccountId, CharacterId};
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
        let reporter_character = character;
        // Which of its two numbers the client names is not proven; any other one is somebody else's.
        let own = [by.0, character.0].contains(&i64::from(claim.reporter));
        let target = self
            .player_of_pawn(&claim.target)
            .filter(|target| *target != id)
            .and_then(|target| {
                let placed = self.players.get(target)?;
                Some((target, placed.player.account, placed.player.character))
            });
        let problem = match (own, target) {
            (false, _) => "report in the name of somebody else",
            (true, None) => "report of nobody in this channel",
            (true, Some((target, account, character))) => {
                if self.policy.player_reports.admit(by, account, now) {
                    self.note_play(PlayEvent {
                        account,
                        character,
                        what: PlayEventKind::Reported { by },
                    });
                    self.pass_report_on(target, reporter_character, now);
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

    /// Apply phase: the report by the character `reporter` goes on to the reported player `target` as
    /// `ClientReceiveMacroReporting(ReporterId, false)` with the reporter's character id (K404 (1), guessed: the
    /// client only keys its list with it and never reads it otherwise). A character id beyond the client's
    /// `int32` (never seen) is not passed on. When it makes the client open
    /// its macro-report captcha (the same list as the client's, [`ReportedBy`]), the server waits for its
    /// answer, as for a captcha it asked for itself; not while a captcha of another kind waits, which the
    /// server cannot follow twice.
    fn pass_report_on(&mut self, target: PlayerId, reporter: CharacterId, now: Instant) {
        let Ok(reporter) = i32::try_from(reporter.0) else {
            tracing::error!(
                character_id = reporter.0,
                "a reporter's id beyond the client's int32: the report is not passed on"
            );
            return;
        };
        if !self.server_may_ask_now(target, ECaptchaType::MacroReporting) {
            return;
        }
        let Some(session) = self.udp_session_mut(target).filter(|s| s.is_joined()) else {
            return;
        };
        session.report_macro(reporter, false);
        if self.policy.reported_by.get(target).is_none() {
            self.policy
                .reported_by
                .insert(target, ReportedBy::default());
        }
        let Some(opens) = self
            .policy
            .reported_by
            .get_mut(target)
            .map(|list| list.told(reporter, false))
        else {
            return;
        };
        if !opens || self.open_captcha(target).is_some() {
            return;
        }
        let kind = ECaptchaType::MacroReporting;
        if self.expect_captcha(
            target,
            OpenCaptcha {
                kind,
                opened_at: now,
            },
        ) {
            let reporters = self.policy.reported_by.get(target).map(ReportedBy::len);
            tracing::info!(
                ?target,
                ?reporters,
                "the client opens its captcha after the reports"
            );
        }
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

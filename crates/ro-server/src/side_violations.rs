//! The violations the side services see reach the player's instance (P9-288; Phase 8 plan Task 19: "a
//! violation seen elsewhere arrives as a message ... from a side service through `ro-server`'s wiring and
//! `WorldHandle`"). ro-social has its own kinds and knows no game crate (R-ARCH-5); here they become the
//! game's, and World hands them to the instance where the character plays, under its current admission
//! (`ro-game`, `world/side_reports.rs`).
//!
//! **What they may do.** Every kind comes as `Medium`: a flood or a malformed line can at most warn, a chat
//! type the service does not take or a clan claim of another character is only logged (the ceilings of
//! `violation_policy::rules`, `docs/phase-8/violation-policy.md`). A chat socket is bound by its address
//! for now (K128, K305 (4)), so a housemate of the player behind one address could cause them; that is
//! the reason for the ceiling, as for the datagrams. A socket without a known character never comes here.
//! The movement excuse (G-P8-55) concerns refused moves only; no side service judges a move.

use std::collections::HashMap;
use std::future::Future;
use std::time::Instant;

use ro_game::violation::{Severity, Violation, ViolationContext, ViolationKind};
use ro_game::violation_policy::CAUSE_GAP;
use ro_social::{SocialReport, SocialViolation};
use ro_util::CharacterId;
use tokio::sync::mpsc;

use crate::logging::subsystem;

/// Most (character, kind, check) whose last report is remembered (ours): above it, what is older than
/// [`CAUSE_GAP`] is forgotten.
const MAX_REMEMBERED: usize = 4096;

/// What a side service's violation is for the rules; `None` never reaches them.
pub fn game_violation(report: &SocialReport) -> Option<Violation> {
    let kind = match report.violation {
        SocialViolation::Flood => ViolationKind::FloodRate,
        SocialViolation::Malformed => ViolationKind::MalformedPacket,
        SocialViolation::UnexpectedType | SocialViolation::BindingMismatch => {
            ViolationKind::UnexpectedMessage
        }
        // A socket without a character: ro-social never reports it, and it names nobody.
        SocialViolation::Unbound => return None,
        // A refused event is counted only, as the zone's refused calls (K219 (7)); ro-social never reports it.
        SocialViolation::RefusedEvent => return None,
    };
    Some(Violation {
        kind,
        severity: Severity::Medium,
        context: ViolationContext {
            character: Some(CharacterId(report.character)),
            opcode: None,
            detail: report.detail,
        },
    })
}

/// One report of a cause a second at most, as the zone endpoints send them: no more count for a rule, and
/// a flood does not fill World's queue with what it is about.
#[derive(Debug, Default)]
pub struct ReportGap {
    last: HashMap<(i64, SocialViolation, &'static str), Instant>,
}

impl ReportGap {
    /// Whether `report` may go on at `now`.
    pub fn admits(&mut self, report: &SocialReport, now: Instant) -> bool {
        let key = (report.character, report.violation, report.detail);
        if self
            .last
            .get(&key)
            .is_some_and(|last| now.saturating_duration_since(*last) < CAUSE_GAP)
        {
            return false;
        }
        if self.last.len() >= MAX_REMEMBERED {
            self.last
                .retain(|_, last| now.saturating_duration_since(*last) < CAUSE_GAP);
        }
        self.last.insert(key, now);
        true
    }

    /// How many are remembered.
    pub fn len(&self) -> usize {
        self.last.len()
    }

    /// Whether none is remembered.
    pub fn is_empty(&self) -> bool {
        self.last.is_empty()
    }
}

/// Hands the side services' `reports` on with `report` (World's [`ro_game::world::WorldHandle::report_side_violation`])
/// until `stop` resolves or the side services end. Never waits for World: `report` drops what does not fit.
pub async fn forward_side_violations(
    mut reports: mpsc::Receiver<SocialReport>,
    report: impl Fn(CharacterId, Violation) -> bool,
    stop: impl Future<Output = ()>,
) {
    let mut gap = ReportGap::default();
    tokio::pin!(stop);
    loop {
        tokio::select! {
            () = &mut stop => return,
            next = reports.recv() => {
                let Some(next) = next else { return };
                if !gap.admits(&next, Instant::now()) {
                    continue;
                }
                let Some(violation) = game_violation(&next) else {
                    continue;
                };
                if !report(CharacterId(next.character), violation) {
                    tracing::debug!(
                        target: subsystem::SOCIAL,
                        character_id = next.character,
                        kind = violation.kind.as_str(),
                        "side-service violation dropped: World's queue is full or closed"
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use super::*;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    fn report(character: i64, violation: SocialViolation, detail: &'static str) -> SocialReport {
        SocialReport {
            character,
            violation,
            service: "chat",
            detail,
        }
    }

    #[test]
    fn every_reported_kind_has_its_game_kind_and_at_most_a_warning() {
        let cases = [
            (SocialViolation::Flood, Some(ViolationKind::FloodRate)),
            (
                SocialViolation::Malformed,
                Some(ViolationKind::MalformedPacket),
            ),
            (
                SocialViolation::UnexpectedType,
                Some(ViolationKind::UnexpectedMessage),
            ),
            (
                SocialViolation::BindingMismatch,
                Some(ViolationKind::UnexpectedMessage),
            ),
            (SocialViolation::Unbound, None),
            (SocialViolation::RefusedEvent, None),
        ];
        let mut mapped = 0;
        for (social, kind) in cases {
            let violation = game_violation(&report(801, social, "check"));
            assert_eq!(violation.map(|v| v.kind), kind, "{social:?}");
            if let Some(violation) = violation {
                mapped += 1;
                assert_eq!(violation.severity, Severity::Medium);
                assert_eq!(violation.context.character, Some(CharacterId(801)));
                assert_eq!(violation.context.detail, "check");
                assert!(
                    ro_game::violation_policy::ceiling(violation.kind, violation.severity)
                        <= ro_game::violation_policy::Step::Warn,
                    "{social:?}"
                );
            }
        }
        assert_eq!(mapped, 4, "vacuum guard");
    }

    #[test]
    fn one_cause_goes_on_once_a_second() {
        let mut gap = ReportGap::default();
        let start = Instant::now();
        let flood = report(801, SocialViolation::Flood, "over the rate");
        let other_check = report(801, SocialViolation::Flood, "registrations over the rate");
        let other_player = report(802, SocialViolation::Flood, "over the rate");
        let mut passed = 0;
        for ms in 0..2_000 {
            if gap.admits(&flood, start + Duration::from_millis(ms)) {
                passed += 1;
            }
        }
        assert_eq!(passed, 2);
        assert!(gap.admits(&other_check, start));
        assert!(gap.admits(&other_player, start));
    }

    #[test]
    fn the_remembered_causes_stay_bounded() {
        let mut gap = ReportGap::default();
        let start = Instant::now();
        let over = i64::try_from(MAX_REMEMBERED).unwrap() + 10;
        for character in 0..over {
            assert!(gap.admits(&report(character, SocialViolation::Flood, "x"), start));
        }
        let later = start + CAUSE_GAP;
        assert!(gap.admits(&report(-1, SocialViolation::Flood, "x"), later));
        assert!(gap.len() <= MAX_REMEMBERED, "{}", gap.len());
        assert!(!gap.is_empty());
    }

    #[tokio::test]
    async fn the_forwarder_hands_on_the_mapped_violations_and_drops_the_unbound() {
        let (tx, rx) = mpsc::channel(8);
        let got = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&got);
        let task = tokio::spawn(forward_side_violations(
            rx,
            move |character, violation| {
                seen.lock().unwrap().push((character, violation.kind));
                true
            },
            std::future::pending(),
        ));
        tx.send(report(801, SocialViolation::Unbound, "x"))
            .await
            .unwrap();
        tx.send(report(801, SocialViolation::Flood, "over the rate"))
            .await
            .unwrap();
        tx.send(report(801, SocialViolation::Flood, "over the rate"))
            .await
            .unwrap();
        drop(tx);
        task.await.unwrap();
        assert_eq!(
            *got.lock().unwrap(),
            [(CharacterId(801), ViolationKind::FloodRate)]
        );
    }
}

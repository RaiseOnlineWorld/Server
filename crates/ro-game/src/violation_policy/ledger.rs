//! What counts against one player, and the verdict on each new violation.

use super::rules::Rules;
use super::{Signature, Standing, Step};
use crate::violation::{Violation, ViolationKind};
use std::collections::{BTreeMap, VecDeque};
use std::fmt;
use std::time::{Duration, Instant};

/// Violations closer together than this have one cause and count once for a rule. The client sends its
/// position five times a second, and a correction takes a moment to arrive (guessed: the shortest time
/// between two corrections, `movement.correction_min_interval_ms`).
pub const CAUSE_GAP: Duration = Duration::from_secs(1);

/// Most kicks that are remembered of one account.
pub(super) const MAX_KICKS: usize = 16;

/// The longest text of `game.account_event.detail`, in characters.
const DETAIL_CHARS: usize = 200;

/// One counted violation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Mark {
    at: Instant,
    signature: Signature,
}

/// One kick that the rules gave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kick {
    /// When.
    pub at: Instant,
    /// For what kind.
    pub kind: ViolationKind,
    /// The last violation before it; not known of a kick from before the server's start.
    pub signature: Option<Signature>,
}

/// Why a rule took a step: enough to tell a player or a GM what happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Finding {
    /// The step of the rule.
    pub step: Step,
    /// The violation that filled the count.
    pub violation: Violation,
    /// How many counted.
    pub count: usize,
    /// The time from the first of them to the last.
    pub within: Duration,
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: {} counted {} times in {} s; last: {}",
            self.step.as_str(),
            self.violation.kind.as_str(),
            self.count,
            self.within.as_secs(),
            self.violation.context.detail
        )?;
        if let Some(opcode) = self.violation.context.opcode {
            write!(f, " (opcode {opcode:#04x})")?;
        }
        Ok(())
    }
}

impl Finding {
    /// The text for `game.account_event.detail`. It holds our own words and numbers only. Not for the
    /// tick (R-RUST-7).
    pub fn record_text(&self) -> String {
        self.to_string().chars().take(DETAIL_CHARS).collect()
    }
}

/// What follows from a violation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Verdict {
    /// What the server does.
    pub step: Step,
    /// What a rule asked for and [`super::PolicySettings::highest_step`] holds back.
    pub withheld: Option<Step>,
    /// The rule's reason, for a warning, a kick or a step held back.
    pub finding: Option<Finding>,
    /// The account was kicked often enough to be put before a GM.
    pub review: bool,
}

/// The marks and kicks of one account.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Ledger {
    /// By the number of the rule; the oldest first.
    marks: BTreeMap<usize, VecDeque<Mark>>,
    /// By the number of the rule: when it was last marked. A full count clears the marks, but a
    /// violation within [`CAUSE_GAP`] of the last one is still the same cause and begins no new count.
    last_marked: BTreeMap<usize, Instant>,
    /// The oldest first.
    kicks: VecDeque<Kick>,
    /// Refused moves do not count before.
    moves_excused_until: Option<Instant>,
    /// Nothing on the ledger counts from then on; `None` while nothing was ever written on it.
    counts_until: Option<Instant>,
}

impl Ledger {
    /// Judges `violation` at `now`. `crowd`: the same violation comes from many players
    /// ([`super::Crowd::is_paused`]). The caller logs and counts every violation, whatever the verdict.
    pub fn judge(
        &mut self,
        violation: &Violation,
        standing: Standing,
        crowd: bool,
        now: Instant,
        rules: &Rules,
    ) -> Verdict {
        let corrected =
            standing != Standing::FullGm && rules.corrects(violation.kind, violation.severity);
        let base = if corrected { Step::Correct } else { Step::Log };
        let mut verdict = Verdict {
            step: base,
            withheld: None,
            finding: None,
            review: false,
        };
        if crowd || self.is_excused(violation.kind, standing, now) {
            return verdict;
        }
        let Some(finding) = self.count(violation, now, rules) else {
            return verdict;
        };
        verdict.finding = Some(finding);
        if finding.step > rules.highest {
            verdict.withheld = Some(finding.step);
            // A kick held back is at least a warning, where warnings are allowed.
            if rules.highest == Step::Warn {
                verdict.step = Step::Warn;
            }
            return verdict;
        }
        verdict.step = base.max(finding.step);
        if verdict.step == Step::Kick {
            self.count_until(now, rules.review_window);
            self.add_kick(Kick {
                at: now,
                kind: violation.kind,
                signature: Some(Signature::of(violation)),
            });
            verdict.review = self.kicks(now, rules).count() >= rules.review_kicks;
        }
        verdict
    }

    /// Counts the violation for every rule it fits and gives the hardest one whose count is full. That
    /// rule begins again from zero.
    fn count(&mut self, violation: &Violation, now: Instant, rules: &Rules) -> Option<Finding> {
        let mut hardest: Option<Finding> = None;
        for (number, rule) in rules.counted.iter().enumerate() {
            if rule.kind != violation.kind || violation.severity < rule.severity {
                continue;
            }
            let marks = self.marks.entry(number).or_default();
            marks.retain(|mark| now.saturating_duration_since(mark.at) < rule.window);
            let same_cause = self
                .last_marked
                .get(&number)
                .is_some_and(|last| now.saturating_duration_since(*last) < CAUSE_GAP);
            if same_cause {
                continue;
            }
            self.last_marked.insert(number, now);
            marks.push_back(Mark {
                at: now,
                signature: Signature::of(violation),
            });
            let until = crate::deadline::lock_until(now, rule.window);
            self.counts_until = Some(self.counts_until.map_or(until, |at| at.max(until)));
            if marks.len() < rule.count {
                continue;
            }
            let first = marks.front().map_or(now, |mark| mark.at);
            marks.clear();
            if hardest.is_none_or(|found| found.step < rule.step) {
                hardest = Some(Finding {
                    step: rule.step,
                    violation: *violation,
                    count: rule.count,
                    within: now.saturating_duration_since(first),
                });
            }
        }
        hardest
    }

    fn is_excused(&self, kind: ViolationKind, standing: Standing, now: Instant) -> bool {
        match standing {
            Standing::FullGm => return true,
            Standing::LimitedGm if kind == ViolationKind::UnauthorizedGm => return true,
            _ => {}
        }
        let a_move = matches!(
            kind,
            ViolationKind::SpeedExceeded | ViolationKind::InvalidPosition
        );
        a_move && self.moves_excused_until.is_some_and(|until| now < until)
    }

    /// Refused moves do not count for `time` from `now`. For everything that lets an honest client and the
    /// server disagree about the position for a moment: the entry, a teleport, a channel change, a push,
    /// a change of speed (a buff's end, a mount, a GM's edit of an item or a skill), a silent line that
    /// comes back, a tick of ours that came late. An earlier, longer excuse stays.
    pub fn excuse_moves(&mut self, now: Instant, time: Duration) {
        let until = crate::deadline::lock_until(now, time);
        self.moves_excused_until = Some(
            self.moves_excused_until
                .map_or(until, |earlier| earlier.max(until)),
        );
    }

    fn count_until(&mut self, now: Instant, window: Duration) {
        let until = crate::deadline::lock_until(now, window);
        self.counts_until = Some(self.counts_until.map_or(until, |at| at.max(until)));
    }

    /// Whether something may still count at `now`. Needs no rules, so World can ask; it errs on the side
    /// of keeping.
    pub fn may_count(&self, now: Instant) -> bool {
        self.counts_until.is_some_and(|until| now < until)
    }

    /// Strikes out everything that `cause` brought: it was our fault.
    pub fn withdraw(&mut self, cause: &Signature) {
        for marks in self.marks.values_mut() {
            marks.retain(|mark| mark.signature != *cause);
        }
        self.kicks.retain(|kick| kick.signature != Some(*cause));
    }

    /// Remembers a kick from before the server's start (`game.account_event`), `ago` before `now`. The
    /// caller gives the oldest first, before the player's first violation.
    pub fn restore_kick(
        &mut self,
        kind: ViolationKind,
        ago: Duration,
        now: Instant,
        rules: &Rules,
    ) {
        self.count_until(now, rules.review_window);
        // A clock that began later than the kick: it happened at the earliest time it knows, now.
        let at = now.checked_sub(ago).unwrap_or(now);
        self.add_kick(Kick {
            at,
            kind,
            signature: None,
        });
    }

    /// The kicks that still count, the oldest first: what a GM sees with the case.
    pub fn kicks(&self, now: Instant, rules: &Rules) -> impl Iterator<Item = &Kick> {
        let window = rules.review_window;
        self.kicks
            .iter()
            .filter(move |kick| now.saturating_duration_since(kick.at) < window)
    }

    fn add_kick(&mut self, kick: Kick) {
        if self.kicks.len() >= MAX_KICKS {
            self.kicks.pop_front();
        }
        self.kicks.push_back(kick);
    }

    /// Whether nothing counts any more at `now`: the ledger can be thrown away.
    pub fn is_clean(&self, now: Instant, rules: &Rules) -> bool {
        let marked = rules.counted.iter().enumerate().any(|(number, rule)| {
            self.marks.get(&number).is_some_and(|marks| {
                marks
                    .iter()
                    .any(|mark| now.saturating_duration_since(mark.at) < rule.window)
            })
        });
        !marked && self.kicks(now, rules).next().is_none()
    }

    /// The time of the last thing that counted.
    pub(super) fn last_at(&self) -> Option<Instant> {
        let marks = self.marks.values().filter_map(|marks| marks.back());
        marks
            .map(|mark| mark.at)
            .chain(self.kicks.back().map(|kick| kick.at))
            .max()
    }
}

#[cfg(test)]
pub(super) mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use super::super::PolicySettings;
    use super::*;
    use crate::violation::{Severity, ViolationContext};

    const MOVE: &str = "move farther than the effective speed allows";

    pub fn violation(kind: ViolationKind, severity: Severity, detail: &'static str) -> Violation {
        Violation {
            kind,
            severity,
            context: ViolationContext {
                character: None,
                opcode: None,
                detail,
            },
        }
    }

    pub fn speeding() -> Violation {
        violation(ViolationKind::SpeedExceeded, Severity::Medium, MOVE)
    }

    pub fn rules(highest_step: Step) -> Rules {
        PolicySettings {
            highest_step,
            ..PolicySettings::default()
        }
        .rules()
        .unwrap()
    }

    /// One refused move every `every_ms`, `moves` of them; the times and verdicts above a correction.
    fn drive(
        ledger: &mut Ledger,
        rules: &Rules,
        start: Instant,
        every_ms: u64,
        moves: u64,
    ) -> Vec<(u64, Verdict)> {
        (0..moves)
            .filter_map(|n| {
                let at = n * every_ms;
                let now = start + Duration::from_millis(at);
                let verdict = ledger.judge(&speeding(), Standing::Player, false, now, rules);
                assert!(
                    verdict.step >= Step::Correct,
                    "every refused move is corrected"
                );
                (verdict.step > Step::Correct).then_some((at, verdict))
            })
            .collect()
    }

    /// A client that ignores every correction, five moves a second.
    #[test]
    fn too_many_refused_moves_kick() {
        let rules = rules(Step::Kick);
        let mut ledger = Ledger::default();
        let steps = drive(&mut ledger, &rules, Instant::now(), 200, 100);
        let steps: Vec<_> = steps.iter().map(|(at, v)| (*at, v.step)).collect();
        assert_eq!(
            steps,
            [(9_000, Step::Warn), (19_000, Step::Kick)],
            "ten marks at one a second, then twenty"
        );
    }

    /// One bad moment every four seconds for ten minutes: fifteen marks in any minute warn, never kick.
    #[test]
    fn a_spread_of_refused_moves_does_not_kick() {
        let rules = rules(Step::Kick);
        let mut ledger = Ledger::default();
        let steps = drive(&mut ledger, &rules, Instant::now(), 4_000, 150);
        assert!(!steps.is_empty(), "vacuum guard: it was warned");
        assert!(steps.iter().all(|(_, v)| v.step == Step::Warn));
        // One every seven seconds is not even worth a warning.
        let mut ledger = Ledger::default();
        assert_eq!(
            drive(&mut ledger, &rules, Instant::now(), 7_000, 100).len(),
            0
        );
    }

    /// A line hangs for a while and forty moves arrive at once: one mark.
    #[test]
    fn a_burst_of_one_cause_counts_once() {
        let rules = rules(Step::Kick);
        let mut ledger = Ledger::default();
        let start = Instant::now();
        assert_eq!(drive(&mut ledger, &rules, start, 20, 40).len(), 0);
        for marks in ledger.marks.values() {
            assert_eq!(marks.len(), 1);
        }
    }

    #[test]
    fn a_gm_is_never_kicked_for_movement() {
        let rules = rules(Step::Kick);
        let mut ledger = Ledger::default();
        let start = Instant::now();
        for s in 0..100 {
            let now = start + Duration::from_secs(s);
            let verdict = ledger.judge(&speeding(), Standing::FullGm, false, now, &rules);
            assert_eq!(verdict.step, Step::Log);
        }
        assert!(ledger.is_clean(start, &rules));
    }

    /// The panel's button of a limited GM is refused, not punished; the same call of a player is.
    #[test]
    fn a_limited_gm_may_press_a_button() {
        let rules = rules(Step::Kick);
        let call = violation(ViolationKind::UnauthorizedGm, Severity::High, "gm panel");
        let last = |standing| {
            let mut ledger = Ledger::default();
            let start = Instant::now();
            (0..3).fold(Step::Log, |_, s| {
                let now = start + Duration::from_secs(s);
                ledger.judge(&call, standing, false, now, &rules).step
            })
        };
        assert_eq!(last(Standing::LimitedGm), Step::Log);
        assert_eq!(last(Standing::Player), Step::Kick);
    }

    /// Before the user has chosen, nothing above a correction happens, and the log says what would.
    #[test]
    fn a_step_above_the_setting_is_named_and_not_taken() {
        for (highest, taken) in [(Step::Correct, Step::Correct), (Step::Warn, Step::Warn)] {
            let rules = rules(highest);
            let mut ledger = Ledger::default();
            let start = Instant::now();
            let mut withheld = Vec::new();
            for s in 0..20 {
                let now = start + Duration::from_secs(s);
                let verdict = ledger.judge(&speeding(), Standing::Player, false, now, &rules);
                assert!(verdict.step <= highest);
                if let Some(step) = verdict.withheld {
                    assert_eq!(verdict.step, taken);
                    withheld.push(step);
                }
            }
            assert_eq!(withheld.last(), Some(&Step::Kick), "{highest:?}");
            assert_eq!(ledger.kicks(start, &rules).count(), 0);
        }
        let rules = rules(Step::Log);
        let verdict =
            Ledger::default().judge(&speeding(), Standing::Player, false, Instant::now(), &rules);
        assert_eq!(verdict.step, Step::Log, "not even corrected");
    }

    #[test]
    fn an_excused_move_is_corrected_and_not_counted() {
        let rules = rules(Step::Kick);
        let mut ledger = Ledger::default();
        let start = Instant::now();
        ledger.excuse_moves(start, Duration::from_secs(5));
        ledger.excuse_moves(start, Duration::from_secs(1));
        let at = |ms| start + Duration::from_millis(ms);
        let verdict = ledger.judge(&speeding(), Standing::Player, false, at(4_999), &rules);
        assert_eq!(verdict.step, Step::Correct);
        assert!(
            ledger.is_clean(at(4_999), &rules),
            "the longer excuse holds"
        );
        ledger.judge(&speeding(), Standing::Player, false, at(5_000), &rules);
        assert!(!ledger.is_clean(at(5_000), &rules));
        // It is about moves only.
        let mut ledger = Ledger::default();
        ledger.excuse_moves(start, Duration::from_secs(5));
        let bad = violation(ViolationKind::MalformedPacket, Severity::High, "bad");
        ledger.judge(&bad, Standing::Player, false, start, &rules);
        assert!(!ledger.is_clean(start, &rules));
    }

    #[test]
    fn marks_fade_after_their_window() {
        let rules = rules(Step::Kick);
        let mut ledger = Ledger::default();
        let start = Instant::now();
        ledger.judge(&speeding(), Standing::Player, false, start, &rules);
        assert!(!ledger.is_clean(start + Duration::from_millis(59_999), &rules));
        assert!(ledger.is_clean(start + Duration::from_secs(60), &rules));
    }

    /// Kicked, back, kicked again: the third time in a day a GM gets the case. A ban is not a step.
    #[test]
    fn repeated_kicks_go_to_a_gm() {
        let rules = rules(Step::Kick);
        let start = Instant::now();
        let mut ledger = Ledger::default();
        ledger.restore_kick(ViolationKind::SpeedExceeded, Duration::ZERO, start, &rules);
        let mut kicks = Vec::new();
        for s in 0..40 {
            let now = start + Duration::from_secs(s);
            let verdict = ledger.judge(&speeding(), Standing::Player, false, now, &rules);
            if verdict.step == Step::Kick {
                kicks.push((s, verdict.review));
            }
        }
        assert_eq!(kicks, [(19, false), (39, true)]);
        // A day later only the last two would count, and then none.
        let day = Duration::from_secs(24 * 3_600);
        assert_eq!(ledger.kicks(start + day, &rules).count(), 2);
        let later = start + day + Duration::from_secs(39);
        assert_eq!(ledger.kicks(later, &rules).count(), 0);
        assert!(ledger.is_clean(later, &rules));
    }

    #[test]
    fn a_withdrawn_cause_leaves_the_others() {
        let rules = rules(Step::Kick);
        let start = Instant::now();
        let mut ledger = Ledger::default();
        for s in 0..20 {
            let now = start + Duration::from_secs(s);
            ledger.judge(&speeding(), Standing::Player, false, now, &rules);
        }
        let now = start + Duration::from_secs(20);
        assert_eq!(ledger.kicks(now, &rules).count(), 1);
        let other = violation(ViolationKind::MalformedPacket, Severity::Medium, "slot");
        ledger.judge(&other, Standing::Player, false, now, &rules);
        ledger.withdraw(&Signature::of(&speeding()));
        assert_eq!(ledger.kicks(now, &rules).count(), 0);
        assert!(!ledger.is_clean(now, &rules), "the other mark stays");
        ledger.withdraw(&Signature::of(&other));
        assert!(ledger.is_clean(now, &rules));
    }

    /// The reason names the rule in words a person can follow, and fits its column.
    #[test]
    fn a_verdict_explains_itself() {
        let rules = rules(Step::Kick);
        let mut ledger = Ledger::default();
        let steps = drive(&mut ledger, &rules, Instant::now(), 1_000, 20);
        let (_, kick) = steps.last().unwrap();
        assert_eq!(
            kick.finding.unwrap().record_text(),
            "kick: speed_exceeded counted 20 times in 19 s; last: move farther than the effective speed allows"
        );
        let long = Finding {
            step: Step::Warn,
            violation: violation(
                ViolationKind::MalformedPacket,
                Severity::Medium,
                "ä detail that is longer than the column, ä detail that is longer than the column, ä detail that is longer than the column, ä detail that is longer than the column, ä detail that is longer than the column",
            ),
            count: 1,
            within: Duration::ZERO,
        };
        assert_eq!(long.record_text().chars().count(), 200);
    }
}

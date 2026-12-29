//! The rules of the configuration (`[violation]` and `[[violation_rule]]`) and their check.

use super::{CrowdSettings, Step};
use crate::violation::{Severity, ViolationKind};
use serde::Deserialize;
use std::time::Duration;

/// Most rules of a configuration (our bound: each one costs a player with violations some memory).
pub const MAX_RULES: usize = 32;

/// The highest count of a rule (our bound, as [`MAX_RULES`]).
pub const MAX_COUNT: u32 = 120;

/// The longest window of a rule, in seconds (our bound): what is older says nothing about now.
const MAX_WINDOW_S: u32 = 3_600;

/// The hardest step any rule may take for a violation. The reasons are in
/// `docs/phase-8/violation-policy.md`.
pub const fn ceiling(kind: ViolationKind, severity: Severity) -> Step {
    use Severity::{High, Low, Medium};
    use ViolationKind as K;
    match (kind, severity) {
        // `Low` means that an honest client is a likely cause.
        (_, Low)
        // Most likely a gap of ours or a new client; a wrong button of a demoted GM; a race between two
        // honest messages; a catalog row whose level is a guess.
        | (K::UnknownOpcode, _)
        | (K::UnexpectedMessage | K::UnauthorizedGm | K::RefusedCall, Medium)
        // The server's own fault.
        | (K::DuplicateItem, _)
        // The player's machine says it, and anybody can forge it.
        | (K::ClientReport, _) => Step::Log,
        // Our map can be wrong. Phase 8 Task 18 may raise it after its walk over the real maps.
        (K::InvalidPosition, _) => Step::Correct,
        // An old client, or a decoder of ours that is wrong. The endpoint closes a real flood itself.
        (K::MalformedPacket, Medium) | (K::FloodRate, _) => Step::Warn,
        (K::SpeedExceeded, _)
        | (
            K::MalformedPacket | K::UnexpectedMessage | K::UnauthorizedGm | K::RefusedCall,
            High,
        ) => Step::Kick,
    }
}

/// `[[violation_rule]]`: `count` violations of `kind`, at least as serious as `severity`, within
/// `window_s` lead to `action`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleSetting {
    /// [`ViolationKind::as_str`].
    pub kind: String,
    /// [`Severity::as_str`]: the lowest one that counts.
    pub severity: String,
    /// How many.
    pub count: u32,
    /// In how many seconds.
    pub window_s: u32,
    /// What follows.
    pub action: Step,
}

/// The settings of the policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicySettings {
    /// The hardest step the server takes by itself (K240 (3)).
    pub highest_step: Step,
    /// The rules.
    pub rules: Vec<RuleSetting>,
    /// So many kicks within [`Self::review_window_h`] put the account on the GMs' list.
    pub review_kicks: u32,
    /// In hours.
    pub review_window_h: u32,
    /// When a violation of many is our fault, inside one instance.
    pub crowd: CrowdSettings,
}

impl Default for PolicySettings {
    /// Guessed (`docs/phase-8/guessed-values.md`), but for the two corrections, which are K113 Q8.
    fn default() -> Self {
        let rule = |kind: ViolationKind, severity: Severity, count, window_s, action| RuleSetting {
            kind: kind.as_str().to_owned(),
            severity: severity.as_str().to_owned(),
            count,
            window_s,
            action,
        };
        use Severity::{High, Medium};
        use ViolationKind as K;
        Self {
            highest_step: Step::Correct,
            rules: vec![
                rule(K::SpeedExceeded, Medium, 1, 1, Step::Correct),
                rule(K::InvalidPosition, Medium, 1, 1, Step::Correct),
                rule(K::SpeedExceeded, Medium, 10, 60, Step::Warn),
                rule(K::SpeedExceeded, Medium, 20, 60, Step::Kick),
                rule(K::MalformedPacket, Medium, 10, 60, Step::Warn),
                rule(K::FloodRate, Medium, 10, 60, Step::Warn),
                rule(K::MalformedPacket, High, 3, 60, Step::Kick),
                rule(K::UnexpectedMessage, High, 3, 60, Step::Kick),
                rule(K::UnauthorizedGm, High, 3, 60, Step::Kick),
                rule(K::RefusedCall, High, 3, 60, Step::Kick),
            ],
            review_kicks: 3,
            review_window_h: 24,
            crowd: CrowdSettings::INSTANCE,
        }
    }
}

/// Why the rules are refused; the server does not start with them.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RuleError {
    /// No kind has this name.
    #[error("violation_rule: unknown kind {0:?}")]
    Kind(String),
    /// No severity has this name.
    #[error("violation_rule: unknown severity {0:?}")]
    Severity(String),
    /// More rules than [`MAX_RULES`].
    #[error("violation_rule: {0} rules, at most {MAX_RULES}")]
    TooMany(usize),
    /// A count or a window outside its bounds.
    #[error(
        "violation_rule {kind}: count {count} in {window_s} s; count 1 to {MAX_COUNT}, window 1 to {MAX_WINDOW_S} s"
    )]
    Bounds {
        /// The rule's kind.
        kind: &'static str,
        /// Its count.
        count: u32,
        /// Its window.
        window_s: u32,
    },
    /// At most one violation a second counts, so the count can never be reached.
    #[error(
        "violation_rule {kind}: {count} can never be reached in {window_s} s, one a second counts"
    )]
    Unreachable {
        /// The rule's kind.
        kind: &'static str,
        /// Its count.
        count: u32,
        /// Its window.
        window_s: u32,
    },
    /// The action is harder than an honest player's protection allows.
    #[error("violation_rule {kind} ({severity}): {} is too hard, at most {}", action.as_str(), ceiling.as_str())]
    TooHard {
        /// The rule's kind.
        kind: &'static str,
        /// The lowest severity it counts.
        severity: &'static str,
        /// What it asks for.
        action: Step,
        /// What is allowed.
        ceiling: Step,
    },
    /// Only a move can be corrected, and each refused one is: such a rule has the count 1.
    #[error("violation_rule {kind}: correct is for refused moves, with count 1")]
    Correct {
        /// The rule's kind.
        kind: &'static str,
    },
    /// The GMs' list needs at least one kick and one hour, and at most 16 kicks and 720 hours.
    #[error("violation.review_kicks {kicks} in {hours} h is out of range")]
    Review {
        /// The kicks.
        kicks: u32,
        /// The hours.
        hours: u32,
    },
}

/// A checked rule that counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CountRule {
    /// What it counts.
    pub kind: ViolationKind,
    /// The lowest severity that counts.
    pub severity: Severity,
    /// How many.
    pub count: usize,
    /// Within.
    pub window: Duration,
    /// What follows.
    pub step: Step,
}

/// The checked rules. They stay the same as long as the server runs: a ledger names them by number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rules {
    pub(super) corrected: Vec<(ViolationKind, Severity)>,
    pub(super) counted: Vec<CountRule>,
    pub(super) highest: Step,
    pub(super) review_kicks: usize,
    pub(super) review_window: Duration,
}

impl Rules {
    /// How long a kick counts.
    pub fn review_window(&self) -> Duration {
        self.review_window
    }

    /// From how many kicks in [`Self::review_window`] an account is put before a GM.
    pub fn review_kicks(&self) -> usize {
        self.review_kicks
    }
}

impl PolicySettings {
    /// Checks the settings.
    ///
    /// # Errors
    /// [`RuleError`].
    pub fn rules(&self) -> Result<Rules, RuleError> {
        if self.rules.len() > MAX_RULES {
            return Err(RuleError::TooMany(self.rules.len()));
        }
        let review = RuleError::Review {
            kicks: self.review_kicks,
            hours: self.review_window_h,
        };
        let review_kicks = usize::try_from(self.review_kicks)
            .ok()
            .filter(|kicks| (1..=super::ledger::MAX_KICKS).contains(kicks));
        // A month at most: the clock holds it, and an older kick says nothing.
        let (Some(review_kicks), 1..=720) = (review_kicks, self.review_window_h) else {
            return Err(review);
        };
        let mut rules = Rules {
            corrected: Vec::new(),
            counted: Vec::new(),
            highest: self.highest_step,
            review_kicks,
            review_window: Duration::from_secs(u64::from(self.review_window_h) * 3_600),
        };
        for setting in &self.rules {
            rules.add(setting)?;
        }
        Ok(rules)
    }
}

impl Rules {
    fn add(&mut self, setting: &RuleSetting) -> Result<(), RuleError> {
        let kind = ViolationKind::ALL
            .into_iter()
            .find(|kind| kind.as_str() == setting.kind)
            .ok_or_else(|| RuleError::Kind(setting.kind.clone()))?;
        let severity = Severity::ALL
            .into_iter()
            .find(|severity| severity.as_str() == setting.severity)
            .ok_or_else(|| RuleError::Severity(setting.severity.clone()))?;
        let (count, window_s) = (setting.count, setting.window_s);
        let name = kind.as_str();
        if !(1..=MAX_COUNT).contains(&count) || !(1..=MAX_WINDOW_S).contains(&window_s) {
            return Err(RuleError::Bounds {
                kind: name,
                count,
                window_s,
            });
        }
        // The rule also counts everything more serious, so the mildest severity decides.
        let allowed = ceiling(kind, severity);
        if setting.action > allowed {
            return Err(RuleError::TooHard {
                kind: name,
                severity: severity.as_str(),
                action: setting.action,
                ceiling: allowed,
            });
        }
        match setting.action {
            // Everything is logged anyway: the rule only says that this is meant.
            Step::Log => {}
            Step::Correct => {
                let a_move = matches!(
                    kind,
                    ViolationKind::SpeedExceeded | ViolationKind::InvalidPosition
                );
                if !a_move || count != 1 {
                    return Err(RuleError::Correct { kind: name });
                }
                self.corrected.push((kind, severity));
            }
            Step::Warn | Step::Kick => {
                if count > window_s {
                    return Err(RuleError::Unreachable {
                        kind: name,
                        count,
                        window_s,
                    });
                }
                self.counted.push(CountRule {
                    kind,
                    severity,
                    count: usize::try_from(count).unwrap_or(usize::MAX),
                    window: Duration::from_secs(u64::from(window_s)),
                    step: setting.action,
                });
            }
        }
        Ok(())
    }

    /// Whether a refused move of `kind` is corrected.
    pub(super) fn corrects(&self, kind: ViolationKind, severity: Severity) -> bool {
        self.highest >= Step::Correct
            && self
                .corrected
                .iter()
                .any(|(k, lowest)| *k == kind && severity >= *lowest)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use super::*;

    fn with(rule: &str) -> Result<Rules, RuleError> {
        let setting: RuleSetting = toml::from_str(rule).unwrap();
        PolicySettings {
            rules: vec![setting],
            ..PolicySettings::default()
        }
        .rules()
    }

    fn rule(kind: &str, severity: &str, count: u32, window_s: u32, action: &str) -> String {
        format!(
            "kind = \"{kind}\"\nseverity = \"{severity}\"\ncount = {count}\nwindow_s = {window_s}\naction = \"{action}\""
        )
    }

    #[test]
    fn the_default_rules_are_valid_and_only_correct() {
        let rules = PolicySettings::default().rules().unwrap();
        assert_eq!(rules.highest, Step::Correct);
        assert_eq!(rules.corrected.len(), 2);
        assert_eq!(rules.counted.len(), 8);
    }

    /// Neither as an action nor as the highest step.
    #[test]
    fn no_rule_can_ban() {
        for word in ["ban", "Ban", "propose_ban"] {
            let text = rule("speed_exceeded", "medium", 5, 60, word);
            assert!(toml::from_str::<RuleSetting>(&text).is_err(), "{word}");
        }
    }

    #[test]
    fn a_rule_that_acts_on_a_client_report_is_refused_at_boot() {
        for severity in ["low", "medium", "high"] {
            for action in ["warn", "kick"] {
                assert!(
                    matches!(
                        with(&rule("client_report", severity, 5, 60, action)),
                        Err(RuleError::TooHard {
                            ceiling: Step::Log,
                            ..
                        })
                    ),
                    "{severity} {action}"
                );
            }
            assert!(with(&rule("client_report", severity, 5, 60, "log")).is_ok());
        }
    }

    /// Our own faults and an unknown message never cost a player anything.
    #[test]
    fn the_servers_own_faults_have_no_consequence() {
        for kind in ["duplicate_item", "unknown_opcode"] {
            assert!(with(&rule(kind, "high", 5, 60, "warn")).is_err(), "{kind}");
        }
        for kind in ViolationKind::ALL {
            assert_eq!(ceiling(kind, Severity::Low), Step::Log, "{kind:?}");
        }
        assert_eq!(
            ceiling(ViolationKind::InvalidPosition, Severity::High),
            Step::Correct
        );
    }

    /// A rule from `medium` on counts `medium` too, so it may not go where only `high` may.
    #[test]
    fn the_mildest_counted_severity_sets_the_ceiling() {
        assert!(with(&rule("malformed_packet", "high", 3, 60, "kick")).is_ok());
        assert!(with(&rule("malformed_packet", "medium", 3, 60, "kick")).is_err());
        assert!(with(&rule("malformed_packet", "medium", 3, 60, "warn")).is_ok());
    }

    #[test]
    fn a_rule_that_cannot_work_is_refused() {
        for (text, expected) in [
            (
                rule("speeding", "medium", 5, 60, "warn"),
                RuleError::Kind("speeding".to_owned()),
            ),
            (
                rule("speed_exceeded", "severe", 5, 60, "warn"),
                RuleError::Severity("severe".to_owned()),
            ),
            (
                rule("speed_exceeded", "medium", 0, 60, "warn"),
                RuleError::Bounds {
                    kind: "speed_exceeded",
                    count: 0,
                    window_s: 60,
                },
            ),
            (
                rule("speed_exceeded", "medium", 61, 60, "kick"),
                RuleError::Unreachable {
                    kind: "speed_exceeded",
                    count: 61,
                    window_s: 60,
                },
            ),
            (
                rule("speed_exceeded", "medium", 2, 60, "correct"),
                RuleError::Correct {
                    kind: "speed_exceeded",
                },
            ),
            (
                rule("malformed_packet", "medium", 1, 60, "correct"),
                RuleError::Correct {
                    kind: "malformed_packet",
                },
            ),
        ] {
            assert_eq!(with(&text), Err(expected), "{text}");
        }
        let review = PolicySettings {
            review_kicks: 0,
            ..PolicySettings::default()
        };
        assert_eq!(
            review.rules(),
            Err(RuleError::Review {
                kicks: 0,
                hours: 24
            })
        );
    }
}

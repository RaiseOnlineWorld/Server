//! What follows from a violation (Phase 8 Task 19, G-P8-16): rules only, without a running game.
//!
//! **The steps** ([`Step`]): log, correct, warn, kick. There is no ban among them, so no setting can ask
//! for one: after several kicks the case is put before a GM ([`Verdict::review`]), who decides. How far
//! the server goes by itself is one setting, [`PolicySettings::highest_step`]: `correct` at the opening,
//! after a week of watching the kick may be switched on (K240 (3)). A step above it is not taken but
//! named ([`Verdict::withheld`]), so a trial shows what the rules would do.
//!
//! **What protects an honest player.** `docs/phase-8/violation-policy.md` says for every kind how an
//! honest player causes it. In the code:
//! 1. A kind that an honest client can cause, or that our own fault causes, has a [`ceiling`]; the
//!    configuration is refused if a rule goes above it.
//! 2. One cause counts once: at most one violation in [`CAUSE_GAP`] counts for a rule, so the moves that
//!    were under way when a line hung, or when a correction was sent, are one mark and not twenty.
//! 3. After something the server itself did to the player's position or speed, or after its own delay,
//!    refused moves do not count for a while ([`Ledger::excuse_moves`]). They are still refused and
//!    corrected, so there is nothing to gain from it.
//! 4. The same violation by many players is our fault ([`Crowd`]): no step above a correction is taken
//!    for it any more, its marks and kicks are struck out ([`Ledger::withdraw`]), and an alert goes out.
//! 5. A mark is forgotten after its rule's window, a kick after a day.
//!
//! **What does not help a cheater.** The marks belong to the account: they go with the player to another
//! channel or map ([`Ledger`] is moved, not made anew) and wait for its return after it left
//! ([`LedgerShelf`]). Only a restart of the server empties them; the kicks come back from
//! `game.account_event` ([`Ledger::restore_kick`]).
//!
//! **Who owns what** (R-ARCH-3). The ledger lies with the player in its instance. A violation that is
//! seen in an endpoint or a side service reaches it as a message, but only one of a session that has logged
//! in: before that, a stranger may have named somebody else's character. Each instance has a [`Crowd`] of its
//! own, World a second one over all of them; World also owns the shelf.

mod crowd;
mod ledger;
mod rules;
mod shelf;

pub use crowd::{Crowd, CrowdSettings};
pub use ledger::{CAUSE_GAP, Finding, Kick, Ledger, Verdict};
pub use rules::{
    CountRule, MAX_COUNT, MAX_RULES, PolicySettings, RuleError, RuleSetting, Rules, ceiling,
};
pub use shelf::{LedgerShelf, PastKick, past_ledgers};

use crate::violation::{Violation, ViolationKind};
use serde::Deserialize;

/// What the server does about a violation, the mildest first. Every step contains the ones before it as
/// far as they make sense: whatever happens is logged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    /// Count and log it.
    Log,
    /// Refuse the move and send the client back to where the server has it.
    Correct,
    /// Tell the player ([`notice`]).
    Warn,
    /// End the session: an ordinary leave with its final save. The player may come back at once.
    Kick,
}

impl Step {
    /// The name in the configuration and the log.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Log => "log",
            Self::Correct => "correct",
            Self::Warn => "warn",
            Self::Kick => "kick",
        }
    }
}

/// Whose violation it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// A player.
    Player,
    /// A limited GM (authority 250): a player whose client shows the GM panel, so a panel call that is
    /// refused is a button, no attack.
    LimitedGm,
    /// A full GM (authority 0): never more than a log line (K131).
    FullGm,
}

/// What makes two violations the same: with the same cause in the server's code they agree in all three.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Signature {
    /// The kind.
    pub kind: ViolationKind,
    /// The check that failed.
    pub detail: &'static str,
    /// The opcode, if one is known.
    pub opcode: Option<u8>,
}

impl Signature {
    /// The signature of `violation`.
    pub const fn of(violation: &Violation) -> Self {
        Self {
            kind: violation.kind,
            detail: violation.context.detail,
            opcode: violation.context.opcode,
        }
    }
}

/// What a player is told with a warning. It names what the player can do, and not the check that failed.
pub const fn notice(kind: ViolationKind) -> &'static str {
    match kind {
        ViolationKind::SpeedExceeded | ViolationKind::InvalidPosition => {
            "Your position had to be corrected several times. Please check your connection."
        }
        ViolationKind::FloodRate => {
            "Your game sends requests too fast. Please stop programs that press keys for you."
        }
        _ => "The server does not understand your game. Please close it and update it.",
    }
}

/// What a player is told before a kick.
pub const KICK_NOTICE: &str =
    "The connection was ended because of repeated invalid actions. Your progress is saved.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_steps_are_ordered_from_mild_to_hard() {
        assert!(Step::Log < Step::Correct);
        assert!(Step::Correct < Step::Warn);
        assert!(Step::Warn < Step::Kick);
    }
}

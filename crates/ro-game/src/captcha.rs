//! The captcha (Phase 8 Task 20; `docs/phase-8/guessed-values.md`). The client makes the four digits itself,
//! checks them itself and then tells the server only which kind it solved. The server never sees question or
//! answer, so a changed client can say "solved" at any time.
//!
//! What follows from that: a captcha is a **signal beside the server's own checks, never the only one**. A GM
//! starts one; the server starts only the upgrade captcha itself, every so many upgrades (K324,
//! [`crate::upgrade::tally`]). A solved one lifts what it stopped and
//! nothing else: no violation, no mark. It counts only while a captcha of its kind is open for this player,
//! and not sooner than somebody can type. An unsolved one ends the session in the ordinary way; no item and no
//! gold is taken.

use ro_protocol::enums::ECaptchaType;
use std::time::{Duration, Instant};

/// How long the server waits for the answer. The client closes its window after 80 to 95 s. Guessed.
pub const DEADLINE: Duration = Duration::from_secs(120);

/// The time the client is told (`TerminationInterval`; it reads it nowhere). The unit is guessed: seconds.
pub const TOLD_INTERVAL_S: i32 = 90;

/// Nobody reads and types four digits faster. Guessed.
pub const FASTEST_ANSWER: Duration = Duration::from_secs(2);

/// The kinds a captcha can have (1 to 5; 0 and 6 only bound the client's list).
pub fn kind(raw: u8) -> Option<ECaptchaType> {
    ECaptchaType::try_from(raw)
        .ok()
        .filter(|kind| !matches!(kind, ECaptchaType::None | ECaptchaType::MaxCaptchaDataType))
}

/// A captcha that waits for its answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenCaptcha {
    /// Its kind.
    pub kind: ECaptchaType,
    /// When the client was told.
    pub opened_at: Instant,
}

/// What an answer of the client is worth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// It closes the captcha.
    Solved,
    /// It changes nothing, for this reason.
    Nothing(&'static str),
}

impl OpenCaptcha {
    /// Whether the time is over at `now`.
    pub fn is_over(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.opened_at) >= DEADLINE
    }
}

/// Judges the answer `kind` at `now` to the captcha `open`.
pub fn judge(open: Option<&OpenCaptcha>, kind: ECaptchaType, now: Instant) -> Answer {
    let Some(open) = open else {
        return Answer::Nothing("captcha answered, none is open");
    };
    if open.kind != kind {
        return Answer::Nothing("captcha of another kind answered");
    }
    if open.is_over(now) {
        return Answer::Nothing("captcha answered too late");
    }
    if now.saturating_duration_since(open.opened_at) < FASTEST_ANSWER {
        return Answer::Nothing("captcha answered faster than anybody types");
    }
    Answer::Solved
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_right_answer_in_time_solves_a_captcha() {
        let opened_at = Instant::now();
        let open = OpenCaptcha {
            kind: ECaptchaType::UpgradeCount,
            opened_at,
        };
        let at = |ms| opened_at + Duration::from_millis(ms);
        let answer = |kind, ms| judge(Some(&open), kind, at(ms)) == Answer::Solved;
        assert!(answer(ECaptchaType::UpgradeCount, 2_000));
        assert!(answer(ECaptchaType::UpgradeCount, 119_999));
        assert!(!answer(ECaptchaType::UpgradeCount, 1_999));
        assert!(!answer(ECaptchaType::UpgradeCount, 120_000));
        assert!(!answer(ECaptchaType::MacroReporting, 5_000));
        let unasked = judge(None, ECaptchaType::UpgradeCount, at(5_000));
        assert_ne!(unasked, Answer::Solved);
    }

    #[test]
    fn the_bounds_of_the_list_are_no_kinds() {
        let kinds: Vec<u8> = (0..=255).filter(|raw| kind(*raw).is_some()).collect();
        assert_eq!(kinds, [1, 2, 3, 4, 5]);
    }
}

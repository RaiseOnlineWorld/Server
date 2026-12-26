//! The upgrade captcha every so many upgrades (K324; patch notes 2.0.8 "It will ask for captcha after
//! every 50 upgrades" and 3.0.0 "The captcha limit, which used to be 100 upgrades, has been reduced to
//! 50"; `docs/phase-9/research-server-D.md` P9-177).
//!
//! **What counts.** Every attempt that drew its roll, in any of the three windows (the anvil, the
//! accessories, relics and Nyra), success or failure: the notes say "upgrades" and name no outcome; the
//! user decided it (K328). A preview, a refused request and a list of what an item needs do not count.
//!
//! **When.** The attempt that brings the count to the setting (`[items] upgrade_captcha_every`, 50 by
//! default; 0 turns it off) goes ahead and opens the captcha of the anvil (`ClientForceUpgradeCaptcha`,
//! [`crate::captcha`]). While it waits, every upgrade is refused with `UpgradeMacro` and takes nothing.
//! Solving it starts the count again from 0. A captcha that is owed but not open (the player left with
//! it open, or its time ran out and the player came back) is opened again by the next request, which is
//! refused.
//!
//! **Where it is kept.** In memory only (K171): the instance holds it during the stay and World keeps it
//! per character after the leave, so a zone change or a new login does not clear it; a restart of the
//! server does (decided by K328).

/// The number of upgrades after which the captcha comes when the configuration names none (K324, patch
/// note 3.0.0).
pub const DEFAULT_EVERY: u32 = 50;

/// The upgrade attempts of a character since its last solved upgrade captcha.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct UpgradeTally {
    since_captcha: u32,
}

impl UpgradeTally {
    /// A tally that has counted `count` attempts (World's memory of an earlier stay).
    pub const fn counted(count: u32) -> Self {
        Self {
            since_captcha: count,
        }
    }

    /// The attempts counted since the last solved upgrade captcha.
    pub const fn count(self) -> u32 {
        self.since_captcha
    }

    /// Whether the captcha is owed before another attempt, with the captcha every `every` attempts
    /// (0: never).
    pub const fn is_due(self, every: u32) -> bool {
        every != 0 && self.since_captcha >= every
    }

    /// Counts one attempt; `true` when this attempt makes the captcha due.
    pub fn count_attempt(&mut self, every: u32) -> bool {
        self.since_captcha = self.since_captcha.saturating_add(1);
        self.is_due(every)
    }

    /// The upgrade captcha was solved: the count starts again.
    pub fn solved(&mut self) {
        self.since_captcha = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The attempts of `n` calls of [`UpgradeTally::count_attempt`] that made the captcha due.
    fn due_at(every: u32, n: u32) -> Vec<u32> {
        let mut tally = UpgradeTally::default();
        (1..=n)
            .filter(|_| tally.count_attempt(every))
            .collect::<Vec<_>>()
    }

    #[test]
    fn the_fiftieth_attempt_makes_the_captcha_due_and_the_forty_ninth_does_not() {
        let mut tally = UpgradeTally::counted(48);
        assert!(!tally.count_attempt(DEFAULT_EVERY), "the 49th");
        assert_eq!(tally.count(), 49);
        assert!(!tally.is_due(DEFAULT_EVERY));
        assert!(tally.count_attempt(DEFAULT_EVERY), "the 50th");
        assert_eq!(tally.count(), 50);
        assert!(tally.is_due(DEFAULT_EVERY));
        assert_eq!(DEFAULT_EVERY, 50);
    }

    #[test]
    fn the_setting_changes_the_number_and_zero_turns_it_off() {
        // Without solving, every attempt from the setting's number on finds the captcha owed.
        assert_eq!(due_at(50, 52), [50, 51, 52]);
        assert_eq!(due_at(3, 4), [3, 4]);
        assert_eq!(due_at(1, 2), [1, 2]);
        assert_eq!(due_at(0, 200), Vec::<u32>::new());
        let mut tally = UpgradeTally::counted(u32::MAX);
        assert!(tally.count_attempt(50), "vacuum guard: the count saturates");
        assert_eq!(tally.count(), u32::MAX);
    }

    #[test]
    fn a_solved_captcha_starts_the_count_again() {
        let mut tally = UpgradeTally::default();
        let mut opened = Vec::new();
        for attempt in 1..=120_u32 {
            if tally.is_due(50) {
                tally.solved();
            }
            if tally.count_attempt(50) {
                opened.push(attempt);
            }
        }
        assert_eq!(opened, [50, 100]);
        assert_eq!(tally.count(), 20);
    }
}

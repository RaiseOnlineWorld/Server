//! The limit on wrong protection passwords (Phase 4 Task 11c): per account, in memory, with a growing
//! wait. It belongs to the one desk of the process ([`super::desk`]), not to a player, so a relog, another
//! character of the account, another channel or the account web panel meets the same count.
//!
//! The password has few digits, so the numbers (decided, K198 (1)) stand against a search: the first [`FREE_ATTEMPTS`] wrong passwords cost nothing; from then on each
//! one starts a wait of [`FIRST_WAIT`] that doubles up to [`LONGEST_WAIT`]; a correct password, or
//! [`FORGOTTEN_AFTER`] without a wrong one, clears the count.
//!
//! **The best pace of a search** is about two attempts a day: 16 in 34 hours, seven days of waiting until
//! the count is forgotten, and again. An attempt tests one password of four digits (K194's extra digit
//! adds one of another length), so all 10,000 take up to 14 years. That is no protection for a password
//! that is tried first, such as 1234 or a birth year.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use ro_util::AccountId;

/// Wrong passwords without a wait.
const FREE_ATTEMPTS: u32 = 5;
/// The wait after the first wrong password beyond them.
const FIRST_WAIT: Duration = Duration::from_secs(60);
/// The longest wait.
const LONGEST_WAIT: Duration = Duration::from_secs(24 * 60 * 60);
/// How long after the last wrong password the count is forgotten.
const FORGOTTEN_AFTER: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// The wrong passwords of one account.
#[derive(Debug, Clone, Copy)]
struct Wrong {
    count: u32,
    last: Instant,
}

/// The wait after the `count`-th wrong password.
fn wait_after(count: u32) -> Duration {
    let Some(doublings) = count.checked_sub(FREE_ATTEMPTS + 1) else {
        return Duration::ZERO;
    };
    let factor = 2u32.checked_pow(doublings).unwrap_or(u32::MAX);
    FIRST_WAIT.saturating_mul(factor).min(LONGEST_WAIT)
}

impl Wrong {
    fn wait_left(&self, now: Instant) -> Duration {
        let passed = now.saturating_duration_since(self.last);
        wait_after(self.count).saturating_sub(passed)
    }
}

/// The wrong passwords of every account that has any.
#[derive(Debug, Default)]
pub struct Attempts {
    wrong: HashMap<AccountId, Wrong>,
}

impl Attempts {
    /// Takes an attempt of `account`. It counts as a wrong one until [`Self::correct`] or
    /// [`Self::undone`] says otherwise, so attempts under way at the same time count each other.
    ///
    /// # Errors
    /// The wait left when the account has to wait.
    pub fn take(&mut self, account: AccountId, now: Instant) -> Result<(), Duration> {
        self.wrong
            .retain(|_, wrong| now.saturating_duration_since(wrong.last) < FORGOTTEN_AFTER);
        let left = self.wait_left(account, now);
        if left > Duration::ZERO {
            return Err(left);
        }
        let wrong = self.wrong.entry(account).or_insert(Wrong {
            count: 0,
            last: now,
        });
        wrong.count = wrong.count.saturating_add(1);
        wrong.last = now;
        Ok(())
    }

    /// How long `account` still waits.
    pub fn wait_left(&self, account: AccountId, now: Instant) -> Duration {
        self.wrong
            .get(&account)
            .map_or(Duration::ZERO, |wrong| wrong.wait_left(now))
    }

    /// The attempt of `account` was correct: its count is cleared.
    pub fn correct(&mut self, account: AccountId) {
        self.wrong.remove(&account);
    }

    /// The attempt of `account` was not judged (the check failed): it does not count.
    pub fn undone(&mut self, account: AccountId) {
        if let Some(wrong) = self.wrong.get_mut(&account) {
            wrong.count = wrong.count.saturating_sub(1);
            if wrong.count == 0 {
                self.wrong.remove(&account);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACCOUNT: AccountId = AccountId(7);
    const MINUTE: Duration = Duration::from_secs(60);

    /// The waits met by a search that always tries again as soon as it may.
    #[test]
    fn the_wait_doubles_after_the_free_attempts_up_to_a_day() {
        let mut attempts = Attempts::default();
        let mut now = Instant::now();
        let mut waits = Vec::new();
        for _ in 0..18 {
            assert_eq!(attempts.take(ACCOUNT, now), Ok(()));
            let wait = attempts.wait_left(ACCOUNT, now);
            if wait > Duration::ZERO {
                let early = now + wait - Duration::from_millis(1);
                assert_eq!(
                    attempts.take(ACCOUNT, early),
                    Err(Duration::from_millis(1)),
                    "a refused attempt changes nothing"
                );
            }
            waits.push(wait.as_secs() / 60);
            now += wait;
        }
        let (free, waited) = waits.split_at(5);
        assert_eq!(free, [0; 5]);
        // 1, 2, 4 ... 1024 minutes, then a day.
        let (doubling, longest) = waited.split_at(11);
        let powers: Vec<u64> = (0..11).map(|n| 1 << n).collect();
        assert_eq!(doubling, powers);
        assert_eq!(longest, [24 * 60; 2]);
    }

    #[test]
    fn a_correct_password_clears_the_count_and_an_unjudged_one_is_taken_back() {
        let mut attempts = Attempts::default();
        let now = Instant::now();
        for _ in 0..6 {
            attempts.take(ACCOUNT, now).unwrap();
        }
        assert_eq!(attempts.wait_left(ACCOUNT, now), MINUTE);
        assert_eq!(attempts.wait_left(AccountId(8), now), Duration::ZERO);
        attempts.undone(ACCOUNT);
        assert_eq!(attempts.wait_left(ACCOUNT, now), Duration::ZERO);
        attempts.take(ACCOUNT, now).unwrap();
        attempts.correct(ACCOUNT);
        for _ in 0..5 {
            attempts.take(ACCOUNT, now).unwrap();
        }
        assert_eq!(
            attempts.wait_left(ACCOUNT, now),
            Duration::ZERO,
            "five free"
        );
        for _ in 0..5 {
            attempts.undone(ACCOUNT);
        }
        assert!(attempts.wrong.is_empty());
    }

    #[test]
    fn the_count_is_forgotten_a_week_after_the_last_wrong_password() {
        let mut attempts = Attempts::default();
        let start = Instant::now();
        for _ in 0..6 {
            attempts.take(ACCOUNT, start).unwrap();
        }
        let almost = start + FORGOTTEN_AFTER - Duration::from_secs(1);
        attempts.take(ACCOUNT, almost).unwrap();
        assert_eq!(
            attempts.wait_left(ACCOUNT, almost),
            2 * MINUTE,
            "the seventh"
        );
        let later = almost + FORGOTTEN_AFTER;
        attempts.take(ACCOUNT, later).unwrap();
        assert_eq!(
            attempts.wait_left(ACCOUNT, later),
            Duration::ZERO,
            "the first"
        );
    }
}

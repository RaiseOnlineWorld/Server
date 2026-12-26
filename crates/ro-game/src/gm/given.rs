//! How much one GM may give within an hour (Phase 8 Task 21). A GM's account is the widest door into the
//! economy: with a stolen one, or by a slip, no more than this comes in before somebody looks. Above it only
//! the admin API on the machine itself gives. Counted in memory by the one task that carries the panel's
//! calls out; a restart begins anew, which a GM cannot cause.

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

use ro_util::AccountId;

use super::GmError;

/// The pieces of items one GM account may give within an hour. Guessed.
pub const ITEMS_PER_HOUR: u32 = 200;

const HOUR: Duration = Duration::from_secs(3_600);

/// What each GM account gave within the last hour.
#[derive(Debug, Default)]
pub struct GivenItems {
    by_gm: HashMap<AccountId, VecDeque<(Instant, u32)>>,
}

impl GivenItems {
    /// Books `pieces` for `gm` at `now`, before they are given.
    ///
    /// # Errors
    /// [`GmError::HourlyLimit`]: nothing is booked, nothing may be given.
    pub fn book(&mut self, gm: AccountId, pieces: u32, now: Instant) -> Result<(), GmError> {
        // Only the few GMs of the last hour stay.
        self.by_gm.retain(|_, given| {
            while given
                .front()
                .is_some_and(|(at, _)| now.saturating_duration_since(*at) >= HOUR)
            {
                given.pop_front();
            }
            !given.is_empty()
        });
        let given = self.by_gm.get(&gm);
        let so_far = given.map_or(0, |given| {
            given
                .iter()
                .fold(0_u32, |sum, (_, n)| sum.saturating_add(*n))
        });
        if so_far.saturating_add(pieces) > ITEMS_PER_HOUR {
            return Err(GmError::HourlyLimit(ITEMS_PER_HOUR));
        }
        // At least one piece each, so the queue never holds more entries than the limit.
        if pieces > 0 {
            self.by_gm.entry(gm).or_default().push_back((now, pieces));
        }
        Ok(())
    }

    /// Takes the last booking of `gm` back: nothing was given.
    pub fn take_back(&mut self, gm: AccountId) {
        if let Some(given) = self.by_gm.get_mut(&gm) {
            given.pop_back();
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use super::*;

    const GM: AccountId = AccountId(1);

    #[test]
    fn a_gm_gives_no_more_than_the_hourly_limit() {
        let start = Instant::now();
        let after = |s: u64| start + Duration::from_secs(s);
        let mut given = GivenItems::default();
        given.book(GM, 150, start).unwrap();
        given.book(GM, 50, after(1_800)).unwrap();
        let refused = Err(GmError::HourlyLimit(ITEMS_PER_HOUR));
        assert_eq!(given.book(GM, 1, after(3_599)), refused);
        assert_eq!(
            given.book(AccountId(2), 200, after(3_599)),
            Ok(()),
            "each GM its own"
        );
        // The first 150 are an hour old; the other 50 still count.
        assert_eq!(given.book(GM, 151, after(3_600)), refused);
        assert_eq!(given.book(GM, 150, after(3_600)), Ok(()));
        assert_eq!(given.book(GM, u32::MAX, after(9_000)), refused);
    }

    #[test]
    fn what_was_not_given_does_not_count() {
        let now = Instant::now();
        let mut given = GivenItems::default();
        given.book(GM, 100, now).unwrap();
        given.book(GM, 100, now).unwrap();
        given.take_back(GM);
        assert_eq!(given.book(GM, 100, now), Ok(()));
        given.take_back(AccountId(7));
    }
}

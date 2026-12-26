//! The daily sign-in of an account (`game.account_sign_in`, Phase 7 Task 27, K217, K250;
//! `docs/data/tables/account_sign_in.md`).
//!
//! One writer: the item transaction that gives a gift takes its place in the list in the same database
//! transaction ([`claim`]), so a gift is never given without its place and a place never without its
//! gift. The statement asks for the place the server read and for [`SIGN_IN_GAP`] since the last gift: a
//! second claim of one gift, or a claim less than 24 hours after the last one, changes nothing and refuses
//! the whole transaction. The character save writes nothing here.
//!
//! **24 hours after the last gift** (the user's rule K303 (2), the official rule of the forum's Game Master,
//! 3 Feb 2024): the next gift opens a full day after the last claim, not at a reset hour. The game day of a
//! claim is still kept (`last_claimed_day`), for the record only.
//!
//! **One place for all characters of an account** (K250): the gift goes into the bag of the character that takes
//! it. The statement locks the account's row until the commit, so of two claims at one moment, by two
//! characters or two sessions, the second waits, finds the day taken and is refused with its item.

use jiff::{SignedDuration, Timestamp};

use super::timestamp;
use crate::DbError;

/// The time from one gift to the next (K303 (2)): a full day after the last claim.
pub const SIGN_IN_GAP: SignedDuration = SignedDuration::from_secs(24 * 60 * 60);

/// The conflict of a claim whose place is another by now, that comes before [`SIGN_IN_GAP`], or whose character
/// is gone.
pub(crate) const SIGN_IN_REFUSED: &str =
    "the gift is not the next one of the list or the last one is not a day old";

/// An account's place in the list of one sign-in event: a row of `game.account_sign_in`, which
/// exists from the first gift on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccountSignIn {
    /// `sign_in_event_id`.
    pub event: i32,
    /// `claimed_count`: the gifts received, so also the index of the next one. Above 0.
    pub claimed_count: i16,
    /// `last_claimed_day`: the game day of the last gift, in days since 1970-01-01 (a record only, K303 (2)).
    pub last_claimed_day: i32,
    /// `last_claimed_at`: the next gift opens [`SIGN_IN_GAP`] after it.
    pub last_claimed_at: Timestamp,
}

impl AccountSignIn {
    /// Whether the next gift is open at `now`: [`SIGN_IN_GAP`] after the last one (K303 (2)).
    pub fn is_next_open(&self, now: Timestamp) -> bool {
        self.last_claimed_at
            .checked_add(SIGN_IN_GAP)
            .is_ok_and(|open| open <= now)
    }
}

/// The gift an item transaction takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SignInClaim {
    /// `sign_in_event_id`.
    pub event: i32,
    /// The index of the gift, from 0: the gifts received before it.
    pub reward_index: i16,
    /// The game day it is taken on, in days since 1970-01-01.
    pub day: i32,
}

impl SignInClaim {
    /// The row after the claim at `at`, if `held` (`None`: no gift yet) lets it happen: the rule of
    /// [`claim`], for the memory repository and for the server's own copy.
    pub fn taken_from(&self, held: Option<&AccountSignIn>, at: Timestamp) -> Option<AccountSignIn> {
        let is_next = match held {
            None => self.reward_index == 0,
            Some(held) => held.claimed_count == self.reward_index && held.is_next_open(at),
        };
        let claimed_count = self.reward_index.checked_add(1).filter(|n| *n > 0)?;
        is_next.then_some(AccountSignIn {
            event: self.event,
            claimed_count,
            last_claimed_day: self.day,
            last_claimed_at: at,
        })
    }
}

/// The rows of `account`, one per event it took a gift of, by event.
pub(crate) async fn fetch(
    tx: &mut sqlx::PgConnection,
    account: i64,
) -> Result<Vec<AccountSignIn>, DbError> {
    sqlx::query!(
        r#"SELECT sign_in_event_id, claimed_count, last_claimed_day,
                  (extract(epoch FROM last_claimed_at) * 1000000)::bigint AS "claimed_us!"
           FROM game.account_sign_in WHERE account_id = $1 ORDER BY sign_in_event_id"#,
        account
    )
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .map(|r| {
        Ok(AccountSignIn {
            event: r.sign_in_event_id,
            claimed_count: r.claimed_count,
            last_claimed_day: r.last_claimed_day,
            last_claimed_at: timestamp("last_claimed_at", r.claimed_us)?,
        })
    })
    .collect()
}

/// Takes the gift `claim` for the account of `character` at `at` (in the item transaction's own transaction).
/// `Ok(false)`: it is not the next gift, the last one is less than [`SIGN_IN_GAP`] old at `at`, or the
/// character is gone; nothing changed. Of two claims at the same time the second waits, for the first gift at the primary
/// key and later at the locked row, and then finds the place of the first.
pub(crate) async fn claim(
    tx: &mut sqlx::PgConnection,
    character: i64,
    claim: SignInClaim,
    at: Timestamp,
) -> Result<bool, sqlx::Error> {
    let Some(claimed_count) = claim.reward_index.checked_add(1) else {
        return Ok(false);
    };
    let done = sqlx::query!(
        "INSERT INTO game.account_sign_in AS s
             (account_id, sign_in_event_id, claimed_count, last_claimed_day, last_claimed_at)
         SELECT c.account_id, $2::int4, $4::int2, $5::int4,
                TIMESTAMPTZ 'epoch' + $6::int8 * INTERVAL '1 microsecond'
         FROM game.character c
         WHERE c.character_id = $1 AND c.deleted_at IS NULL
           AND ($3::int2 = 0 OR EXISTS (SELECT 1 FROM game.account_sign_in h
                                        WHERE h.account_id = c.account_id AND h.sign_in_event_id = $2))
         ON CONFLICT (account_id, sign_in_event_id) DO UPDATE SET
             claimed_count = excluded.claimed_count,
             last_claimed_day = excluded.last_claimed_day,
             last_claimed_at = excluded.last_claimed_at
         WHERE s.claimed_count = $3
           AND s.last_claimed_at <= excluded.last_claimed_at - $7::int8 * INTERVAL '1 microsecond'",
        character,
        claim.event,
        claim.reward_index,
        claimed_count,
        claim.day,
        at.as_microsecond(),
        gap_micros(),
    )
    .execute(&mut *tx)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// [`SIGN_IN_GAP`] in microseconds, for the statement.
fn gap_micros() -> i64 {
    i64::try_from(SIGN_IN_GAP.as_micros()).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use super::*;

    const AT: Timestamp = Timestamp::UNIX_EPOCH;

    fn claim(reward_index: i16, day: i32) -> SignInClaim {
        SignInClaim {
            event: 1,
            reward_index,
            day,
        }
    }

    /// K303 (2): the next gift a full day after the last one, whatever the reset hour.
    #[test]
    fn a_gift_is_taken_in_order_and_a_day_after_the_last_one_only() {
        let hours = |h: i64| AT.checked_add(SignedDuration::from_hours(h)).unwrap();
        let first = claim(0, 100).taken_from(None, AT).unwrap();
        assert_eq!((first.claimed_count, first.last_claimed_day), (1, 100));
        assert_eq!(claim(1, 100).taken_from(None, AT), None, "no first gift");
        let held = Some(&first);
        for (index, at, taken) in [
            (0, 24, false),
            (1, 23, false),
            (1, -1, false),
            (2, 24, false),
            (1, 24, true),
            (1, 240, true),
        ] {
            let after = claim(index, 101).taken_from(held, hours(at));
            assert_eq!(after.is_some(), taken, "gift {index} after {at} h");
        }
        assert_eq!(claim(-1, 100).taken_from(None, AT), None);
        assert_eq!(claim(i16::MAX, 100).taken_from(None, AT), None);
    }
}

//! The bound on gift attempts of the web shop (Phase 4 Task 36).

use std::collections::HashMap;

use ro_util::AccountId;

/// Gifts an account may try to send within [`GIFT_TRY_WINDOW_MS`] (`guessed`): the form must not
/// serve to try names.
const GIFT_TRIES: u32 = 10;
/// The window of [`GIFT_TRIES`]: a minute.
const GIFT_TRY_WINDOW_MS: i64 = 60_000;

/// How many gifts each account tried in its running window.
#[derive(Debug, Default)]
pub(super) struct GiftTries {
    /// The window's start (Unix milliseconds) and the tries in it.
    windows: HashMap<AccountId, (i64, u32)>,
}

impl GiftTries {
    /// Counts one try of `account` at `now_ms`; `false` beyond [`GIFT_TRIES`]. Ended windows leave, so
    /// the table holds the accounts of the last minute only.
    pub(super) fn allow(&mut self, account: AccountId, now_ms: i64) -> bool {
        self.windows
            .retain(|_, (start, _)| now_ms.saturating_sub(*start) < GIFT_TRY_WINDOW_MS);
        let (_, tries) = self.windows.entry(account).or_insert((now_ms, 0));
        *tries = tries.saturating_add(1);
        *tries <= GIFT_TRIES
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_account_tries_ten_gifts_a_minute() {
        let mut tries = GiftTries::default();
        let (ann, bob) = (AccountId(1), AccountId(2));
        for _ in 0..GIFT_TRIES {
            assert!(tries.allow(ann, 1_000));
        }
        assert!(!tries.allow(ann, 60_999));
        assert!(tries.allow(bob, 60_999), "another account has its own");
        assert!(tries.allow(ann, 61_000), "a new window");
        assert_eq!(tries.windows.len(), 2);
    }
}

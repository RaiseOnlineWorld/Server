//! The bound on an account's calls of the web shop (area review I-2): every page and every JSON call
//! asks World and the database, so one account must not make them without end. The account web panel
//! ([`crate::panel`]) counts its own calls the same way.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::locked;

/// Calls an account may make within [`CALL_WINDOW`], pages and JSON calls together (`guessed`): two a
/// second, more than a person clicks. Pictures are no calls.
pub const CALLS_PER_WINDOW: u32 = 120;
/// The window of [`CALLS_PER_WINDOW`]: a minute.
pub const CALL_WINDOW: Duration = Duration::from_secs(60);
/// Calls of one account that may run at the same time (`guessed`); the page's script makes one, and a
/// second page may be open.
pub const CALLS_AT_ONCE: u32 = 4;

/// The calls of one account in its running window.
#[derive(Debug)]
struct AccountCalls {
    window_start: Instant,
    /// Calls in the window, refused ones included.
    made: u32,
    /// Calls that have not ended.
    running: u32,
}

/// Every account's calls (server memory only).
#[derive(Debug, Default)]
pub(crate) struct CallLimit {
    accounts: Mutex<HashMap<i64, AccountCalls>>,
}

/// A call that runs; it ends when this is dropped.
#[derive(Debug)]
pub(crate) struct RunningCall {
    limit: Arc<CallLimit>,
    account: i64,
}

impl CallLimit {
    /// Counts one call of `account` at `now`; `None` beyond [`CALLS_PER_WINDOW`] or
    /// [`CALLS_AT_ONCE`]. An account that is new to the table first drops those whose window ended
    /// and that run nothing, so the table holds the accounts of the last minute.
    pub(crate) fn begin(self: &Arc<Self>, account: i64, now: Instant) -> Option<RunningCall> {
        let mut accounts = locked(&self.accounts);
        let ended =
            |calls: &AccountCalls| now.saturating_duration_since(calls.window_start) >= CALL_WINDOW;
        if !accounts.contains_key(&account) {
            accounts.retain(|_, calls| calls.running > 0 || !ended(calls));
        }
        let calls = match accounts.entry(account) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => entry.insert(AccountCalls {
                window_start: now,
                made: 0,
                running: 0,
            }),
        };
        if ended(calls) {
            calls.window_start = now;
            calls.made = 0;
        }
        calls.made = calls.made.saturating_add(1);
        if calls.made > CALLS_PER_WINDOW || calls.running >= CALLS_AT_ONCE {
            return None;
        }
        calls.running = calls.running.saturating_add(1);
        Some(RunningCall {
            limit: Arc::clone(self),
            account,
        })
    }
}

impl Drop for RunningCall {
    fn drop(&mut self) {
        if let Some(calls) = locked(&self.limit.accounts).get_mut(&self.account) {
            calls.running = calls.running.saturating_sub(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANN: i64 = 1;
    const BOB: i64 = 2;

    #[test]
    fn an_account_makes_so_many_calls_a_minute() {
        let limit = Arc::new(CallLimit::default());
        let start = Instant::now();
        for at in 0..CALLS_PER_WINDOW {
            assert!(limit.begin(ANN, start).is_some(), "{at}");
        }
        let last = start + CALL_WINDOW - Duration::from_millis(1);
        assert!(limit.begin(ANN, last).is_none());
        assert!(
            limit.begin(BOB, last).is_some(),
            "another account has its own"
        );
        assert!(
            limit.begin(ANN, start + CALL_WINDOW).is_some(),
            "a new window"
        );
    }

    #[test]
    fn an_account_runs_so_many_calls_at_once() {
        let limit = Arc::new(CallLimit::default());
        let now = Instant::now();
        let mut running: Vec<_> = (0..CALLS_AT_ONCE)
            .map(|_| limit.begin(ANN, now).unwrap())
            .collect();
        assert!(limit.begin(ANN, now).is_none());
        // A new window does not forget what still runs.
        assert!(limit.begin(ANN, now + CALL_WINDOW).is_none());
        assert!(limit.begin(BOB, now).is_some());
        running.pop();
        assert!(limit.begin(ANN, now + CALL_WINDOW).is_some());
    }

    #[test]
    fn the_table_forgets_accounts_whose_window_ended() {
        let limit = Arc::new(CallLimit::default());
        let start = Instant::now();
        let running = limit.begin(ANN, start);
        for account in 10..20 {
            drop(limit.begin(account, start));
        }
        assert_eq!(locked(&limit.accounts).len(), 11);
        drop(limit.begin(BOB, start + CALL_WINDOW));
        // The account that still runs a call stays.
        assert_eq!(locked(&limit.accounts).len(), 2);
        drop(running);
    }
}

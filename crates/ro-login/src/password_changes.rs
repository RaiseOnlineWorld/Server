//! The accounts whose password changed a moment ago (Phase 8 Task 12).
//!
//! A login reads the hash, checks the password for some tens of milliseconds and only then opens a
//! session. A change of the password in between ends every session there is, but not the one that login
//! is about to open with the old password. So a login asks here after it opened its session whether the
//! password changed since it began, and gives the session up if it did. The change is noted first and the
//! sessions are ended after it; whichever comes first, one of the two sees the other.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use ro_util::AccountId;

use crate::config::REQUEST_TIMEOUT;

/// How long a change is remembered: longer than any request lives.
const REMEMBERED: Duration = Duration::from_secs(60);
const _: () = assert!(REMEMBERED.as_secs() > REQUEST_TIMEOUT.as_secs());

/// The changes of the last minute (server memory).
#[derive(Debug, Default)]
pub(crate) struct PasswordChanges {
    at: Mutex<HashMap<AccountId, Instant>>,
}

impl PasswordChanges {
    /// The password of `account` changed at `now`; called before its sessions are ended.
    pub(crate) fn note(&self, account: AccountId, now: Instant) {
        let mut at = self.at.lock().unwrap_or_else(PoisonError::into_inner);
        at.retain(|_, changed| now.saturating_duration_since(*changed) < REMEMBERED);
        at.insert(account, now);
    }

    /// Whether the password of `account` changed at or after `started`.
    pub(crate) fn since(&self, account: AccountId, started: Instant) -> bool {
        self.at
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&account)
            .is_some_and(|changed| *changed >= started)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_login_that_began_before_the_change_is_found() {
        let changes = PasswordChanges::default();
        let start = Instant::now();
        let at = |s: u64| start + Duration::from_secs(s);
        let (ann, bob) = (AccountId(1), AccountId(2));
        changes.note(ann, at(5));
        assert!(changes.since(ann, at(4)));
        assert!(changes.since(ann, at(5)), "the same moment");
        assert!(!changes.since(ann, at(6)));
        assert!(!changes.since(bob, at(4)));
        // Forgotten a minute later, by the next change.
        changes.note(bob, at(65));
        assert!(!changes.since(ann, at(4)));
    }
}

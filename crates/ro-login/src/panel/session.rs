//! The sessions of the panel (server memory only; a restart ends them all). A session is a random number
//! of 256 bits in a cookie that no script can read and no other site can send; its forms carry a second
//! one (`csrf`).
//!
//! It ends by the logout, after [`IDLE`] without a request, after [`LONGEST`] in any case, by a change of
//! the account's password, and when the account opens more than [`PER_ACCOUNT`].

use std::collections::HashMap;
use std::time::{Duration, Instant};

use ro_db::PasswordHash;
use ro_util::AccountId;

use super::notice::Notice;

/// A session without a request ends after this time (guessed).
pub const IDLE: Duration = Duration::from_secs(30 * 60);
/// A session ends after this time, used or not (guessed).
pub const LONGEST: Duration = Duration::from_secs(12 * 60 * 60);
/// Sessions one account may have; the least used one goes (guessed).
pub const PER_ACCOUNT: usize = 5;
/// Sessions of all accounts; the least used one goes (guessed).
pub const MAX_SESSIONS: usize = 10_000;

/// A session as a request sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Session {
    pub(super) account: AccountId,
    pub(super) login_name: String,
    /// The token every form of the session carries.
    pub(super) csrf: String,
    /// The password it was opened with, where a change of it ends the session (`editor`).
    pub(super) password: Option<PasswordHash>,
    /// What the last form came to, for the next page.
    pub(super) notice: Option<Notice>,
    opened: Instant,
    used: Instant,
}

impl Session {
    fn is_over(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.used) >= IDLE
            || now.saturating_duration_since(self.opened) >= LONGEST
    }
}

/// Every session, by its cookie.
#[derive(Default)]
pub(super) struct Sessions {
    by_id: HashMap<String, Session>,
}

impl Sessions {
    /// Opens the session `id` of `account`.
    pub(super) fn open(
        &mut self,
        id: String,
        csrf: String,
        (account, login_name): (AccountId, String),
        now: Instant,
    ) {
        self.by_id.retain(|_, session| !session.is_over(now));
        while self.count_of(account) >= PER_ACCOUNT {
            if !self.drop_least_used(|session| session.account == account) {
                break;
            }
        }
        if self.by_id.len() >= MAX_SESSIONS {
            self.drop_least_used(|_| true);
        }
        self.by_id.insert(
            id,
            Session {
                account,
                login_name,
                csrf,
                password: None,
                notice: None,
                opened: now,
                used: now,
            },
        );
    }

    /// Ties the session `id` to the password it was opened with.
    pub(super) fn bind(&mut self, id: &str, password: PasswordHash) {
        if let Some(session) = self.by_id.get_mut(id) {
            session.password = Some(password);
        }
    }

    fn count_of(&self, account: AccountId) -> usize {
        self.by_id.values().filter(|s| s.account == account).count()
    }

    /// Drops the least used session `of` holds for; `false` when there is none.
    fn drop_least_used(&mut self, of: impl Fn(&Session) -> bool) -> bool {
        let oldest = self
            .by_id
            .iter()
            .filter(|(_, session)| of(session))
            .min_by_key(|(_, session)| session.used)
            .map(|(id, _)| id.clone());
        oldest.is_some_and(|id| self.by_id.remove(&id).is_some())
    }

    /// The live session `id`; the request counts as a use.
    pub(super) fn find(&mut self, id: &str, now: Instant) -> Option<Session> {
        let session = self.by_id.get_mut(id)?;
        if session.is_over(now) {
            self.by_id.remove(id);
            return None;
        }
        session.used = now;
        Some(session.clone())
    }

    /// Leaves `notice` for the next page of the session.
    pub(super) fn tell(&mut self, id: &str, notice: Notice) {
        if let Some(session) = self.by_id.get_mut(id) {
            session.notice = Some(notice);
        }
    }

    /// The next page was written: its notice is gone.
    pub(super) fn told(&mut self, id: &str) {
        if let Some(session) = self.by_id.get_mut(id) {
            session.notice = None;
        }
    }

    /// Ends the session `id`.
    pub(super) fn close(&mut self, id: &str) {
        self.by_id.remove(id);
    }

    /// Ends every session of `account`.
    pub(super) fn close_account(&mut self, account: AccountId) {
        self.by_id.retain(|_, session| session.account != account);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANN: AccountId = AccountId(1);
    const BOB: AccountId = AccountId(2);

    fn open(sessions: &mut Sessions, id: &str, account: AccountId, now: Instant) {
        sessions.open(
            id.to_owned(),
            format!("csrf-{id}"),
            (account, String::new()),
            now,
        );
    }

    #[test]
    fn a_session_ends_idle_and_in_any_case() {
        let mut sessions = Sessions::default();
        let start = Instant::now();
        open(&mut sessions, "a", ANN, start);
        let mut now = start + IDLE - Duration::from_secs(1);
        assert!(sessions.find("a", now).is_some());
        now += IDLE;
        assert!(sessions.find("a", now).is_none(), "idle");
        assert!(sessions.by_id.is_empty());

        open(&mut sessions, "b", ANN, start);
        let mut now = start;
        while now + IDLE / 2 < start + LONGEST {
            now += IDLE / 2;
            assert!(sessions.find("b", now).is_some());
        }
        assert!(now > start + IDLE * 2, "vacuum guard: it was used on");
        assert!(sessions.find("b", start + LONGEST).is_none());
    }

    #[test]
    fn an_account_has_a_few_sessions_and_the_least_used_one_goes() {
        let mut sessions = Sessions::default();
        let start = Instant::now();
        open(&mut sessions, "bob", BOB, start);
        for n in 0..PER_ACCOUNT {
            let at = start + Duration::from_secs(u64::try_from(n).unwrap());
            open(&mut sessions, &format!("a{n}"), ANN, at);
        }
        let later = start + Duration::from_secs(60);
        assert!(sessions.find("a0", later).is_some(), "used again");
        open(&mut sessions, "new", ANN, later);
        assert!(sessions.find("a1", later).is_none(), "the least used");
        for id in ["a0", "a2", "a3", "a4", "new", "bob"] {
            assert!(sessions.find(id, later).is_some(), "{id}");
        }
    }

    #[test]
    fn all_sessions_of_an_account_end_together() {
        let mut sessions = Sessions::default();
        let now = Instant::now();
        open(&mut sessions, "a", ANN, now);
        open(&mut sessions, "b", ANN, now);
        open(&mut sessions, "c", BOB, now);
        sessions.close_account(ANN);
        assert!(sessions.find("a", now).is_none());
        assert!(sessions.find("b", now).is_none());
        assert!(sessions.find("c", now).is_some());
    }
}

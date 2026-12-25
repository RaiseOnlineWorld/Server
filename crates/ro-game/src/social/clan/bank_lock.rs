//! Who uses the Clan Bank (Phase 6 Task 12c): one member of a clan at a time.
//!
//! The client of build 17.0.0 names who holds the bank (`OnClientClanBankaInUse.LockHolderName`), shows how
//! long the own session still lasts (`SessionRemainingSeconds`) and hears that the server closed it
//! (`OnClientClanBankaClosedByServer`). That this is a lock with a time limit is **inferred** from these
//! names (`docs/data/official-schema-check.md` 3.1), and the official server names the ends `SessionExpired` and `LockLost`;
//! its length and that neither use nor a second opening renews it are `guessed`.
//!
//! | The session ends | By |
//! |---|---|
//! | its holder closes the bank | [`super::ClanCommand::BankClose`] |
//! | its holder leaves the zone: a logout, a lost connection, a gate | [`super::ClanCommand::Gone`] of its instance |
//! | its holder leaves the clan or is removed | with the membership |
//! | the clan ends | with it |
//! | its time is over | by itself; the sweep only tells its holder |
//! | Clan Premium ends | the sweep; the bank opens again for what still lies in it |
//!
//! **Memory only.** Every end but the last can be lost, with a full queue or an instance that stopped; the
//! time limit then frees the bank, and a restart of the server frees every one. A move that began in time is
//! carried out also when the session ends meanwhile: it holds the clan, so the next holder sees what it left.

use std::collections::BTreeMap;

use jiff::Timestamp;
use ro_util::{CharacterId, ClanId};

/// A member at the bank.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Session {
    /// Who.
    pub holder: CharacterId,
    /// It is over from this moment on.
    pub until: Timestamp,
    /// Clan Premium ran at the opening: the session ends with it.
    pub had_premium: bool,
}

/// The open sessions, one for each clan at most.
#[derive(Debug, Default)]
pub(super) struct BankLock(BTreeMap<ClanId, Session>);

impl BankLock {
    /// The session at the bank of `clan` at `at`.
    pub fn at(&self, clan: ClanId, at: Timestamp) -> Option<Session> {
        self.0.get(&clan).copied().filter(|open| open.until > at)
    }

    /// The session at the bank of `clan`, over or not.
    pub fn of(&self, clan: ClanId) -> Option<Session> {
        self.0.get(&clan).copied()
    }

    /// `session` begins at the bank of `clan`; the caller looked that nobody else uses it.
    pub fn open(&mut self, clan: ClanId, session: Session) {
        self.0.insert(clan, session);
    }

    /// `who` uses no bank any more.
    pub fn release(&mut self, who: CharacterId) {
        self.0.retain(|_, open| open.holder != who);
    }

    /// The bank of `clan` is gone.
    pub fn forget(&mut self, clan: ClanId) {
        self.0.remove(&clan);
    }

    /// Every session nobody took out yet, over or not.
    pub fn sessions(&self) -> impl Iterator<Item = (ClanId, Session)> + '_ {
        self.0.iter().map(|(clan, open)| (*clan, *open))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test code")]
mod tests {
    use jiff::SignedDuration;

    use super::*;

    const WOLVES: ClanId = ClanId(1);
    const BEARS: ClanId = ClanId(2);
    const A: CharacterId = CharacterId(1);
    const B: CharacterId = CharacterId(2);

    fn second(second: i64) -> Timestamp {
        Timestamp::UNIX_EPOCH + SignedDuration::from_secs(second)
    }

    fn until(holder: CharacterId, end: i64) -> Session {
        Session {
            holder,
            until: second(end),
            had_premium: true,
        }
    }

    #[test]
    fn a_session_ends_with_its_time_whether_anybody_looks_or_not() {
        let mut lock = BankLock::default();
        lock.open(WOLVES, until(A, 10));
        lock.open(BEARS, until(B, 20));
        assert_eq!(lock.at(WOLVES, second(9)).unwrap().holder, A);
        assert_eq!(lock.at(WOLVES, second(10)), None);
        assert_eq!(lock.of(WOLVES).unwrap().holder, A, "not told yet");
        assert_eq!(lock.sessions().count(), 2);
        assert_eq!(lock.at(BEARS, second(10)).unwrap().holder, B);
    }

    #[test]
    fn a_holder_gives_up_its_own_bank_only() {
        let mut lock = BankLock::default();
        lock.open(WOLVES, until(A, 10));
        lock.release(B);
        assert!(lock.at(WOLVES, second(0)).is_some());
        lock.release(A);
        assert_eq!(lock.at(WOLVES, second(0)), None);
        lock.open(WOLVES, until(B, 10));
        lock.forget(BEARS);
        assert!(lock.at(WOLVES, second(0)).is_some());
        lock.forget(WOLVES);
        assert_eq!(lock.at(WOLVES, second(0)), None);
    }
}

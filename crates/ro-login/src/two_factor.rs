//! The game login's two-factor step (K414 (4), K412 (2); `docs/phase-11/re-p11-a2-followup-CORRECTION-login-2fa.md`).
//!
//! The client logs in at `/login` and, when the answer has `redirect: "security"`, shows its 6-digit field and sends
//! the code to `/security` with that answer's token; the reply carries no new token, so the client goes on with the
//! token and session key of `/login`. So the server opens the session at `/login` as for any login, and holds it
//! **closed** ([`TwoFactorGate`]) until `/security` took the account's current code: every endpoint that checks a
//! session refuses a closed one as "not logged in" (`handlers::authenticate`).
//!
//! - **The code** is judged by the game's own desk through [`LoginTwoFactor`] (the server gives it): the current
//!   TOTP code, each code once, its wrong ones counted with the item lock's (K198 (1) waits; no second limit here).
//! - **Its time** ([`CODE_WINDOW`], guessed): a code that comes later ends the session; the player logs in again.
//! - **Bounded** ([`MOST_WAITING`], guessed): a login past it is refused, never let in; a closed session is forgotten
//!   only once its session token has expired, so forgetting never opens one.
//! - No code, token or session key reaches a log line (R-SEC-1): the lines name the account id.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use ro_util::AccountId;

/// How long `/security` takes the code after `/login` (guessed: time to open the app and type six digits twice).
pub const CODE_WINDOW: Duration = Duration::from_secs(5 * 60);

/// Logins that wait for their code at once (guessed); a further one is refused.
pub const MOST_WAITING: usize = 10_000;

/// A boxed future of [`LoginTwoFactor`].
pub type LoginTwoFactorFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// What the desk said of a code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeVerdict {
    /// The account's current code, not used before.
    Correct,
    /// Wrong or used already; the wait before the next attempt is judged.
    Wrong(Duration),
    /// Too many wrong ones: not judged, the account waits this long.
    Wait(Duration),
    /// The account has no 2FA on (any more).
    NotOn,
    /// The check could not be made.
    Unavailable,
}

/// The accounts' 2FA as the login sees it. `ro-login` does not import `ro-game` (R-ARCH-5): the server implements
/// it over the database and the game's desk; the tests give a fake.
pub trait LoginTwoFactor: Send + Sync + 'static {
    /// Whether `account` has 2FA on; `None` when it cannot be told.
    fn is_on(&self, account: AccountId) -> LoginTwoFactorFuture<'_, Option<bool>>;

    /// The desk's word on `code` for `account`.
    fn check(&self, account: AccountId, code: String) -> LoginTwoFactorFuture<'_, CodeVerdict>;
}

/// A login that waits for its code.
#[derive(Debug, Clone, Copy)]
struct Waiting {
    account: AccountId,
    asked_at: Instant,
    /// When its session token expires: after that it is forgotten safely.
    token_until: Instant,
}

/// Where a session stands for `/security`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Waits {
    /// It waits for no code.
    No,
    /// It waits for the code of this account.
    Yes(AccountId),
    /// Its code came too late.
    TooLate(AccountId),
}

/// The 2FA of the login: the desk, once the server gave it, and the sessions that wait for their code (keyed by
/// the session key's text, never logged).
#[derive(Default)]
pub(crate) struct TwoFactorGate {
    desk: OnceLock<Arc<dyn LoginTwoFactor>>,
    waiting: Mutex<HashMap<String, Waiting>>,
}

impl std::fmt::Debug for TwoFactorGate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TwoFactorGate")
            .field("desk", &self.desk.get().is_some())
            .finish_non_exhaustive()
    }
}

impl TwoFactorGate {
    /// Gives the desk; a second one is ignored (the first stays).
    pub(crate) fn set_desk(&self, desk: Arc<dyn LoginTwoFactor>) -> bool {
        self.desk.set(desk).is_ok()
    }

    /// The desk, when the server gave one.
    pub(crate) fn desk(&self) -> Option<&Arc<dyn LoginTwoFactor>> {
        self.desk.get()
    }

    fn waiting(&self) -> MutexGuard<'_, HashMap<String, Waiting>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The session `session` of `account` waits for its code from `now`; its token lives `token_ttl`. `false` when
    /// [`MOST_WAITING`] logins wait already (the login is then refused).
    pub(crate) fn close(
        &self,
        session: &str,
        account: AccountId,
        now: Instant,
        token_ttl: Duration,
    ) -> bool {
        let mut waiting = self.waiting();
        waiting.retain(|_, entry| entry.token_until > now);
        if waiting.len() >= MOST_WAITING {
            return false;
        }
        let token_until = now.checked_add(token_ttl).unwrap_or(now);
        waiting.insert(
            session.to_owned(),
            Waiting {
                account,
                asked_at: now,
                token_until,
            },
        );
        true
    }

    /// Whether `session` waits for its code (it is closed for every other endpoint).
    pub(crate) fn is_closed(&self, session: &str) -> bool {
        self.waiting().contains_key(session)
    }

    /// Where `session` stands at `now`.
    pub(crate) fn waits(&self, session: &str, now: Instant) -> Waits {
        match self.waiting().get(session) {
            None => Waits::No,
            Some(entry) if now.saturating_duration_since(entry.asked_at) > CODE_WINDOW => {
                Waits::TooLate(entry.account)
            }
            Some(entry) => Waits::Yes(entry.account),
        }
    }

    /// `session` waits no more: its code was taken, or it ended.
    pub(crate) fn open(&self, session: &str) {
        self.waiting().remove(session);
    }
}

/// Exactly six ASCII digits: anything else is no code and does not reach the desk.
pub(crate) fn is_code(typed: &str) -> bool {
    typed.len() == 6 && typed.bytes().all(|b| b.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TTL: Duration = Duration::from_secs(7_200);

    #[test]
    fn a_session_waits_until_it_is_opened_and_its_code_has_a_time() {
        let gate = TwoFactorGate::default();
        let start = Instant::now();
        assert!(gate.close("k1", AccountId(1), start, TTL));
        assert!(gate.is_closed("k1"));
        assert!(!gate.is_closed("k2"));
        assert_eq!(gate.waits("k1", start), Waits::Yes(AccountId(1)));
        assert_eq!(
            gate.waits("k1", start + CODE_WINDOW + Duration::from_secs(1)),
            Waits::TooLate(AccountId(1))
        );
        assert_eq!(gate.waits("k2", start), Waits::No);
        gate.open("k1");
        assert!(!gate.is_closed("k1"));
    }

    #[test]
    fn a_closed_session_is_forgotten_only_after_its_token_expired() {
        let gate = TwoFactorGate::default();
        let start = Instant::now();
        assert!(gate.close("old", AccountId(1), start, TTL));
        assert!(gate.close("new", AccountId(2), start + TTL / 2, TTL));
        assert!(gate.is_closed("old"), "its token still lives");
        assert!(gate.close("later", AccountId(3), start + TTL, TTL));
        assert!(!gate.is_closed("old"), "forgotten with its token");
        assert!(gate.is_closed("new"));
    }

    #[test]
    fn only_six_ascii_digits_are_a_code() {
        assert!(is_code("012345"));
        for bad in ["12345", "1234567", "12a456", " 12345", "١٢٣٤٥٦", ""] {
            assert!(!is_code(bad), "{bad:?}");
        }
    }
}

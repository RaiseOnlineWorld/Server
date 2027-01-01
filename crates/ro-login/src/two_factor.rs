//! The game login's two-factor step (K414 (4), K412 (2); `docs/phase-11/re-p11-a2-followup-CORRECTION-login-2fa.md`).
//!
//! The client logs in at `/login` and, when the answer has `redirect: "security"`, shows its 6-digit field and sends
//! the code to `/security` with that answer's token; the reply carries no new token, so the client goes on with the
//! token and session key of `/login`. So the session key is drawn at `/login`, but World only **holds** the session
//! (`WorldGateway::hold_session_from`, r2-gm-auth-1): until `/security` took the account's current code and released
//! it, the key names no account and no character at any door (the login API, the web shop, the clan socket, the
//! zone), and it replaces no session of the account. The login API keeps the waiting login at its gate
//! ([`TwoFactorGate`]), which `/security` and `/logout` read; every other endpoint refuses it as "not logged in"
//! (`handlers::authenticate`, and World does not know it).
//!
//! - **The code** is judged by the game's own desk through [`LoginTwoFactor`] (the server gives it): the current
//!   TOTP code, each code once, its wrong ones counted with the item lock's (K198 (1) waits; no second limit here).
//! - **Its time** ([`CODE_WINDOW`], guessed): a code that comes later ends the session; the player logs in again.
//! - **Bounded** ([`MOST_WAITING`], guessed): a login past it is refused, never let in. A waiting login is forgotten
//!   once its session token has expired (once its code's time is over, when the token outlives what the clock holds),
//!   or once World ended its held session (a newer login of its account, a logout). Forgetting never opens one: only
//!   `/security` releases a held session.
//! - **Bounded per account** ([`MOST_WAITING_PER_ACCOUNT`], K423 (1), guessed): one account that logs in again and
//!   again without its code cannot fill the gate for the others (auth-web-1); a login past its bound is refused like a full gate,
//!   under its own reason ([`GateFull`]).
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

/// Logins of one account that wait for their code at once (K423 (1), guessed); a further one of that account is
/// refused. A login first ends its account's earlier waiting logins (K423 (1): the newest wins, as World keeps one
/// session per account),
/// so only logins that run at the same moment, or whose held session World could not end, count here.
pub const MOST_WAITING_PER_ACCOUNT: usize = 4;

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
    /// When it is forgotten: its session token's expiry, or, when the token outlives what the clock holds (an
    /// operator's "no expiry"), the end of its code's time (check of BATCH26), never its login's moment (auth-web-2).
    /// `None` only when neither fits the clock: then time does not forget it.
    forget_at: Option<Instant>,
}

/// Why the gate takes no further login: it is refused, never let in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GateFull {
    /// [`MOST_WAITING`] logins wait.
    Everyone,
    /// [`MOST_WAITING_PER_ACCOUNT`] logins of the account wait.
    Account,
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

    /// The session `session` of `account` waits for its code from `now`; its token lives `token_ttl`. Refused (and
    /// then not waiting) when [`MOST_WAITING`] logins wait already, or [`MOST_WAITING_PER_ACCOUNT`] of `account`.
    pub(crate) fn close(
        &self,
        session: &str,
        account: AccountId,
        now: Instant,
        token_ttl: Duration,
    ) -> Result<(), GateFull> {
        let mut waiting = self.waiting();
        waiting.retain(|_, entry| entry.forget_at.is_none_or(|until| until > now));
        if waiting.len() >= MOST_WAITING {
            return Err(GateFull::Everyone);
        }
        let of_account = waiting
            .iter()
            .filter(|(key, entry)| entry.account == account && key.as_str() != session)
            .count();
        if of_account >= MOST_WAITING_PER_ACCOUNT {
            return Err(GateFull::Account);
        }
        let forget_at = now
            .checked_add(token_ttl)
            .or_else(|| now.checked_add(CODE_WINDOW));
        waiting.insert(
            session.to_owned(),
            Waiting {
                account,
                asked_at: now,
                forget_at,
            },
        );
        Ok(())
    }

    /// The account whose login waits with `session`, if one does.
    pub(crate) fn account_of(&self, session: &str) -> Option<AccountId> {
        self.waiting().get(session).map(|entry| entry.account)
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

    /// The sessions of `account` other than `session` that wait for their code (their keys, never logged).
    pub(crate) fn others_of(&self, account: AccountId, session: &str) -> Vec<String> {
        self.waiting()
            .iter()
            .filter(|(key, entry)| entry.account == account && key.as_str() != session)
            .map(|(key, _)| key.clone())
            .collect()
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
        assert_eq!(Ok(()), gate.close("k1", AccountId(1), start, TTL));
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
        assert_eq!(Ok(()), gate.close("old", AccountId(1), start, TTL));
        assert_eq!(
            Ok(()),
            gate.close("new", AccountId(2), start + TTL / 2, TTL)
        );
        assert!(gate.is_closed("old"), "its token still lives");
        assert_eq!(Ok(()), gate.close("later", AccountId(3), start + TTL, TTL));
        assert!(!gate.is_closed("old"), "forgotten with its token");
        assert!(gate.is_closed("new"));
    }

    /// auth-web-2: a token lifetime past what the clock holds (an operator's "no expiry") never expires the entry at
    /// the moment of its login, and it does not hold its place for ever either (check of BATCH26): it is forgotten
    /// once its code's time is over, when it can only come too late. Forgetting it opens nothing: World holds the
    /// session until `/security` releases it (r2-gm-auth-1).
    #[test]
    fn a_token_lifetime_past_the_clock_is_forgotten_after_the_codes_time() {
        let gate = TwoFactorGate::default();
        let start = Instant::now();
        assert_eq!(
            Ok(()),
            gate.close("forever", AccountId(1), start, Duration::MAX)
        );
        assert_eq!(
            Ok(()),
            gate.close("at-once", AccountId(2), start, Duration::MAX)
        );
        assert!(
            gate.is_closed("forever"),
            "not forgotten at its login's moment"
        );
        let in_time = start + CODE_WINDOW - Duration::from_secs(1);
        assert_eq!(Ok(()), gate.close("next", AccountId(3), in_time, TTL));
        assert!(
            gate.is_closed("forever"),
            "vacuum guard: kept while its code may come"
        );
        assert_eq!(gate.waits("forever", in_time), Waits::Yes(AccountId(1)));
        let over = start + CODE_WINDOW;
        assert_eq!(Ok(()), gate.close("last", AccountId(4), over, TTL));
        assert!(
            !gate.is_closed("forever"),
            "forgotten once its code's time is over"
        );
        assert!(gate.is_closed("next"), "an entry of a short token stays");
    }

    /// auth-web-1: one account that logs in again and again and never sends its code does not fill the gate for
    /// every other account: its own logins stop at its bound, and another account's login still waits for its code.
    #[test]
    fn one_account_cannot_fill_the_gate_for_the_others() {
        let gate = TwoFactorGate::default();
        let start = Instant::now();
        let taken = (0..MOST_WAITING)
            .filter(|i| {
                gate.close(&format!("a{i}"), AccountId(1), start, TTL)
                    .is_ok()
            })
            .count();
        assert_eq!(
            gate.close("b", AccountId(2), start, TTL),
            Ok(()),
            "another account still logs in"
        );
        assert!(gate.is_closed("b"), "and its session waits for its code");
        assert!(
            taken > 0 && gate.is_closed("a0"),
            "vacuum guard: the account's first logins wait"
        );
        assert_eq!(taken, MOST_WAITING_PER_ACCOUNT, "the account's own bound");
        assert_eq!(
            gate.close("a-next", AccountId(1), start, TTL),
            Err(GateFull::Account),
            "past its bound the account's login is refused, never let in, and named for it"
        );
        assert!(!gate.is_closed("a-next"));
    }

    /// check of BATCH26: a login refused because the whole gate is full is told apart from one refused by its
    /// account's own bound, so the operator sees which of the two it was.
    #[test]
    fn a_full_gate_is_told_apart_from_a_full_account() {
        let gate = TwoFactorGate::default();
        let start = Instant::now();
        let taken = (0..MOST_WAITING)
            .filter(|i| {
                let account = AccountId(i64::try_from(*i).unwrap());
                gate.close(&format!("k{i}"), account, start, TTL).is_ok()
            })
            .count();
        assert_eq!(taken, MOST_WAITING, "vacuum guard: every place is taken");
        assert_eq!(
            gate.close("one-more", AccountId(-1), start, TTL),
            Err(GateFull::Everyone)
        );
        assert!(!gate.is_closed("one-more"));
    }

    /// The account of a waiting session is read at the gate (`/security` and `/logout` of a held session).
    #[test]
    fn the_account_of_a_waiting_session_is_read() {
        let gate = TwoFactorGate::default();
        let start = Instant::now();
        assert_eq!(Ok(()), gate.close("a1", AccountId(1), start, TTL));
        assert_eq!(gate.account_of("a1"), Some(AccountId(1)));
        assert_eq!(gate.account_of("b1"), None);
        gate.open("a1");
        assert_eq!(gate.account_of("a1"), None);
    }

    /// The other waiting sessions of an account are named, those of other accounts and the asking one are not.
    #[test]
    fn the_other_sessions_of_an_account_are_named() {
        let gate = TwoFactorGate::default();
        let start = Instant::now();
        for (key, account) in [("a1", 1), ("a2", 1), ("b1", 2)] {
            assert_eq!(Ok(()), gate.close(key, AccountId(account), start, TTL));
        }
        let mut others = gate.others_of(AccountId(1), "a2");
        others.sort();
        assert_eq!(others, ["a1"]);
        assert_eq!(gate.others_of(AccountId(2), "new"), ["b1"]);
        assert!(gate.others_of(AccountId(3), "c1").is_empty());
    }

    #[test]
    fn only_six_ascii_digits_are_a_code() {
        assert!(is_code("012345"));
        for bad in ["12345", "1234567", "12a456", " 12345", "١٢٣٤٥٦", ""] {
            assert!(!is_code(bad), "{bad:?}");
        }
    }
}

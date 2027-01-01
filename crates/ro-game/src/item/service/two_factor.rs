//! The 2FA code of the item lock (K412 (2), K411 (5); official: F 17945, 2025-04-01): once the account has
//! switched its two-factor authentication on in the web panel, `Server_ProtectItem` takes the account's
//! current 6-digit TOTP code instead of the seal password.
//!
//! **Where the state comes from.** The seal desk ([`super::desk`]) reads it itself, off the tick, at every
//! check ([`TotpLookup`]): no field is carried through the character's entry or the player, and a change in
//! the panel counts for the next lock at once. A failed read, or a secret the server cannot open (no key
//! configured, or another key), is "not available", never a fall back to the seal password.
//!
//! **One code, one use** (RFC 6238 section 5.2): the desk remembers the step of the last code it took for
//! each account and refuses that step and older ones as wrong ([`super::desk`]).

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use ro_db::totp::{self, TotpKey};
use ro_db::{DbError, PgAccountPanel};
use ro_util::AccountId;

/// The answer of a [`TotpLookup`]: the sealed secret while the account's 2FA is on.
pub type TotpLookupFuture<'a> =
    Pin<Box<dyn Future<Output = Result<Option<Vec<u8>>, DbError>> + Send + 'a>>;

/// Where the desk reads the 2FA state of an account.
pub trait TotpLookup: Send + Sync + 'static {
    /// The sealed secret of `account` while its two-factor authentication is on; `None` while it is off or
    /// only a setup waits.
    fn enabled_secret(&self, account: AccountId) -> TotpLookupFuture<'_>;
}

impl TotpLookup for PgAccountPanel {
    fn enabled_secret(&self, account: AccountId) -> TotpLookupFuture<'_> {
        Box::pin(async move { Ok(self.two_factor(account).await?.enabled()) })
    }
}

/// The 2FA state in memory, for tests.
#[derive(Debug, Default)]
pub struct MemTotpLookup {
    enabled: Mutex<HashMap<AccountId, Vec<u8>>>,
    failing: AtomicBool,
}

impl MemTotpLookup {
    /// `account` has 2FA on with the sealed secret `sealed`.
    pub fn enable(&self, account: AccountId, sealed: Vec<u8>) {
        self.map().insert(account, sealed);
    }

    /// `account` has it off.
    pub fn disable(&self, account: AccountId) {
        self.map().remove(&account);
    }

    /// Whether every read fails, as a database that does not answer.
    pub fn set_failing(&self, failing: bool) {
        self.failing.store(failing, Ordering::SeqCst);
    }

    fn map(&self) -> std::sync::MutexGuard<'_, HashMap<AccountId, Vec<u8>>> {
        self.enabled.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl TotpLookup for MemTotpLookup {
    fn enabled_secret(&self, account: AccountId) -> TotpLookupFuture<'_> {
        let read = if self.failing.load(Ordering::SeqCst) {
            Err(DbError::StoredValue("account.totp_secret_encrypted"))
        } else {
            Ok(self.map().get(&account).cloned())
        };
        Box::pin(async move { read })
    }
}

/// The desk's way to the 2FA state: the lookup and the server's key (`RO_TOTP_KEY`); without a key no
/// enabled account can lock or unlock (its checks are "not available").
#[derive(Clone)]
pub struct TotpSource {
    /// Where the state is read.
    pub lookup: Arc<dyn TotpLookup>,
    /// The key the secrets are sealed under.
    pub key: Option<TotpKey>,
}

impl std::fmt::Debug for TotpSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TotpSource")
            .field("key", &self.key)
            .finish_non_exhaustive()
    }
}

/// What the 2FA check of typed digits came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CodeCheck {
    /// The account has no 2FA on: the seal password is asked.
    NotSet,
    /// The digits are the code of this step.
    Matched(i64),
    /// They are no code of the secret now.
    Wrong,
    /// The state cannot be read or the secret not opened.
    Unavailable,
}

impl TotpSource {
    /// Checks `typed` (the digits as typed, `None` when they are no text) against the 2FA of `account` at
    /// the Unix time `unix_s`.
    pub(super) async fn check(
        &self,
        account: AccountId,
        typed: Option<&str>,
        unix_s: i64,
    ) -> CodeCheck {
        let sealed = match self.lookup.enabled_secret(account).await {
            Ok(Some(sealed)) => sealed,
            Ok(None) => return CodeCheck::NotSet,
            Err(error) => {
                tracing::warn!(account_id = account.0, %error, "2fa state not read");
                return CodeCheck::Unavailable;
            }
        };
        let Some(key) = self.key.as_ref() else {
            tracing::error!(
                account_id = account.0,
                "the account has 2fa on but the server has no RO_TOTP_KEY"
            );
            return CodeCheck::Unavailable;
        };
        let Some(secret) = totp::open(key, &sealed) else {
            tracing::error!(
                account_id = account.0,
                "the account's 2fa secret does not open with the server's key"
            );
            return CodeCheck::Unavailable;
        };
        typed
            .and_then(|typed| totp::matched_step(&secret, typed, unix_s))
            .map_or(CodeCheck::Wrong, CodeCheck::Matched)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use ro_db::totp::{NONCE_BYTES, TotpSecret, seal};

    use super::*;

    const ACCOUNT: AccountId = AccountId(3);
    /// RFC 6238 appendix B: T = 1111111111 gives ...050471 for the secret "12345678901234567890".
    const NOW: i64 = 1_111_111_111;

    fn key() -> TotpKey {
        TotpKey::new(&"k".repeat(32)).unwrap()
    }

    fn source(lookup: &Arc<MemTotpLookup>, key: Option<TotpKey>) -> TotpSource {
        TotpSource {
            lookup: Arc::clone(lookup) as Arc<dyn TotpLookup>,
            key,
        }
    }

    fn sealed() -> Vec<u8> {
        let secret = TotpSecret::from_bytes(*b"12345678901234567890");
        seal(&key(), &secret, [9; NONCE_BYTES])
    }

    #[tokio::test]
    async fn the_code_is_checked_only_for_an_account_with_2fa_on() {
        let lookup = Arc::new(MemTotpLookup::default());
        let totp = source(&lookup, Some(key()));
        assert_eq!(
            totp.check(ACCOUNT, Some("050471"), NOW).await,
            CodeCheck::NotSet
        );
        lookup.enable(ACCOUNT, sealed());
        let step = totp::step_of(NOW);
        assert_eq!(
            totp.check(ACCOUNT, Some("050471"), NOW).await,
            CodeCheck::Matched(step)
        );
        for wrong in [Some("050472"), Some("1234"), None] {
            assert_eq!(
                totp.check(ACCOUNT, wrong, NOW).await,
                CodeCheck::Wrong,
                "{wrong:?}"
            );
        }
        lookup.disable(ACCOUNT);
        assert_eq!(
            totp.check(ACCOUNT, Some("050471"), NOW).await,
            CodeCheck::NotSet,
            "switched off in the panel: at once"
        );
    }

    /// Never a fall back to the seal password: the account has 2FA on, so nothing else may unlock.
    #[tokio::test]
    async fn a_failed_read_a_missing_key_or_another_key_is_not_available() {
        let lookup = Arc::new(MemTotpLookup::default());
        lookup.enable(ACCOUNT, sealed());
        let other = TotpKey::new(&"o".repeat(32)).unwrap();
        for totp in [source(&lookup, None), source(&lookup, Some(other))] {
            assert_eq!(
                totp.check(ACCOUNT, Some("050471"), NOW).await,
                CodeCheck::Unavailable
            );
        }
        lookup.set_failing(true);
        assert_eq!(
            source(&lookup, Some(key()))
                .check(ACCOUNT, Some("050471"), NOW)
                .await,
            CodeCheck::Unavailable
        );
    }
}

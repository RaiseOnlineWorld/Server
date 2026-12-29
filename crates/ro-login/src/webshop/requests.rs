//! The request keys of a purchase and a gift (P9-614). Our page draws a random key for each purchase it
//! asks for (`/ajax/buy`, `/ajax/gift`) and sends the same key again when it got no answer, so a retry
//! after a lost answer is never a second purchase: the server answers it with what the first request
//! came to, or that it still runs. A request without a key is served as before.
//!
//! Server memory only, like the page tokens ([`super::pages`]). A restart forgets the keys, and it
//! forgets every page token as well, so no page from before a restart can send a retry at all: memory
//! covers every retry a page can make, a purchase whose commit was not confirmed included.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::{ShopFailure, ShopState, handlers, locked};

/// How long a key is kept after its request began (`guessed`): far beyond a retry of somebody who lost
/// an answer, and a page left open longer than that buys afresh.
pub const KEY_LIFETIME: Duration = Duration::from_secs(60 * 60);

/// Keys kept at most (`guessed`); beyond it the finished one that began first goes.
pub const MAX_KEYS: usize = 16_384;

/// The shortest key taken: the page draws 16 random bytes (32 hex characters); a short key could come
/// up twice by chance and swallow a purchase.
pub const MIN_KEY_CHARS: usize = 16;

/// What a finished request came to, as far as a retry must know.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Outcome {
    /// It was bought.
    Bought,
    /// The commit was not confirmed: it may have been bought.
    Unconfirmed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeyState {
    Running,
    Finished(Outcome),
}

#[derive(Debug)]
struct Entry {
    state: KeyState,
    began: Instant,
}

/// What a request's key says before the purchase is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Seen {
    /// A new key: the purchase is asked for.
    New,
    /// A request with this key still runs.
    Running,
    /// A request with this key came to this.
    Finished(Outcome),
}

/// Every key of the last [`KEY_LIFETIME`], by account.
#[derive(Debug, Default)]
pub(super) struct RequestKeys {
    entries: HashMap<(i64, String), Entry>,
}

impl RequestKeys {
    /// Notes the request `key` of `account` at `now`; [`Seen::New`] marks it running.
    pub(super) fn begin(&mut self, account: i64, key: &str, now: Instant) -> Seen {
        let alive = |began: Instant| now.saturating_duration_since(began) < KEY_LIFETIME;
        let id = (account, key.to_owned());
        if let Some(entry) = self.entries.get(&id)
            && alive(entry.began)
        {
            return match entry.state {
                KeyState::Running => Seen::Running,
                KeyState::Finished(outcome) => Seen::Finished(outcome),
            };
        }
        // Old keys go only when the table is full, so a request costs no walk through it.
        if !self.entries.contains_key(&id) && self.entries.len() >= MAX_KEYS {
            self.entries.retain(|_, entry| alive(entry.began));
        }
        if !self.entries.contains_key(&id) && self.entries.len() >= MAX_KEYS {
            let oldest = self
                .entries
                .iter()
                .filter(|(_, entry)| entry.state != KeyState::Running)
                .min_by_key(|(_, entry)| entry.began)
                .map(|(id, _)| id.clone());
            // Every one running: the account call limit bounds those, so the table grows a little.
            if let Some(oldest) = oldest {
                self.entries.remove(&oldest);
            }
        }
        self.entries.insert(
            id,
            Entry {
                state: KeyState::Running,
                began: now,
            },
        );
        Seen::New
    }

    /// Ends the request `key` of `account`: kept with `outcome`, or forgotten for `None` (nothing was
    /// bought, so the same key may ask again).
    fn finish(&mut self, account: i64, key: &str, outcome: Option<Outcome>) {
        let id = (account, key.to_owned());
        match outcome {
            Some(outcome) => {
                if let Some(entry) = self.entries.get_mut(&id) {
                    entry.state = KeyState::Finished(outcome);
                }
            }
            None => {
                self.entries.remove(&id);
            }
        }
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.entries.len()
    }
}

/// A purchase that asks with a key (or without one). Dropped before [`Pending::finish`] (the request
/// timeout dropped the handler while the payment ran), the key keeps the outcome "not confirmed".
#[derive(Debug)]
pub(super) struct Pending<'a> {
    keys: &'a Mutex<RequestKeys>,
    key: Option<(i64, String)>,
}

impl Pending<'_> {
    /// Ends the request with the gateway's answer.
    pub(super) fn finish(mut self, answer: &Result<(), ShopFailure>) {
        if let Some((account, key)) = self.key.take() {
            let outcome = match answer {
                Ok(()) => Some(Outcome::Bought),
                Err(ShopFailure::OutcomeUnknown) => Some(Outcome::Unconfirmed),
                // A refusal, or no session: nothing was paid.
                Err(_) => None,
            };
            locked(self.keys).finish(account, &key, outcome);
        }
    }
}

impl Drop for Pending<'_> {
    fn drop(&mut self) {
        if let Some((account, key)) = self.key.take() {
            locked(self.keys).finish(account, &key, Some(Outcome::Unconfirmed));
        }
    }
}

/// Why a request with a key is not asked for again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Repeat {
    /// The key is no key of our page.
    Malformed,
    /// A request with it still runs.
    Running,
    /// A request with it came to this.
    Finished(Outcome),
}

/// The answer to a request with a key that runs or ran already (our own text, `guessed`).
pub(super) const STILL_RUNNING_TEXT: &str =
    "This purchase is still running. Look in your orders box in a moment.";

/// The answer to a key that no page of ours sends (our own text, an existing one).
pub(super) const MALFORMED_TEXT: &str = "The purchase was refused.";

impl ShopState {
    /// The request `key` of `account`, sent with a purchase or a gift: `Ok` to ask for it, else why
    /// not.
    pub(super) fn begin_request(
        &self,
        account: i64,
        key: Option<&str>,
    ) -> Result<Pending<'_>, Repeat> {
        let Some(key) = key else {
            return Ok(Pending {
                keys: &self.requests,
                key: None,
            });
        };
        if key.len() < MIN_KEY_CHARS || !handlers::bounded(key) {
            return Err(Repeat::Malformed);
        }
        match locked(&self.requests).begin(account, key, self.clock.now()) {
            Seen::New => Ok(Pending {
                keys: &self.requests,
                key: Some((account, key.to_owned())),
            }),
            Seen::Running => Err(Repeat::Running),
            Seen::Finished(outcome) => Err(Repeat::Finished(outcome)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn the_answers_of_a_repeat_have_their_turkish_form() {
        use super::super::texts::Lang;
        for text in [STILL_RUNNING_TEXT, MALFORMED_TEXT] {
            assert_ne!(Lang::Turkish.say(text), text);
            assert_eq!(Lang::English.say(text), text);
        }
    }

    #[test]
    fn a_key_runs_once_and_then_tells_its_outcome() {
        let start = Instant::now();
        let mut keys = RequestKeys::default();
        assert_eq!(keys.begin(7, KEY, start), Seen::New);
        assert_eq!(keys.begin(7, KEY, start), Seen::Running);
        // Another account's key is its own, even with the same text.
        assert_eq!(keys.begin(8, KEY, start), Seen::New);
        keys.finish(7, KEY, Some(Outcome::Bought));
        assert_eq!(keys.begin(7, KEY, start), Seen::Finished(Outcome::Bought));
        keys.finish(8, KEY, Some(Outcome::Unconfirmed));
        assert_eq!(
            keys.begin(8, KEY, start),
            Seen::Finished(Outcome::Unconfirmed)
        );
        // A refused purchase is forgotten: the same key may ask again.
        assert_eq!(keys.begin(7, "refused0refused0", start), Seen::New);
        keys.finish(7, "refused0refused0", None);
        assert_eq!(keys.begin(7, "refused0refused0", start), Seen::New);
    }

    #[test]
    fn a_key_is_kept_for_its_lifetime_only() {
        let start = Instant::now();
        let mut keys = RequestKeys::default();
        assert_eq!(keys.begin(7, KEY, start), Seen::New);
        keys.finish(7, KEY, Some(Outcome::Bought));
        let last = start + KEY_LIFETIME - Duration::from_millis(1);
        assert_eq!(keys.begin(7, KEY, last), Seen::Finished(Outcome::Bought));
        assert_eq!(keys.begin(7, KEY, start + KEY_LIFETIME), Seen::New);
    }

    #[test]
    fn beyond_the_bound_the_oldest_finished_key_goes_and_a_running_one_stays() {
        let start = Instant::now();
        let mut keys = RequestKeys::default();
        assert_eq!(keys.begin(1, "running", start), Seen::New);
        for n in 1..MAX_KEYS {
            let at = start + Duration::from_millis(u64::try_from(n).unwrap());
            assert_eq!(keys.begin(2, &format!("k{n}"), at), Seen::New);
            keys.finish(2, &format!("k{n}"), Some(Outcome::Bought));
        }
        assert_eq!(keys.len(), MAX_KEYS, "vacuum guard: the table is full");
        let later = start + Duration::from_secs(1);
        assert_eq!(keys.begin(3, "new", later), Seen::New);
        assert_eq!(keys.len(), MAX_KEYS);
        assert_eq!(keys.begin(2, "k1", later), Seen::New, "the oldest went");
        assert_eq!(keys.begin(1, "running", later), Seen::Running);
        assert_eq!(keys.begin(2, "k2", later), Seen::New, "made room for k1");
    }
}

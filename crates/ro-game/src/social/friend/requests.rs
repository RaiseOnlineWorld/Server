//! The open friend invitations: pure data ([`super`]). Memory only; a restart ends them.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use ro_util::CharacterId;

/// An invitation that waits for its answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Open {
    /// Who asks.
    pub from: CharacterId,
    /// Who is asked.
    pub to: CharacterId,
    until: Instant,
}

/// The open invitations by the text that names them.
#[derive(Debug, Default)]
pub(super) struct Requests(HashMap<String, Open>);

impl Requests {
    /// Opens an invitation named `hash` for `lifetime` from `now` on.
    pub fn open(
        &mut self,
        hash: String,
        from: CharacterId,
        to: CharacterId,
        now: Instant,
        lifetime: Duration,
    ) {
        let until = now.checked_add(lifetime).unwrap_or(now);
        self.0.insert(hash, Open { from, to, until });
    }

    /// Takes the invitation `hash` out, if `to` is the one who may answer it. Anybody else changes
    /// nothing. The task looks with [`Self::find`] and ends an invitation with [`Self::end_between`] when its
    /// change starts (P9-432); this one stays for the tests of the store.
    #[cfg(test)]
    pub fn take(&mut self, hash: &str, to: CharacterId, now: Instant) -> Option<Open> {
        self.0
            .get(hash)
            .filter(|open| open.to == to && now < open.until)?;
        self.0.remove(hash)
    }

    /// The invitation `hash`, if `to` is the one who may answer it and its time is not over; it stays open
    /// (P9-432: a refused accept keeps it).
    pub fn find(&self, hash: &str, to: CharacterId, now: Instant) -> Option<Open> {
        self.0
            .get(hash)
            .filter(|open| open.to == to && now < open.until)
            .copied()
    }

    /// Whether `from` has asked `to` and waits.
    pub fn waits(&self, from: CharacterId, to: CharacterId, now: Instant) -> bool {
        self.0
            .values()
            .any(|open| open.from == from && open.to == to && now < open.until)
    }

    /// How many invitations `from` waits for.
    pub fn sent_by(&self, from: CharacterId) -> usize {
        self.0.values().filter(|open| open.from == from).count()
    }

    /// How many invitations wait for `to`.
    pub fn waiting_for(&self, to: CharacterId) -> usize {
        self.0.values().filter(|open| open.to == to).count()
    }

    /// Ends the invitations between the two, in both directions.
    pub fn end_between(&mut self, a: CharacterId, b: CharacterId) {
        self.0
            .retain(|_, open| (open.from, open.to) != (a, b) && (open.from, open.to) != (b, a));
    }

    /// Ends the invitations whose time is over at `now`.
    pub fn sweep(&mut self, now: Instant) {
        self.0.retain(|_, open| now < open.until);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test code")]
mod tests {
    use super::*;

    const A: CharacterId = CharacterId(1);
    const B: CharacterId = CharacterId(2);
    const C: CharacterId = CharacterId(3);
    const LIFE: Duration = Duration::from_secs(60);

    #[test]
    fn only_the_asked_one_answers_and_once() {
        let now = Instant::now();
        let mut requests = Requests::default();
        requests.open("x".to_owned(), A, B, now, LIFE);
        assert!(requests.waits(A, B, now) && !requests.waits(B, A, now));
        assert!(requests.take("x", A, now).is_none());
        assert!(requests.take("x", C, now).is_none());
        assert!(requests.take("y", B, now).is_none());
        assert_eq!(requests.take("x", B, now).unwrap().from, A);
        assert!(requests.take("x", B, now).is_none());
    }

    #[test]
    fn an_invitation_ends_with_its_time() {
        let now = Instant::now();
        let mut requests = Requests::default();
        requests.open("x".to_owned(), A, B, now, LIFE);
        requests.open("y".to_owned(), C, B, now + LIFE / 2, LIFE);
        assert_eq!((requests.sent_by(A), requests.waiting_for(B)), (1, 2));
        assert!(!requests.waits(A, B, now + LIFE));
        assert!(requests.take("x", B, now + LIFE).is_none());
        requests.sweep(now + LIFE);
        assert_eq!((requests.sent_by(A), requests.waiting_for(B)), (0, 1));
        requests.end_between(B, C);
        assert_eq!(requests.waiting_for(B), 0);
    }
}

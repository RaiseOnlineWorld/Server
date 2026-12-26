//! The ledgers of the accounts that are not in the game: whoever leaves, or is kicked, finds its marks
//! again at the return. World owns it.

use super::{Ledger, Rules, Signature};
use crate::violation::ViolationKind;
use ro_util::AccountId;
use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, Instant};

/// Most ledgers kept. Our bound: only accounts with something on their ledger are here, and most ledgers
/// are clean a minute after the last mark.
const CAPACITY: usize = 16_384;

/// The kept ledgers.
#[derive(Debug)]
pub struct LedgerShelf {
    kept: HashMap<AccountId, Ledger>,
    capacity: usize,
}

impl Default for LedgerShelf {
    fn default() -> Self {
        Self {
            kept: HashMap::new(),
            capacity: CAPACITY,
        }
    }
}

impl LedgerShelf {
    /// Keeps the ledger of an account that leaves the game at `now`, unless nothing is on it.
    pub fn put(&mut self, account: AccountId, ledger: Ledger, now: Instant) {
        if !ledger.may_count(now) {
            self.kept.remove(&account);
            return;
        }
        if self.kept.len() >= self.capacity && !self.kept.contains_key(&account) {
            self.make_room(now);
        }
        self.kept.insert(account, ledger);
    }

    /// The ledger of an account that enters; `None` when it has none: a new one begins, with the kicks
    /// `game.account_event` knows.
    pub fn take(&mut self, account: AccountId) -> Option<Ledger> {
        self.kept.remove(&account)
    }

    /// Strikes a cause out that turned out to be our fault ([`Ledger::withdraw`]).
    pub fn withdraw(&mut self, cause: &Signature) {
        for ledger in self.kept.values_mut() {
            ledger.withdraw(cause);
        }
    }

    /// Throws the clean ledgers away and, if there are none, the one that was quiet the longest.
    fn make_room(&mut self, now: Instant) {
        self.kept.retain(|_, ledger| ledger.may_count(now));
        if self.kept.len() < self.capacity {
            return;
        }
        let quietest = self
            .kept
            .iter()
            .min_by_key(|(_, ledger)| ledger.last_at())
            .map(|(account, _)| *account);
        if let Some(account) = quietest {
            self.kept.remove(&account);
        }
    }

    /// Number of kept ledgers.
    pub fn len(&self) -> usize {
        self.kept.len()
    }

    /// `true` if none is kept.
    pub fn is_empty(&self) -> bool {
        self.kept.is_empty()
    }
}

/// A kick from before the server's start (`game.account_event`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PastKick {
    /// Who was kicked.
    pub account: AccountId,
    /// For what.
    pub kind: ViolationKind,
    /// How long ago.
    pub ago: Duration,
}

/// The ledgers the accounts start with at `now`, from their kicks, the oldest first.
pub fn past_ledgers(kicks: &[PastKick], now: Instant, rules: &Rules) -> Vec<(AccountId, Ledger)> {
    let mut ledgers: BTreeMap<AccountId, Ledger> = BTreeMap::new();
    for kick in kicks {
        ledgers
            .entry(kick.account)
            .or_default()
            .restore_kick(kick.kind, kick.ago, now, rules);
    }
    ledgers.into_iter().collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use super::super::ledger::tests::{rules, speeding};
    use super::super::{Standing, Step};
    use super::*;
    use std::time::Duration;

    fn marked(at: Instant, rules: &Rules) -> Ledger {
        let mut ledger = Ledger::default();
        ledger.judge(&speeding(), Standing::Player, false, at, rules);
        ledger
    }

    /// Leaving the game after nineteen marks does not save anybody from the twentieth.
    #[test]
    fn a_relog_does_not_clear_the_marks() {
        let rules = rules(Step::Kick);
        let start = Instant::now();
        let account = AccountId(1);
        let mut shelf = LedgerShelf::default();
        let mut steps = Vec::new();
        for s in 0..20 {
            let now = start + Duration::from_secs(s);
            let mut ledger = shelf.take(account).unwrap_or_default();
            let verdict = ledger.judge(&speeding(), Standing::Player, false, now, &rules);
            steps.push(verdict.step);
            shelf.put(account, ledger, now);
        }
        assert_eq!(steps.last(), Some(&Step::Kick));
        assert_eq!(shelf.len(), 1, "the kick itself is remembered");
    }

    #[test]
    fn a_clean_ledger_is_not_kept() {
        let rules = rules(Step::Kick);
        let start = Instant::now();
        let mut shelf = LedgerShelf::default();
        shelf.put(AccountId(1), Ledger::default(), start);
        assert!(shelf.is_empty());
        let ledger = marked(start, &rules);
        let later = start + Duration::from_secs(60);
        shelf.put(AccountId(1), ledger, later);
        assert!(shelf.is_empty());
        assert_eq!(shelf.take(AccountId(1)), None);
    }

    /// The shelf cannot be filled up: the clean ones go first, then the quietest.
    #[test]
    fn a_full_shelf_drops_the_quietest() {
        let rules = rules(Step::Kick);
        let start = Instant::now();
        let at = |s| start + Duration::from_secs(s);
        let mut shelf = LedgerShelf {
            capacity: 2,
            ..LedgerShelf::default()
        };
        shelf.put(AccountId(1), marked(at(5), &rules), at(5));
        shelf.put(AccountId(2), marked(at(1), &rules), at(5));
        shelf.put(AccountId(3), marked(at(6), &rules), at(6));
        assert_eq!(shelf.len(), 2);
        assert!(shelf.take(AccountId(2)).is_none(), "quiet since second 1");
        assert!(shelf.take(AccountId(1)).is_some());
        assert!(shelf.take(AccountId(3)).is_some());
    }

    #[test]
    fn our_fault_is_struck_out_of_the_kept_ledgers_too() {
        let rules = rules(Step::Kick);
        let now = Instant::now();
        let mut shelf = LedgerShelf::default();
        shelf.put(AccountId(1), marked(now, &rules), now);
        shelf.withdraw(&Signature::of(&speeding()));
        assert!(shelf.take(AccountId(1)).unwrap().is_clean(now, &rules));
    }
}

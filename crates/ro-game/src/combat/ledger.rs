//! The damage ledger of an NPC (plan Phase 3 Tasks 21 and 24; taken from HDKO's hate list and
//! adapted for D-4, `docs/phase-3/hdko-npc-ai.md` §2 row 7): it lives one body life and is cleared
//! at the respawn, not at the death, so the kill credit can still read it in the death's apply
//! (Task 18's reset list).
//!
//! Per attacker it keeps the damage sum, the time of the first hit and the last hit (amount, time),
//! the attackers in the order of their first hits (the client's damage list `0x145774810`, `fpl`
//! §5.1) and the monster's total. Only damage enters, never healing (`guessed (HDKO)`,
//! `Monster.cpp:902-941`). Task 21 reads it for the target switch and the re-take; Task 24 adds the
//! mode-0 loot owner read (D-4, [`DamageLedger::loot_owner_mode0`]) and Task 30 the full selector.

use std::time::Instant;

use crate::unit::{PlayerId, UnitRef};

/// One hit: its damage and when it landed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hit {
    /// The damage.
    pub amount: i32,
    /// When it landed.
    pub at: Instant,
}

/// What one attacker did to the NPC in this body life.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LedgerEntry {
    /// The attacker.
    pub by: UnitRef,
    /// The sum of its damage (saturating).
    pub sum: i64,
    /// When its first hit landed.
    pub first_hit_at: Instant,
    /// Its last hit.
    pub last_hit: Hit,
}

/// Who damaged an NPC in its current body life, in the order of their first hits.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DamageLedger {
    entries: Vec<LedgerEntry>,
    total: i64,
}

impl DamageLedger {
    /// Records `amount` damage by `by` at `at` (apply phase only). A hit that is not damage (0 or
    /// less) records nothing: healing never enters the ledger.
    pub fn record(&mut self, by: UnitRef, amount: i32, at: Instant) {
        if amount <= 0 {
            return;
        }
        let hit = Hit { amount, at };
        self.total = self.total.saturating_add(i64::from(amount));
        if let Some(entry) = self.entries.iter_mut().find(|e| e.by == by) {
            entry.sum = entry.sum.saturating_add(i64::from(amount));
            entry.last_hit = hit;
        } else {
            self.entries.push(LedgerEntry {
                by,
                sum: i64::from(amount),
                first_hit_at: at,
                last_hit: hit,
            });
        }
    }

    /// Whether `by` damaged the NPC in this body life.
    pub fn contains(&self, by: UnitRef) -> bool {
        self.entry(by).is_some()
    }

    /// The entry of `by`.
    pub fn entry(&self, by: UnitRef) -> Option<&LedgerEntry> {
        self.entries.iter().find(|e| e.by == by)
    }

    /// The last hit of `by`.
    pub fn last_hit_of(&self, by: UnitRef) -> Option<Hit> {
        self.entry(by).map(|e| e.last_hit)
    }

    /// The entries in the order of the first hits.
    pub fn entries(&self) -> impl Iterator<Item = &LedgerEntry> {
        self.entries.iter()
    }

    /// The attackers in the order of their first hits.
    pub fn attackers(&self) -> impl Iterator<Item = UnitRef> + '_ {
        self.entries.iter().map(|e| e.by)
    }

    /// The damage every attacker dealt together in this body life (saturating).
    pub fn total(&self) -> i64 {
        self.total
    }

    /// Whether nobody damaged the NPC in this body life.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The loot owner of mode 0 (D-4; the owner selection `0x145787800`, `fpl` §5.1): the player
    /// with the largest damage sum, each solo damager counting with its own damage and no range test
    /// (parties, whose members count together, are the instance's to know: [`crate::loot::owner::select`] is
    /// what it asks). The compare is `>=` over the list
    /// in the order of the first hits, so of two equal sums the **later** entry wins. A unit that is
    /// not a player is never an owner.
    pub fn loot_owner_mode0(&self) -> Option<PlayerId> {
        let mut best: Option<(PlayerId, i64)> = None;
        for entry in &self.entries {
            let UnitRef::Player(player) = entry.by else {
                continue;
            };
            if best.is_none_or(|(_, sum)| entry.sum >= sum) {
                best = Some((player, entry.sum));
            }
        }
        best.map(|(player, _)| player)
    }

    /// Forgets every attacker: the respawn starts a new body life.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.total = 0;
    }
}

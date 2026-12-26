//! The same violation by many players at once is our fault, not theirs: a new client, a wrong check, a
//! map with a hole. Then the rules stop for that violation and an alert goes out.
//!
//! A group of cheaters can bring this about on purpose where few players are. What they gain is small:
//! their moves are still refused and corrected, and the alert puts exactly their names before a GM.

use super::Signature;
use ro_util::AccountId;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, Instant};

/// When a violation counts as one of many.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CrowdSettings {
    /// At least so many different accounts.
    pub players: u32,
    /// And at least so many of a hundred players online.
    pub percent: u32,
    /// Within so many seconds.
    pub window_s: u32,
}

impl CrowdSettings {
    /// Inside one instance: a fault of one map or channel shows here first. Guessed.
    pub const INSTANCE: Self = Self {
        players: 5,
        percent: 10,
        window_s: 300,
    };
    /// Over the whole server: a fault that touches a few in every instance. Guessed.
    pub const SERVER: Self = Self {
        players: 10,
        percent: 2,
        window_s: 300,
    };

    /// How many of `online` players make a crowd.
    fn threshold(&self, online: usize) -> usize {
        let share = online
            .saturating_mul(usize::try_from(self.percent).unwrap_or(usize::MAX))
            .div_ceil(100);
        share.max(self.minimum())
    }

    fn minimum(&self) -> usize {
        // One player is never a crowd, whatever the setting says.
        usize::try_from(self.players).unwrap_or(usize::MAX).max(2)
    }

    fn window(&self) -> Duration {
        Duration::from_secs(u64::from(self.window_s))
    }
}

#[derive(Debug, Default)]
struct Cause {
    /// The accounts and when each did it last.
    players: HashMap<AccountId, Instant>,
    paused: bool,
}

/// Who did what lately, by [`Signature`]. The signatures are texts of our own code, so there are only a
/// few hundred; the accounts are those of the players here.
#[derive(Debug)]
pub struct Crowd {
    settings: CrowdSettings,
    causes: BTreeMap<Signature, Cause>,
}

impl Crowd {
    /// An empty one.
    pub fn new(settings: CrowdSettings) -> Self {
        Self {
            settings,
            causes: BTreeMap::new(),
        }
    }

    /// Notes a violation, before it is judged. `Some(n)`: with it `n` players share the cause, and its
    /// rules stop now. The caller then withdraws the cause from every ledger ([`super::Ledger::withdraw`])
    /// and raises the alert. `online` is the number of players this crowd watches.
    pub fn note(
        &mut self,
        cause: Signature,
        account: AccountId,
        online: usize,
        now: Instant,
    ) -> Option<usize> {
        let window = self.settings.window();
        let threshold = self.settings.threshold(online);
        let entry = self.causes.entry(cause).or_default();
        entry.players.insert(account, now);
        if entry.paused || entry.players.len() < threshold {
            return None;
        }
        // The old ones are only sorted out when they would make the difference.
        entry
            .players
            .retain(|_, at| now.saturating_duration_since(*at) < window);
        if entry.players.len() < threshold {
            return None;
        }
        entry.paused = true;
        Some(entry.players.len())
    }

    /// Whether the rules stand still for `cause`.
    pub fn is_paused(&self, cause: &Signature) -> bool {
        self.causes.get(cause).is_some_and(|entry| entry.paused)
    }

    /// The accounts that share `cause`, for the alert.
    pub fn accounts(&self, cause: &Signature) -> impl Iterator<Item = AccountId> {
        self.causes
            .get(cause)
            .into_iter()
            .flat_map(|entry| entry.players.keys().copied())
    }

    /// Forgets what is older than the window; to be called about once a minute. Gives the causes whose
    /// rules work again: fewer than half of the smallest crowd still did it.
    pub fn expire(&mut self, now: Instant) -> Vec<Signature> {
        let window = self.settings.window();
        let few = self.settings.minimum().div_ceil(2);
        let mut resumed = Vec::new();
        self.causes.retain(|cause, entry| {
            entry
                .players
                .retain(|_, at| now.saturating_duration_since(*at) < window);
            if entry.paused && entry.players.len() < few {
                entry.paused = false;
                resumed.push(*cause);
            }
            !entry.players.is_empty()
        });
        resumed
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use super::super::ledger::tests::{rules, speeding, violation};
    use super::super::{Ledger, Standing, Step};
    use super::*;
    use crate::violation::{Severity, ViolationKind};

    fn cause() -> Signature {
        Signature::of(&speeding())
    }

    /// A map with a hole: a whole channel is refused at the same place, and nobody is kicked.
    #[test]
    fn a_violation_of_many_stops_its_rules() {
        let rules = rules(Step::Kick);
        let start = Instant::now();
        let mut crowd = Crowd::new(CrowdSettings::INSTANCE);
        let mut ledgers: Vec<Ledger> = (0..40).map(|_| Ledger::default()).collect();
        let mut alerts = Vec::new();
        for s in 0..120 {
            let now = start + Duration::from_secs(s);
            // One more player reaches the hole each second.
            for player in 0..40_usize.min(usize::try_from(s).unwrap() + 1) {
                let account = AccountId(i64::try_from(player).unwrap());
                if let Some(players) = crowd.note(cause(), account, 40, now) {
                    alerts.push((s, players));
                    for ledger in &mut ledgers {
                        ledger.withdraw(&cause());
                    }
                }
                let paused = crowd.is_paused(&cause());
                let verdict =
                    ledgers[player].judge(&speeding(), Standing::Player, paused, now, &rules);
                assert_eq!(verdict.step, Step::Correct, "player {player} at {s} s");
            }
        }
        assert_eq!(alerts, [(4, 5)], "one alert, at the fifth player");
        assert_eq!(crowd.accounts(&cause()).count(), 40);
        for ledger in &ledgers {
            assert!(ledger.is_clean(start + Duration::from_secs(120), &rules));
        }
    }

    /// The rules of another violation go on, and a few cheaters among many players are no crowd.
    #[test]
    fn one_cause_does_not_stop_the_others() {
        let now = Instant::now();
        let mut crowd = Crowd::new(CrowdSettings::INSTANCE);
        for n in 0..5 {
            crowd.note(cause(), AccountId(n), 40, now);
        }
        assert!(crowd.is_paused(&cause()));
        let other = violation(
            ViolationKind::SpeedExceeded,
            Severity::Medium,
            "another check",
        );
        assert!(!crowd.is_paused(&Signature::of(&other)));
        let mut big = Crowd::new(CrowdSettings::INSTANCE);
        for n in 0..49 {
            assert_eq!(big.note(cause(), AccountId(n), 500, now), None);
        }
        assert_eq!(big.note(cause(), AccountId(49), 500, now), Some(50));
    }

    /// One player a hundred times, or five players over an hour, are no crowd.
    #[test]
    fn a_crowd_is_many_players_within_the_window() {
        let start = Instant::now();
        let mut crowd = Crowd::new(CrowdSettings::INSTANCE);
        for n in 0..100 {
            let now = start + Duration::from_secs(n);
            assert_eq!(crowd.note(cause(), AccountId(1), 10, now), None);
        }
        let mut slow = Crowd::new(CrowdSettings::INSTANCE);
        for n in 0..5_u32 {
            let now = start + Duration::from_secs(720) * n;
            assert_eq!(slow.note(cause(), AccountId(i64::from(n)), 10, now), None);
        }
    }

    #[test]
    fn the_rules_work_again_when_it_is_over() {
        let start = Instant::now();
        let mut crowd = Crowd::new(CrowdSettings::INSTANCE);
        for n in 0..5 {
            crowd.note(cause(), AccountId(n), 40, start);
        }
        let at = |s| start + Duration::from_secs(s);
        // Two go on, three have stopped.
        crowd.note(cause(), AccountId(0), 40, at(200));
        crowd.note(cause(), AccountId(1), 40, at(200));
        assert!(crowd.expire(at(299)).is_empty());
        assert!(crowd.is_paused(&cause()));
        assert_eq!(crowd.expire(at(300)), [cause()]);
        assert!(!crowd.is_paused(&cause()));
        assert!(crowd.expire(at(500)).is_empty());
        assert!(crowd.causes.is_empty(), "nothing is kept");
    }

    #[test]
    fn a_wrong_setting_never_makes_one_player_a_crowd() {
        let settings = CrowdSettings {
            players: 0,
            percent: 0,
            window_s: 60,
        };
        let mut crowd = Crowd::new(settings);
        let now = Instant::now();
        assert_eq!(crowd.note(cause(), AccountId(1), 1, now), None);
        assert_eq!(crowd.note(cause(), AccountId(2), 2, now), Some(2));
    }
}

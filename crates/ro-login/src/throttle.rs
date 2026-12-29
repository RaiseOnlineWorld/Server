//! The limits of `POST /login` (Phase 8 Task 3, G-P8-14): how often a name and an address may fail, how
//! many new accounts an address may make and how many of its logins run at once.
//!
//! Nobody is locked out by somebody else:
//! - **A name alone is never locked.** The wait after failed logins belongs to the name *and* the
//!   address it was tried from ([`FREE_FAILURES`], [`FIRST_WAIT_MS`]). A name tried from many addresses
//!   is answered later ([`SLOWED_ANSWER`]), right or wrong, and never refused for that.
//! - **An address that fails too often still lets its players in.** Players of one internet cafe or one
//!   mobile carrier share it. Over its limit a name that logged in from there before passes; any other
//!   name takes one of a few attempts a minute.
//!
//! Every table is bounded ([`TRACKED`], [`TRACKED_NAMES`]). A name is kept in lower case, as the account
//! lookup ignores its case, and never logged. All of it is server memory: a restart forgets it.
//!
//! Lock order: one lock, never held across an `await`.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::net::IpAddr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use ro_util::source_limit::{
    Admit, BoundedTable, Expiring, LimitSpec, SourceKey, SourceLimiter, Sources,
};

use crate::config::LoginLimits;
use crate::error::Refusal;

const MINUTE_MS: u64 = 60_000;
const HOUR_MS: u64 = 60 * MINUTE_MS;

/// New accounts made by their first login (auto-register, off by default) in one hour over every address
/// (P9-610). 100, guessed: rotating addresses cannot claim names without end.
pub const AUTO_REGISTERED_PER_HOUR: u32 = 100;

/// The window of the failed logins of one address. Ten minutes, guessed.
const FAILED_WINDOW_MS: u64 = 10 * MINUTE_MS;
/// Failed logins of one name from one address without a wait. 5, guessed.
pub const FREE_FAILURES: u32 = 5;
/// The wait after the next one; each further one doubles it. One minute, guessed.
const FIRST_WAIT_MS: u64 = MINUTE_MS;
/// The longest wait. 15 minutes, guessed.
const LONGEST_WAIT_MS: u64 = 15 * MINUTE_MS;
/// The failures of a name from an address are forgotten this long after the last one. One hour, guessed.
const FORGET_FAILURES_MS: u64 = HOUR_MS;
/// A name that logged in from an address is known there for this long. Seven days, guessed.
const KNOWN_MS: u64 = 7 * 24 * HOUR_MS;
/// Addresses that may fail for one name within [`FAILED_WINDOW_MS`] before its answers are slowed. 20,
/// guessed.
pub const SOURCES_BEFORE_SLOWED: usize = 20;
/// The extra time of every answer for a slowed name. Two seconds, guessed; far below the request
/// timeout.
pub const SLOWED_ANSWER: Duration = Duration::from_secs(2);
/// Logins of one name from one address that may run at once: the client sends one and may repeat it.
/// 2, guessed.
const RUNNING_PER_NAME: u32 = 2;
/// Logins of a slowed name that may run at once over every address, but from an address it logged in from
/// (K397 (3), P9-606).
const RUNNING_PER_SLOWED_NAME: u32 = 1;
/// Tries of a slowed name over every address within [`SLOWED_NAME_WINDOW_MS`], but from an address it logged in
/// from (K397 (3)). 30, guessed.
pub const SLOWED_NAME_TRIES: u32 = 30;
/// The window of [`SLOWED_NAME_TRIES`]. Ten minutes, guessed.
const SLOWED_NAME_WINDOW_MS: u64 = 10 * MINUTE_MS;
/// Sources and pairs of name and source remembered (guessed).
const TRACKED: usize = 65_536;
/// Names remembered, each with up to [`SOURCES_BEFORE_SLOWED`] + 1 addresses (guessed).
const TRACKED_NAMES: usize = 16_384;

/// Why a login is refused before its password is looked at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Throttled {
    /// The name failed too often from this address.
    NameWaits,
    /// The address failed too often, and the name is not known from it.
    SourceWaits,
    /// Too many logins of the name, or of the address, run now.
    AtOnce,
    /// The name is slowed (tried from many addresses): another login of it runs now, or its tries of the
    /// window are spent (K397 (3)).
    SlowedName,
}

impl Throttled {
    /// The log value and metric label.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::NameWaits => "name_waits",
            Self::SourceWaits => "source_waits",
            Self::AtOnce => "too_many_at_once",
            Self::SlowedName => "slowed_name",
        }
    }

    pub(crate) fn refusal(self) -> Refusal {
        match self {
            Self::NameWaits | Self::SourceWaits | Self::SlowedName => Refusal::LOGIN_WAIT,
            Self::AtOnce => Refusal::SERVER_ERROR,
        }
    }
}

type Pair = (String, SourceKey);

/// The failed logins of one name from one address.
#[derive(Debug, Default)]
struct Failures {
    count: u32,
    waits_until_ms: u64,
    forgotten_at_ms: u64,
}

impl Failures {
    fn add(&mut self, now_ms: u64) {
        if self.forgotten_at_ms <= now_ms {
            self.count = 0;
        }
        self.count = self.count.saturating_add(1);
        self.forgotten_at_ms = now_ms.saturating_add(FORGET_FAILURES_MS);
        if let Some(doublings) = self.count.checked_sub(FREE_FAILURES + 1) {
            let wait = 2_u64
                .checked_pow(doublings)
                .and_then(|factor| FIRST_WAIT_MS.checked_mul(factor))
                .map_or(LONGEST_WAIT_MS, |ms| ms.min(LONGEST_WAIT_MS));
            self.waits_until_ms = now_ms.saturating_add(wait);
        }
    }
}

impl Expiring for Failures {
    fn ends_ms(&self) -> u64 {
        self.forgotten_at_ms
    }

    fn holds_back(&self, now_ms: u64) -> bool {
        self.waits_until_ms > now_ms
    }
}

/// A name that logged in from an address, until this time.
#[derive(Debug)]
struct Known(u64);

impl Expiring for Known {
    fn ends_ms(&self) -> u64 {
        self.0
    }

    fn holds_back(&self, _: u64) -> bool {
        false
    }
}

/// The addresses that failed for one name in the running window, and the tries of the name while it is
/// slowed (K397 (3)).
#[derive(Debug, Default)]
struct Tried {
    ends_ms: u64,
    sources: Vec<SourceKey>,
    slowed_tries: u32,
    slowed_window_ends_ms: u64,
}

impl Tried {
    fn is_slowed(&self, now_ms: u64) -> bool {
        self.ends_ms > now_ms && self.sources.len() > SOURCES_BEFORE_SLOWED
    }

    /// Counts one try of the slowed name; `false` beyond [`SLOWED_NAME_TRIES`] in its window.
    fn admit_slowed_try(&mut self, now_ms: u64) -> bool {
        if self.slowed_window_ends_ms <= now_ms {
            self.slowed_window_ends_ms = now_ms.saturating_add(SLOWED_NAME_WINDOW_MS);
            self.slowed_tries = 0;
        }
        if self.slowed_tries >= SLOWED_NAME_TRIES {
            return false;
        }
        self.slowed_tries = self.slowed_tries.saturating_add(1);
        true
    }
}

impl Expiring for Tried {
    fn ends_ms(&self) -> u64 {
        self.ends_ms
    }

    fn holds_back(&self, now_ms: u64) -> bool {
        self.is_slowed(now_ms)
    }
}

/// The logins that run now. An entry goes when its last login ends, so the connections bound them.
#[derive(Debug, Default)]
struct Running {
    pairs: HashMap<Pair, u32>,
    sources: HashMap<SourceKey, u32>,
    /// The logins of each name over every limited address (K397 (3)).
    names: HashMap<String, u32>,
    all: u32,
}

fn leave<K: std::hash::Hash + Eq>(counts: &mut HashMap<K, u32>, key: K) {
    if let Entry::Occupied(mut entry) = counts.entry(key) {
        match entry.get().checked_sub(1) {
            Some(left @ 1..) => *entry.get_mut() = left,
            _ => {
                entry.remove();
            }
        }
    }
}

/// The accounts made by their first login over every address, in fixed windows of an hour (P9-610).
#[derive(Debug, Default)]
struct AutoRegistered {
    window_start_ms: u64,
    count: u32,
}

impl AutoRegistered {
    /// Whether one more may be made at `now_ms`; counts it.
    fn admit(&mut self, now_ms: u64) -> bool {
        if now_ms.saturating_sub(self.window_start_ms) >= HOUR_MS {
            self.window_start_ms = now_ms;
            self.count = 0;
        }
        if self.count >= AUTO_REGISTERED_PER_HOUR {
            return false;
        }
        self.count = self.count.saturating_add(1);
        true
    }
}

#[derive(Debug)]
struct Tables {
    failed: SourceLimiter,
    /// Attempts of names unknown from an address that is over its limit.
    trickle: SourceLimiter,
    created: SourceLimiter,
    auto_registered: AutoRegistered,
    pairs: BoundedTable<Pair, Failures>,
    known: BoundedTable<Pair, Known>,
    tried: BoundedTable<String, Tried>,
    running: Running,
}

/// The limits of the login, shared by its requests.
#[derive(Debug)]
pub(crate) struct Throttle {
    sources: Sources,
    running_per_source: u32,
    running_per_source_crowded: u32,
    crowded_from: u32,
    /// The start of the millisecond clock of the tables.
    started: Instant,
    tables: Mutex<Tables>,
}

impl Throttle {
    pub(crate) fn new(limits: &LoginLimits, now: Instant) -> Self {
        let per_source = |per_window, window_ms| {
            SourceLimiter::new(LimitSpec {
                per_window,
                window_ms,
                max_sources: TRACKED,
            })
        };
        Self {
            sources: limits.sources.clone(),
            running_per_source: limits.running_logins,
            running_per_source_crowded: limits.running_logins_crowded,
            crowded_from: limits.crowded_from,
            started: now,
            tables: Mutex::new(Tables {
                failed: per_source(limits.failed_logins, FAILED_WINDOW_MS),
                trickle: per_source(limits.failed_logins.div_ceil(10), MINUTE_MS),
                created: per_source(limits.new_accounts, HOUR_MS),
                auto_registered: AutoRegistered::default(),
                pairs: BoundedTable::new(TRACKED),
                known: BoundedTable::new(TRACKED),
                tried: BoundedTable::new(TRACKED_NAMES),
                running: Running::default(),
            }),
        }
    }

    /// Which addresses are counted: the account web panel's own limits count the same ones.
    pub(crate) fn sources(&self) -> &Sources {
        &self.sources
    }

    fn tables(&self) -> MutexGuard<'_, Tables> {
        self.tables.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn ms(&self, now: Instant) -> u64 {
        u64::try_from(now.saturating_duration_since(self.started).as_millis()).unwrap_or(u64::MAX)
    }

    /// Takes in a login of `name` from `peer`. It runs until the [`Attempt`] is dropped.
    pub(crate) fn begin(
        self: &Arc<Self>,
        name: &str,
        peer: IpAddr,
        now: Instant,
    ) -> Result<Attempt, Throttled> {
        let name = name.to_ascii_lowercase();
        let Some(source) = self.sources.key(peer) else {
            return Ok(Attempt {
                throttle: Arc::clone(self),
                name,
                source: None,
            });
        };
        let now_ms = self.ms(now);
        let pair = (name, source);
        let mut tables = self.tables();
        let tables = &mut *tables;
        if tables
            .pairs
            .get(&pair)
            .is_some_and(|f| f.holds_back(now_ms))
        {
            return Err(Throttled::NameWaits);
        }
        let running = &tables.running;
        let of_pair = running.pairs.get(&pair).copied().unwrap_or(0);
        let of_source = running.sources.get(&source).copied().unwrap_or(0);
        let share = if running.all >= self.crowded_from {
            self.running_per_source_crowded
        } else {
            self.running_per_source
        };
        if of_pair >= RUNNING_PER_NAME || of_source >= share {
            return Err(Throttled::AtOnce);
        }
        // K397 (3): a slowed name, but from an address it logged in from, runs one login at a time over every
        // address and has a few tries in a window.
        let of_name = running.names.get(&pair.0).copied().unwrap_or(0);
        let is_known = tables.known.get(&pair).is_some_and(|k| k.0 > now_ms);
        let is_slowed = tables
            .tried
            .get(&pair.0)
            .is_some_and(|tried| tried.is_slowed(now_ms));
        if is_slowed && !is_known {
            if of_name >= RUNNING_PER_SLOWED_NAME {
                return Err(Throttled::SlowedName);
            }
            let has_try = tables
                .tried
                .entry(pair.0.clone(), now_ms, Tried::default)
                .is_some_and(|tried| tried.admit_slowed_try(now_ms));
            if !has_try {
                return Err(Throttled::SlowedName);
            }
        }
        // Last, because it takes one of the few attempts.
        if tables.failed.check(source, now_ms) != Admit::Yes
            && tables.known.get(&pair).is_none_or(|k| k.0 <= now_ms)
            && tables.trickle.admit(source, now_ms) != Admit::Yes
        {
            return Err(Throttled::SourceWaits);
        }
        let running = &mut tables.running;
        running.all = running.all.saturating_add(1);
        running.sources.insert(source, of_source.saturating_add(1));
        running
            .names
            .insert(pair.0.clone(), of_name.saturating_add(1));
        running
            .pairs
            .insert(pair.clone(), of_pair.saturating_add(1));
        Ok(Attempt {
            throttle: Arc::clone(self),
            name: pair.0,
            source: Some(source),
        })
    }
}

/// One login that runs.
#[derive(Debug)]
pub(crate) struct Attempt {
    throttle: Arc<Throttle>,
    name: String,
    /// `None`: an address that is not limited.
    source: Option<SourceKey>,
}

impl Attempt {
    /// The name or the password was wrong.
    pub(crate) fn failed(&self, now: Instant) {
        let Some(source) = self.source else { return };
        let now_ms = self.throttle.ms(now);
        let mut tables = self.throttle.tables();
        let _ = tables.failed.admit(source, now_ms);
        let pair = (self.name.clone(), source);
        if let Some(failures) = tables.pairs.entry(pair, now_ms, Failures::default) {
            failures.add(now_ms);
        }
        if let Some(tried) = tables
            .tried
            .entry(self.name.clone(), now_ms, Tried::default)
        {
            if tried.ends_ms <= now_ms {
                tried.ends_ms = now_ms.saturating_add(FAILED_WINDOW_MS);
                tried.sources.clear();
            }
            if tried.sources.len() <= SOURCES_BEFORE_SLOWED && !tried.sources.contains(&source) {
                tried.sources.push(source);
            }
        }
    }

    /// The password was right: the failures of the name from here are forgotten, and it is known here.
    pub(crate) fn succeeded(&self, now: Instant) {
        let Some(source) = self.source else { return };
        let now_ms = self.throttle.ms(now);
        let until_ms = now_ms.saturating_add(KNOWN_MS);
        let mut tables = self.throttle.tables();
        let pair = (self.name.clone(), source);
        tables.pairs.remove(&pair);
        if let Some(known) = tables.known.entry(pair, now_ms, || Known(until_ms)) {
            known.0 = until_ms;
        }
    }

    /// Whether the address may make one more account; counts it.
    pub(crate) fn may_create(&self, now: Instant) -> bool {
        self.source.is_none_or(|source| {
            let now_ms = self.throttle.ms(now);
            self.throttle.tables().created.admit(source, now_ms) == Admit::Yes
        })
    }

    /// [`Self::may_create`] for an account made by its first login (auto-register): beyond
    /// [`AUTO_REGISTERED_PER_HOUR`] such accounts an hour over every address, trusted ones too, none is made
    /// (P9-610). Counts it.
    pub(crate) fn may_auto_register(&self, now: Instant) -> bool {
        let now_ms = self.throttle.ms(now);
        self.may_create(now) && self.throttle.tables().auto_registered.admit(now_ms)
    }

    /// Whether the answers for this name are slowed now.
    pub(crate) fn is_slowed(&self, now: Instant) -> bool {
        let now_ms = self.throttle.ms(now);
        self.throttle
            .tables()
            .tried
            .get(&self.name)
            .is_some_and(|tried| tried.is_slowed(now_ms))
    }
}

impl Drop for Attempt {
    fn drop(&mut self) {
        let Some(source) = self.source else { return };
        let running = &mut self.throttle.tables().running;
        running.all = running.all.saturating_sub(1);
        leave(&mut running.sources, source);
        leave(&mut running.names, self.name.clone());
        leave(&mut running.pairs, (std::mem::take(&mut self.name), source));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn throttle(limits: &LoginLimits) -> (Arc<Throttle>, Instant) {
        let start = Instant::now();
        (Arc::new(Throttle::new(limits, start)), start)
    }

    fn peer(n: u32) -> IpAddr {
        IpAddr::V4((0xCB00_7100 + n).into())
    }

    fn at(start: Instant, ms: u64) -> Instant {
        start + Duration::from_millis(ms)
    }

    /// One failed login of `name` from `peer`.
    fn fail(t: &Arc<Throttle>, name: &str, peer: IpAddr, now: Instant) -> Result<(), Throttled> {
        t.begin(name, peer, now).map(|attempt| attempt.failed(now))
    }

    #[test]
    fn failed_logins_of_one_name_wait_longer_each_time() {
        let (t, start) = throttle(&LoginLimits::default());
        let mut now_ms = 0;
        for _ in 0..FREE_FAILURES {
            fail(&t, "Ali", peer(1), at(start, now_ms)).unwrap();
        }
        for minutes in [1, 2, 4, 8, 15, 15] {
            // The name in any case; the wait starts with this failure.
            fail(&t, "aLI", peer(1), at(start, now_ms)).unwrap();
            let wait = minutes * MINUTE_MS;
            assert_eq!(
                fail(&t, "Ali", peer(1), at(start, now_ms + wait - 1)),
                Err(Throttled::NameWaits),
                "{minutes} minutes"
            );
            now_ms += wait;
        }
        // A success clears it: five free ones again.
        t.begin("Ali", peer(1), at(start, now_ms))
            .unwrap()
            .succeeded(at(start, now_ms));
        for _ in 0..=FREE_FAILURES {
            fail(&t, "Ali", peer(1), at(start, now_ms)).unwrap();
        }
        assert_eq!(
            fail(&t, "Ali", peer(1), at(start, now_ms)),
            Err(Throttled::NameWaits)
        );
    }

    #[test]
    fn another_source_can_still_log_in_to_the_same_name() {
        let (t, start) = throttle(&LoginLimits::default());
        for _ in 0..=FREE_FAILURES {
            fail(&t, "Ali", peer(1), start).unwrap();
        }
        assert_eq!(
            fail(&t, "Ali", peer(1), start),
            Err(Throttled::NameWaits),
            "vacuum guard"
        );
        assert!(t.begin("Ali", peer(2), start).is_ok());
        assert!(t.begin("Kaan", peer(1), start).is_ok(), "a neighbour");
    }

    /// An attacker behind a shared address uses up its failures: the players known there still get in,
    /// the others by a few attempts a minute, and after the window everybody.
    #[test]
    fn a_shared_address_over_its_failures_still_lets_its_players_in() {
        let limits = LoginLimits::for_players(20);
        let (t, start) = throttle(&limits);
        t.begin("Regular", peer(1), start).unwrap().succeeded(start);
        for n in 0..limits.failed_logins {
            fail(&t, &format!("guess{n}"), peer(1), start).unwrap();
        }
        for _ in 0..10 {
            assert!(t.begin("regular", peer(1), start).is_ok());
        }
        // 20 / 10 = two attempts of other names a minute.
        assert!(t.begin("New1", peer(1), start).is_ok());
        assert!(t.begin("New2", peer(1), start).is_ok());
        assert_eq!(
            t.begin("New3", peer(1), start).err(),
            Some(Throttled::SourceWaits)
        );
        assert!(t.begin("New3", peer(2), start).is_ok(), "another address");
        assert!(t.begin("New3", peer(1), at(start, MINUTE_MS)).is_ok());
        let over = at(start, FAILED_WINDOW_MS);
        for n in 0..limits.failed_logins {
            assert!(t.begin(&format!("late{n}"), peer(1), over).is_ok());
        }
    }

    #[test]
    fn a_name_tried_from_many_sources_is_slowed_and_never_locked() {
        let (t, start) = throttle(&LoginLimits::default());
        let sources = u32::try_from(SOURCES_BEFORE_SLOWED).unwrap();
        for n in 0..sources {
            // Twice from each address: addresses count, not failures.
            fail(&t, "Ali", peer(n), start).unwrap();
            fail(&t, "Ali", peer(n), start).unwrap();
        }
        let owner = t.begin("Ali", peer(900), start).unwrap();
        assert!(!owner.is_slowed(start), "20 addresses are not more than 20");
        fail(&t, "Ali", peer(sources), start).unwrap();
        assert!(owner.is_slowed(start));
        // Slowed, never locked: one login of it runs at a time over every address (K397 (3)).
        drop(owner);
        let next = t.begin("Ali", peer(901), start).expect("never locked");
        let other = t.begin("Kaan", peer(1), start).unwrap();
        assert!(!other.is_slowed(start));
        assert!(!next.is_slowed(at(start, FAILED_WINDOW_MS)));
    }

    #[test]
    fn few_addresses_cannot_take_every_running_login() {
        let limits = LoginLimits {
            running_logins: 4,
            running_logins_crowded: 2,
            crowded_from: 6,
            ..LoginLimits::default()
        };
        let (t, now) = throttle(&limits);
        let begin = |name: &str, n: u32| t.begin(name, peer(n), now);
        // One name twice, not three times.
        let first = begin("a", 1).unwrap();
        let _second = begin("a", 1).unwrap();
        assert_eq!(begin("A", 1).err(), Some(Throttled::AtOnce));
        // One address four times.
        let _held = [begin("b", 1).unwrap(), begin("c", 1).unwrap()];
        assert_eq!(begin("d", 1).err(), Some(Throttled::AtOnce));
        // With six running, two each.
        let _others = [begin("a", 2).unwrap(), begin("b", 2).unwrap()];
        assert_eq!(begin("c", 2).err(), Some(Throttled::AtOnce));
        assert!(begin("a", 3).is_ok());
        // An ended login leaves its place.
        drop(first);
        assert!(begin("c", 2).is_ok(), "five are running");
        assert_eq!(t.tables().running.all, 5);
    }

    #[test]
    fn nothing_is_left_of_ended_logins() {
        let (t, now) = throttle(&LoginLimits::default());
        let running = [
            t.begin("a", peer(1), now).unwrap(),
            t.begin("a", peer(1), now).unwrap(),
            t.begin("b", peer(2), now).unwrap(),
        ];
        assert_eq!(t.tables().running.pairs.len(), 2);
        drop(running);
        let tables = t.tables();
        assert_eq!(tables.running.all, 0);
        assert!(tables.running.pairs.is_empty() && tables.running.sources.is_empty());
        assert!(tables.running.names.is_empty());
    }

    /// Slows `name`: one more address than [`SOURCES_BEFORE_SLOWED`] fails for it.
    fn slowed(t: &Arc<Throttle>, name: &str, now: Instant) {
        for n in 1..=u32::try_from(SOURCES_BEFORE_SLOWED).unwrap() + 1 {
            fail(t, name, peer(n), now).unwrap();
        }
        assert!(t.begin(name, peer(200), now).unwrap().is_slowed(now));
    }

    /// K397 (3), P9-606: a slowed name runs one login at a time over every address; the owner from an address
    /// it logged in from is not held back.
    #[test]
    fn a_slowed_name_runs_one_login_at_a_time() {
        let (t, now) = throttle(&LoginLimits::default());
        let owner = peer(250);
        t.begin("Ali", owner, now).unwrap().succeeded(now);
        slowed(&t, "Ali", now);
        let first = t.begin("Ali", peer(300), now).unwrap();
        assert_eq!(
            t.begin("ali", peer(301), now).err(),
            Some(Throttled::SlowedName),
            "vacuum guard: a second one waits"
        );
        assert!(t.begin("Ali", owner, now).is_ok(), "the owner passes");
        drop(first);
        assert!(t.begin("Ali", peer(301), now).is_ok());
        assert_eq!(Throttled::SlowedName.refusal(), Refusal::LOGIN_WAIT);
    }

    /// K397 (3), P9-606: a slowed name has [`SLOWED_NAME_TRIES`] tries over every address in ten minutes; the
    /// owner keeps passing, and the next window gives them again.
    #[test]
    fn a_slowed_name_has_a_few_tries_in_a_window() {
        let (t, start) = throttle(&LoginLimits::default());
        let owner = peer(250);
        t.begin("Ali", owner, start).unwrap().succeeded(start);
        slowed(&t, "Ali", start);
        // `slowed` took one try to look.
        let mut tried = 1;
        for n in 400..500 {
            match t.begin("Ali", peer(n), start) {
                Ok(attempt) => {
                    tried += 1;
                    drop(attempt);
                }
                Err(refused) => {
                    assert_eq!(refused, Throttled::SlowedName);
                    break;
                }
            }
        }
        assert_eq!(
            tried, SLOWED_NAME_TRIES,
            "vacuum guard: the bucket, not the addresses"
        );
        assert!(t.begin("Ali", owner, start).is_ok(), "the owner passes");
        let later = at(start, 10 * MINUTE_MS);
        assert!(
            t.begin("Ali", peer(600), later).is_ok(),
            "ten minutes later"
        );
    }

    #[test]
    fn loopback_and_trusted_networks_are_not_limited() {
        let limits = LoginLimits {
            failed_logins: 1,
            new_accounts: 1,
            sources: Sources::exempting(&["203.0.113.0/24"]).unwrap(),
            ..LoginLimits::default()
        };
        let (t, now) = throttle(&limits);
        for exempt in ["127.0.0.1".parse().unwrap(), peer(1)] {
            for _ in 0..50 {
                fail(&t, "Ali", exempt, now).unwrap();
                assert!(t.begin("New", exempt, now).unwrap().may_create(now));
            }
        }
        let limited = "198.51.100.1".parse().unwrap();
        let attempt = t.begin("New", limited, now).unwrap();
        assert!(attempt.may_create(now));
        assert!(!attempt.may_create(now), "vacuum guard");
    }

    /// P9-610: auto-register makes at most [`AUTO_REGISTERED_PER_HOUR`] accounts an hour over every address,
    /// however many addresses ask; the next hour it makes them again.
    #[test]
    fn auto_register_has_one_cap_over_every_address() {
        let (t, start) = throttle(&LoginLimits::default());
        let mut made = 0;
        for n in 1..=AUTO_REGISTERED_PER_HOUR + 5 {
            if t.begin("New", peer(n), start)
                .unwrap()
                .may_auto_register(start)
            {
                made += 1;
            }
        }
        assert_eq!(
            made, AUTO_REGISTERED_PER_HOUR,
            "vacuum guard: the cap, not the addresses"
        );
        let later = at(start, HOUR_MS);
        let fresh = peer(AUTO_REGISTERED_PER_HOUR + 10);
        assert!(
            t.begin("New", fresh, later)
                .unwrap()
                .may_auto_register(later)
        );
    }
}

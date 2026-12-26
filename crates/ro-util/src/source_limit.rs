//! Limits per client address (Phase 8 Task 3): the one definition of what counts as one source
//! ([`SourceKey`]), the networks that are not limited ([`Sources`]), a table that never grows past its
//! size ([`BoundedTable`]) and a limiter by fixed windows over it ([`SourceLimiter`]).
//!
//! Many players can share one address (an internet cafe, a mobile carrier), so no limit here is meant
//! to be small: the values come from one assumption, the setting `limits.players_per_address`.

use std::collections::HashMap;
use std::hash::Hash;
use std::net::{IpAddr, Ipv6Addr};
use std::time::{Duration, Instant};

use ipnet::IpNet;

/// What a client's address counts as: an IPv4 address itself, an IPv6 address its /64 network (one
/// customer has at least that many addresses).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SourceKey(IpAddr);

impl SourceKey {
    /// The source of a connection from `peer`; `None` for loopback, which no limit counts.
    pub fn of(peer: IpAddr) -> Option<Self> {
        match peer.to_canonical() {
            address if address.is_loopback() => None,
            address @ IpAddr::V4(_) => Some(Self(address)),
            IpAddr::V6(address) => {
                let network = address.to_bits() & (u128::MAX << 64);
                Some(Self(IpAddr::V6(Ipv6Addr::from_bits(network))))
            }
        }
    }
}

/// A text that is no network.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("`{0}` is not a network (address/prefix length)")]
pub struct NotANetwork(pub String);

/// Which addresses are limited: every one but loopback and the networks of a load test
/// (`limits.trusted_test_sources`, refused in production).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sources {
    exempt: Vec<IpNet>,
    counts_loopback: bool,
}

impl Sources {
    /// Every address but loopback and those in `networks`.
    ///
    /// # Errors
    /// The first text that is no network.
    pub fn exempting<T: AsRef<str>>(networks: &[T]) -> Result<Self, NotANetwork> {
        let exempt = networks
            .iter()
            .map(|text| {
                let text = text.as_ref();
                text.parse().map_err(|_| NotANetwork(text.to_owned()))
            })
            .collect::<Result<_, _>>()?;
        Ok(Self {
            exempt,
            counts_loopback: false,
        })
    }

    /// Every address, loopback included, each address of it as a source of its own: what the tests of
    /// the limits run against. Not for production, where a proxy or a tool on the machine would count
    /// as one player's address.
    #[doc(hidden)]
    pub fn counting_loopback() -> Self {
        Self {
            exempt: Vec::new(),
            counts_loopback: true,
        }
    }

    /// The source a connection from `peer` counts for; `None` when it is not limited.
    pub fn key(&self, peer: IpAddr) -> Option<SourceKey> {
        let address = peer.to_canonical();
        if self.exempt.iter().any(|network| network.contains(&address)) {
            return None;
        }
        if self.counts_loopback && address.is_loopback() {
            return Some(SourceKey(address));
        }
        SourceKey::of(peer)
    }
}

/// From where something is allowed: from everywhere, or only from some networks. Unlike [`Sources`] it knows
/// no exception for loopback: a tunnel or a proxy on the machine would let everybody in.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct AllowedNetworks(Option<Vec<IpNet>>);

/// Names no address: whose they are is nobody's business in a log.
impl std::fmt::Debug for AllowedNetworks {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.0 {
            None => f.write_str("AllowedNetworks(everywhere)"),
            Some(networks) => write!(f, "AllowedNetworks({} networks)", networks.len()),
        }
    }
}

impl AllowedNetworks {
    /// Everywhere, also the default.
    pub const EVERYWHERE: Self = Self(None);

    /// Only from the networks in `list`, separated by commas: `address/prefix length`, or an address
    /// alone. An empty list allows nobody.
    ///
    /// # Errors
    /// The first text that is neither.
    pub fn only(list: &str) -> Result<Self, NotANetwork> {
        let texts = list.split(',').map(str::trim).filter(|t| !t.is_empty());
        let networks = texts
            .map(|text| {
                text.parse::<IpNet>()
                    .or_else(|_| text.parse::<IpAddr>().map(IpNet::from))
                    .map_err(|_| NotANetwork(text.to_owned()))
            })
            .collect::<Result<_, _>>()?;
        Ok(Self(Some(networks)))
    }

    /// Whether `peer` is inside.
    pub fn allows(&self, peer: IpAddr) -> bool {
        let address = peer.to_canonical();
        self.0
            .as_ref()
            .is_none_or(|networks| networks.iter().any(|n| n.contains(&address)))
    }

    /// Whether nobody is inside.
    pub fn is_nobody(&self) -> bool {
        self.0.as_ref().is_some_and(Vec::is_empty)
    }

    /// Whether every address of a family is inside.
    pub fn is_open(&self) -> bool {
        self.0
            .as_ref()
            .is_none_or(|networks| networks.iter().any(|n| n.prefix_len() == 0))
    }
}

/// An entry of a [`BoundedTable`].
pub trait Expiring {
    /// When the entry means nothing any more, in milliseconds of the caller's clock.
    fn ends_ms(&self) -> u64;
    /// Whether it holds somebody back at `now_ms`: such an entry is not dropped to make room, so
    /// nobody gets rid of a wait of their own by filling the table.
    fn holds_back(&self, now_ms: u64) -> bool;
}

/// The part of a full table that is freed at once, so that a flood of new keys does not search the
/// whole table for each.
const FREED_PART: usize = 16;

/// How long a table that could not free that part takes nothing new once it is full again.
const FULL_PAUSE_MS: u64 = 1_000;

/// A map of at most `max` entries. The keys come from clients, so it keeps the standard hasher
/// (R-SEC-4). When it is full, the entries that ended go first, then those that end first; an entry
/// that holds somebody back stays.
#[derive(Debug)]
pub struct BoundedTable<K, V> {
    entries: HashMap<K, V>,
    max: usize,
    full_until_ms: u64,
}

impl<K: Eq + Hash + Clone, V: Expiring> BoundedTable<K, V> {
    /// An empty table of at most `max` entries.
    pub fn new(max: usize) -> Self {
        Self {
            entries: HashMap::new(),
            max,
            full_until_ms: 0,
        }
    }

    /// The entry of `key`, whether it ended or not.
    pub fn get(&self, key: &K) -> Option<&V> {
        self.entries.get(key)
    }

    /// Forgets `key`.
    pub fn remove(&mut self, key: &K) -> Option<V> {
        self.entries.remove(key)
    }

    /// The entries held, ended ones included.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the table holds nothing.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The entry of `key`, made by `new` when there is none; `None` when the table is full of entries
    /// that hold somebody back.
    pub fn entry(&mut self, key: K, now_ms: u64, new: impl FnOnce() -> V) -> Option<&mut V> {
        if !self.entries.contains_key(&key) && !self.make_room(now_ms) {
            return None;
        }
        Some(self.entries.entry(key).or_insert_with(new))
    }

    /// Whether one more entry fits, after dropping what may go.
    fn make_room(&mut self, now_ms: u64) -> bool {
        if self.entries.len() < self.max {
            return true;
        }
        if now_ms < self.full_until_ms {
            return false;
        }
        self.entries.retain(|_, entry| entry.ends_ms() > now_ms);
        let goal = self.max.saturating_sub((self.max / FREED_PART).max(1));
        let surplus = self.entries.len().saturating_sub(goal);
        if surplus > 0 {
            let mut idle: Vec<(u64, K)> = self
                .entries
                .iter()
                .filter(|(_, entry)| !entry.holds_back(now_ms))
                .map(|(key, entry)| (entry.ends_ms(), key.clone()))
                .collect();
            idle.sort_unstable_by_key(|(ends_ms, _)| *ends_ms);
            for (_, key) in idle.into_iter().take(surplus) {
                self.entries.remove(&key);
            }
        }
        if self.entries.len() > goal {
            self.full_until_ms = now_ms.saturating_add(FULL_PAUSE_MS);
        }
        self.entries.len() < self.max
    }
}

/// How much a source may do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LimitSpec {
    /// Times within one window.
    pub per_window: u32,
    /// The length of a window, which starts with a source's first time.
    pub window_ms: u64,
    /// Sources remembered at once.
    pub max_sources: usize,
}

/// The answer of a [`SourceLimiter`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Admit {
    /// Within the limit.
    Yes,
    /// Over the limit.
    No {
        /// Until the source's window ends.
        retry_after_ms: u64,
    },
}

#[derive(Debug)]
struct Window {
    ends_ms: u64,
    count: u32,
    is_full: bool,
}

impl Expiring for Window {
    fn ends_ms(&self) -> u64 {
        self.ends_ms
    }

    fn holds_back(&self, now_ms: u64) -> bool {
        self.is_full && self.ends_ms > now_ms
    }
}

/// Counts what each source does within a window. A source the full table has no room for is admitted
/// and not recorded.
#[derive(Debug)]
pub struct SourceLimiter {
    spec: LimitSpec,
    windows: BoundedTable<SourceKey, Window>,
}

impl SourceLimiter {
    /// A limiter that has seen nobody.
    pub fn new(spec: LimitSpec) -> Self {
        Self {
            spec,
            windows: BoundedTable::new(spec.max_sources),
        }
    }

    /// Whether `key` is within its limit now; counts nothing.
    pub fn check(&self, key: SourceKey, now_ms: u64) -> Admit {
        match self.windows.get(&key) {
            Some(window) if window.holds_back(now_ms) => Admit::No {
                retry_after_ms: window.ends_ms.saturating_sub(now_ms),
            },
            _ => Admit::Yes,
        }
    }

    /// Counts one time of `key` when it is within its limit.
    pub fn admit(&mut self, key: SourceKey, now_ms: u64) -> Admit {
        let spec = self.spec;
        let fresh = || Window {
            ends_ms: now_ms.saturating_add(spec.window_ms),
            count: 0,
            is_full: spec.per_window == 0,
        };
        let Some(window) = self.windows.entry(key, now_ms, fresh) else {
            return Admit::Yes;
        };
        if window.ends_ms <= now_ms {
            *window = fresh();
        }
        if window.is_full {
            return Admit::No {
                retry_after_ms: window.ends_ms.saturating_sub(now_ms),
            };
        }
        window.count = window.count.saturating_add(1);
        window.is_full = window.count >= spec.per_window;
        Admit::Yes
    }

    /// The sources remembered.
    pub fn sources(&self) -> usize {
        self.windows.len()
    }
}

/// Sources a [`SourceRate`] remembers; about 4 MB when full (estimated).
const RATE_SOURCES: usize = 65_536;

/// How often each address may do something within a window: a [`SourceLimiter`] with the addresses it
/// does not count.
#[derive(Debug)]
pub struct SourceRate {
    sources: Sources,
    limiter: SourceLimiter,
    started: Instant,
}

impl SourceRate {
    /// At most `per_window` times within `window`, counted from `now`.
    pub fn new(per_window: u32, window: Duration, sources: Sources, now: Instant) -> Self {
        Self {
            sources,
            limiter: SourceLimiter::new(LimitSpec {
                per_window,
                window_ms: u64::try_from(window.as_millis()).unwrap_or(u64::MAX),
                max_sources: RATE_SOURCES,
            }),
            started: now,
        }
    }

    fn millis(&self, now: Instant) -> u64 {
        let elapsed = now.saturating_duration_since(self.started).as_millis();
        u64::try_from(elapsed).unwrap_or(u64::MAX)
    }

    /// Whether `peer` is within its limit now; counts nothing.
    pub fn is_within(&self, peer: IpAddr, now: Instant) -> bool {
        self.sources
            .key(peer)
            .is_none_or(|source| self.limiter.check(source, self.millis(now)) == Admit::Yes)
    }

    /// Counts one time of `peer`; `false` when it is over its limit.
    pub fn admit(&mut self, peer: IpAddr, now: Instant) -> bool {
        let now_ms = self.millis(now);
        self.sources
            .key(peer)
            .is_none_or(|source| self.limiter.admit(source, now_ms) == Admit::Yes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    fn key(n: u32) -> SourceKey {
        SourceKey::of(IpAddr::V4((0xCB00_7100 + n).into())).unwrap()
    }

    #[test]
    fn only_the_listed_networks_are_allowed() {
        let some = AllowedNetworks::only("203.0.113.0/28, 198.51.100.7,2001:db8:1::/48").unwrap();
        for inside in [
            "203.0.113.15",
            "198.51.100.7",
            "::ffff:198.51.100.7",
            "2001:db8:1:2::3",
        ] {
            assert!(some.allows(ip(inside)), "{inside}");
        }
        for outside in [
            "203.0.113.16",
            "198.51.100.8",
            "2001:db8:2::1",
            "127.0.0.1",
            "::1",
        ] {
            assert!(!some.allows(ip(outside)), "{outside}");
        }
        assert!(!some.is_open() && !some.is_nobody());
        let nobody = AllowedNetworks::only(" ").unwrap();
        assert!(nobody.is_nobody() && !nobody.allows(ip("127.0.0.1")));
        assert!(AllowedNetworks::EVERYWHERE.allows(ip("192.0.2.1")));
        assert!(AllowedNetworks::only("0.0.0.0/0").unwrap().is_open());
        assert_eq!(
            AllowedNetworks::only("198.51.100.7,home"),
            Err(NotANetwork("home".to_owned()))
        );
        assert!(!format!("{some:?}").contains("198"), "{some:?}");
    }

    #[test]
    fn loopback_is_not_counted_and_an_ipv6_network_is_one_source() {
        for loopback in ["127.0.0.1", "127.8.9.1", "::1", "::ffff:127.0.0.1"] {
            assert_eq!(SourceKey::of(ip(loopback)), None, "{loopback}");
        }
        let of = |text: &str| SourceKey::of(ip(text)).unwrap();
        assert_eq!(of("::ffff:203.0.113.7"), of("203.0.113.7"));
        assert_ne!(of("203.0.113.7"), of("203.0.113.8"));
        assert_eq!(of("2001:db8:0:1:2:3:4:5"), of("2001:db8:0:1::9"));
        assert_ne!(of("2001:db8:0:1::9"), of("2001:db8:0:2::9"));
    }

    #[test]
    fn a_trusted_network_is_not_limited() {
        let sources = Sources::exempting(&["203.0.113.0/28", "2001:db8::/48"]).unwrap();
        for exempt in ["203.0.113.7", "::ffff:203.0.113.7", "2001:db8::1", "::1"] {
            assert_eq!(sources.key(ip(exempt)), None, "{exempt}");
        }
        let limited = ip("203.0.113.16");
        assert_eq!(sources.key(limited), SourceKey::of(limited));
        assert_eq!(Sources::default().key(ip("203.0.113.7")), Some(key(7)));
        assert_eq!(
            Sources::exempting(&["203.0.113.0"]),
            Err(NotANetwork("203.0.113.0".to_owned()))
        );
    }

    #[test]
    fn a_source_over_its_limit_waits_until_its_window_ends() {
        let mut limiter = SourceLimiter::new(LimitSpec {
            per_window: 2,
            window_ms: 1_000,
            max_sources: 8,
        });
        assert_eq!(limiter.admit(key(1), 100), Admit::Yes);
        assert_eq!(limiter.check(key(1), 100), Admit::Yes);
        assert_eq!(limiter.admit(key(1), 200), Admit::Yes);
        let no = |retry_after_ms| Admit::No { retry_after_ms };
        assert_eq!(limiter.check(key(1), 200), no(900));
        assert_eq!(limiter.admit(key(1), 1_099), no(1));
        assert_eq!(limiter.admit(key(2), 1_099), Admit::Yes, "another source");
        assert_eq!(limiter.check(key(1), 1_100), Admit::Yes);
        assert_eq!(limiter.admit(key(1), 1_100), Admit::Yes);
        assert_eq!(limiter.admit(key(1), 1_100), Admit::Yes);
        assert_eq!(limiter.admit(key(1), 1_100), no(1_000), "a new window");
    }

    #[test]
    fn a_rate_counts_each_address_from_its_start() {
        let start = Instant::now();
        let mut rate = SourceRate::new(2, Duration::from_secs(1), Sources::default(), start);
        let peer = ip("203.0.113.7");
        assert!(rate.admit(peer, start) && rate.is_within(peer, start));
        assert!(rate.admit(peer, start));
        assert!(!rate.is_within(peer, start) && !rate.admit(peer, start));
        assert!(rate.admit(ip("203.0.113.8"), start));
        assert!(rate.is_within(peer, start + Duration::from_secs(1)));
        for _ in 0..9 {
            assert!(rate.admit(ip("127.0.0.1"), start), "loopback");
        }
    }

    #[test]
    fn the_source_table_never_grows_past_its_limit() {
        const MAX: usize = 32;
        let mut limiter = SourceLimiter::new(LimitSpec {
            per_window: 2,
            window_ms: 1_000_000,
            max_sources: MAX,
        });
        for n in 0..1_000 {
            assert_eq!(limiter.admit(key(n), u64::from(n)), Admit::Yes);
            assert!(limiter.sources() <= MAX, "{}", limiter.sources());
        }
        assert!(limiter.sources() > MAX / 2, "vacuum guard: it remembers");
        // The oldest went first: the last one's first time is still counted.
        assert_eq!(limiter.admit(key(999), 1_000), Admit::Yes);
        assert!(matches!(limiter.admit(key(999), 1_000), Admit::No { .. }));
    }

    /// A source that waits cannot push its own wait out with many addresses, and a table full of
    /// waits admits the others without recording them.
    #[test]
    fn a_waiting_source_is_not_pushed_out() {
        const MAX: u32 = 32;
        let mut limiter = SourceLimiter::new(LimitSpec {
            per_window: 1,
            window_ms: 10_000,
            max_sources: 32,
        });
        // One admitted time fills a window of one: every entry waits.
        for n in 0..MAX {
            assert_eq!(limiter.admit(key(n), 0), Admit::Yes);
        }
        for n in MAX..200 {
            assert_eq!(limiter.admit(key(n), 1), Admit::Yes);
            assert_eq!(limiter.admit(key(n), 1), Admit::Yes, "not recorded");
        }
        for n in 0..MAX {
            assert!(matches!(limiter.admit(key(n), 2), Admit::No { .. }), "{n}");
        }
        // Their waits end, and there is room again.
        assert_eq!(limiter.admit(key(500), 10_001), Admit::Yes);
        assert!(matches!(limiter.admit(key(500), 10_001), Admit::No { .. }));
        assert_eq!(limiter.sources(), 1);
    }
}

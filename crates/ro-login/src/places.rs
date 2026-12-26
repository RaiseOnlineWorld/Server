//! The places of the login listeners' connections: the login's of each listener, the web shop's of all
//! listeners together (area review C-1), a cap of both for each client address, counted apart
//! (G-P4-99), and a few places for connections that are only told that there is none (G-P4-98).
//!
//! **A few addresses cannot fill the login.** Once three quarters of a listener's login places are
//! taken, an address that already holds its smaller share (`login_per_source_crowded`) gets no more, so
//! the last quarter stays open for everybody else.
//!
//! The account web panel's listener has a set of its own ([`Slots::for_panel`]): browsers there take no
//! place of the login or the shop.
//!
//! Lock order: a connection's `held`, then the table of an address.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::net::IpAddr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use ro_util::source_limit::{SourceKey, Sources};
use ro_util::source_places::{LogGate, SOURCE_REFUSED_TOTAL};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::config::{
    ConnectionLimits, LoginLimits, REFUSAL_CONNECTIONS_PER_SOURCE, REFUSED_LOG_INTERVAL,
};

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Counts a refusal by the limit `limit`.
pub(crate) fn count_refused(limit: &'static str) {
    metrics::counter!(SOURCE_REFUSED_TOTAL, "limit" => limit).increment(1);
}

/// The places of one listener's connections.
#[derive(Clone)]
pub(crate) struct Slots {
    limits: ConnectionLimits,
    /// The limits' names in the metric: of one address, and of all.
    names: (&'static str, &'static str),
    sources: Arc<Sources>,
    login: Arc<Semaphore>,
    login_sources: Arc<OpenPerSource>,
    login_log: Arc<Mutex<LogGate>>,
    shop: Arc<ShopPlaces>,
    refusals: Arc<Semaphore>,
    refusal_sources: Arc<OpenPerSource>,
}

/// Why a connection gets no place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NoPlace {
    /// The limit: the metric label.
    pub(crate) limit: &'static str,
    /// The refusals since the last log line when a new one is due; `None`: not worth a line.
    pub(crate) log: Option<u64>,
}

impl NoPlace {
    fn new(limit: &'static str, log: Option<u64>) -> Self {
        count_refused(limit);
        Self { limit, log }
    }
}

impl Slots {
    /// The places of the first listener.
    pub(crate) fn new(limits: &LoginLimits) -> Self {
        let connections = limits.connections;
        Self {
            limits: connections,
            names: ("login_connections", "login_places"),
            sources: Arc::new(limits.sources.clone()),
            login: Arc::new(Semaphore::new(connections.login)),
            login_sources: Arc::default(),
            login_log: Arc::default(),
            shop: Arc::new(ShopPlaces {
                places: Arc::new(Semaphore::new(connections.shop)),
                sources: Arc::default(),
                per_source: connections.shop_per_source,
                log: Mutex::default(),
            }),
            refusals: Arc::new(Semaphore::new(connections.refusals)),
            refusal_sources: Arc::default(),
        }
    }

    /// The places of the account web panel's listener, shared with nobody.
    pub(crate) fn for_panel(limits: &LoginLimits) -> Self {
        Self {
            names: ("panel_connections", "panel_places"),
            ..Self::new(limits)
        }
    }

    /// The places of another listener: its own for the login, the shop's and the addresses' shared.
    pub(crate) fn another_listener(&self) -> Self {
        Self {
            login: Arc::new(Semaphore::new(self.limits.login)),
            login_log: Arc::default(),
            ..self.clone()
        }
    }

    /// A place among the login's for a new connection from `peer`.
    pub(crate) fn connection(
        &self,
        peer: IpAddr,
        now: Instant,
    ) -> Result<Arc<ConnectionSlot>, NoPlace> {
        let source = self.sources.key(peer);
        let is_crowded = self.login.available_permits() <= self.limits.login / 4;
        let per_source = if is_crowded {
            self.limits.login_per_source_crowded
        } else {
            self.limits.login_per_source
        };
        let of_source = self
            .login_sources
            .enter(source, per_source, now)
            .map_err(|log| NoPlace::new(self.names.0, log))?;
        let permit = Arc::clone(&self.login).try_acquire_owned().map_err(|_| {
            NoPlace::new(
                self.names.1,
                locked(&self.login_log).due(now, REFUSED_LOG_INTERVAL),
            )
        })?;
        Ok(Arc::new(ConnectionSlot {
            held: Mutex::new(HeldPlace {
                _permit: permit,
                _of_source: of_source,
                of_shop: false,
            }),
            source,
            shop: Arc::clone(&self.shop),
        }))
    }

    /// A place for a connection from `peer` that got none, to be told so; `None` when these are taken
    /// too.
    pub(crate) fn refusal(&self, peer: IpAddr, now: Instant) -> Option<RefusalPlace> {
        let of_source = self
            .refusal_sources
            .enter(self.sources.key(peer), REFUSAL_CONNECTIONS_PER_SOURCE, now)
            .ok()?;
        let permit = Arc::clone(&self.refusals).try_acquire_owned().ok()?;
        Some(RefusalPlace {
            _permit: permit,
            _of_source: of_source,
        })
    }
}

/// The place of a connection that is only refused, until it ends.
pub(crate) struct RefusalPlace {
    _permit: OwnedSemaphorePermit,
    _of_source: Option<SourcePlace>,
}

/// The web shop's places, of all listeners.
struct ShopPlaces {
    places: Arc<Semaphore>,
    sources: Arc<OpenPerSource>,
    per_source: usize,
    log: Mutex<LogGate>,
}

/// The place one connection holds until it ends. Its requests carry it as an extension.
pub(crate) struct ConnectionSlot {
    held: Mutex<HeldPlace>,
    /// `None`: an address that is not counted.
    source: Option<SourceKey>,
    shop: Arc<ShopPlaces>,
}

/// Freed when the connection ends or moves.
struct HeldPlace {
    _permit: OwnedSemaphorePermit,
    _of_source: Option<SourcePlace>,
    of_shop: bool,
}

impl ConnectionSlot {
    /// Moves the connection from the login's places to the web shop's, where it stays. Without a free
    /// one it keeps the login's.
    pub(crate) fn move_to_shop(&self, now: Instant) -> Result<(), NoPlace> {
        let mut held = locked(&self.held);
        if held.of_shop {
            return Ok(());
        }
        let shop = &self.shop;
        let of_source = shop
            .sources
            .enter(self.source, shop.per_source, now)
            .map_err(|log| NoPlace::new("shop_connections", log))?;
        let permit = Arc::clone(&shop.places).try_acquire_owned().map_err(|_| {
            NoPlace::new(
                "shop_places",
                locked(&shop.log).due(now, REFUSED_LOG_INTERVAL),
            )
        })?;
        *held = HeldPlace {
            _permit: permit,
            _of_source: of_source,
            of_shop: true,
        };
        Ok(())
    }
}

/// The open connections of each client address; an address without any has no entry, so the places
/// bound the table. The key comes from the client, so the table keeps the standard hasher (R-SEC-4).
#[derive(Default)]
struct OpenPerSource {
    open: Mutex<HashMap<SourceKey, OpenConnections>>,
}

#[derive(Default)]
struct OpenConnections {
    count: usize,
    log: LogGate,
}

/// One connection of an address; dropped with it.
struct SourcePlace {
    table: Arc<OpenPerSource>,
    source: SourceKey,
}

impl OpenPerSource {
    /// Counts a connection of `source`, which may hold `limit`; `None` is not counted. The error is
    /// [`NoPlace::log`].
    fn enter(
        self: &Arc<Self>,
        source: Option<SourceKey>,
        limit: usize,
        now: Instant,
    ) -> Result<Option<SourcePlace>, Option<u64>> {
        let Some(source) = source else {
            return Ok(None);
        };
        let mut open = locked(&self.open);
        let connections = match open.entry(source) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(_) if limit == 0 => return Err(None),
            Entry::Vacant(entry) => entry.insert(OpenConnections::default()),
        };
        if connections.count >= limit {
            return Err(connections.log.due(now, REFUSED_LOG_INTERVAL));
        }
        connections.count = connections.count.saturating_add(1);
        Ok(Some(SourcePlace {
            table: Arc::clone(self),
            source,
        }))
    }
}

impl Drop for SourcePlace {
    fn drop(&mut self) {
        if let Entry::Occupied(mut entry) = locked(&self.table.open).entry(self.source) {
            let left = entry.get().count.saturating_sub(1);
            if left == 0 {
                entry.remove();
            } else {
                entry.get_mut().count = left;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// `login` and `shop` places with `per_source` of each for one address.
    fn slots(login: usize, shop: usize, per_source: usize) -> Slots {
        Slots::new(&LoginLimits {
            connections: ConnectionLimits {
                login,
                shop,
                refusals: 2,
                login_per_source: per_source,
                login_per_source_crowded: per_source,
                shop_per_source: per_source,
            },
            ..LoginLimits::default()
        })
    }

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    fn peer(n: u32) -> IpAddr {
        IpAddr::V4((0xCB00_7100 + n).into())
    }

    /// C-1: a connection of the shop gives the login's place back; without a free place of the shop it
    /// keeps the login's and is told so.
    #[test]
    fn a_shop_connection_leaves_the_logins_places() {
        let slots = slots(2, 1, 9);
        let (peer, now) = (ip("127.0.0.1"), Instant::now());
        let (first, second) = (
            slots.connection(peer, now).unwrap(),
            slots.connection(peer, now).unwrap(),
        );
        assert_eq!(
            slots.connection(peer, now).err().map(|no| no.limit),
            Some("login_places")
        );
        assert!(first.move_to_shop(now).is_ok());
        assert!(
            first.move_to_shop(now).is_ok(),
            "it stays there for its next request"
        );
        assert_eq!(slots.login.available_permits(), 1);
        assert_eq!(slots.shop.places.available_permits(), 0);
        assert_eq!(
            second.move_to_shop(now).err().map(|no| no.limit),
            Some("shop_places")
        );
        assert_eq!(slots.login.available_permits(), 1);
        drop(first);
        assert!(second.move_to_shop(now).is_ok());
        drop(second);
        assert_eq!(slots.login.available_permits(), 2);
        assert_eq!(slots.shop.places.available_permits(), 1);
    }

    /// G-P4-99: what an address holds at the shop does not count for its logins, on all listeners.
    #[test]
    fn shop_visitors_leave_the_logins_of_their_address() {
        let first = slots(9, 9, 2);
        let second = first.another_listener();
        let now = Instant::now();
        let visitors: Vec<_> = (0..2)
            .map(|_| {
                let slot = first.connection(peer(7), now).unwrap();
                slot.move_to_shop(now).unwrap();
                slot
            })
            .collect();
        let one = first.connection(peer(7), now).unwrap();
        let two = second.connection(peer(7), now).unwrap();
        assert_eq!(
            two.move_to_shop(now).err().map(|no| no.limit),
            Some("shop_connections")
        );
        for listener in [&first, &second] {
            let no = listener.connection(peer(7), now).err().unwrap();
            assert_eq!(no.limit, "login_connections");
        }
        assert_eq!(
            first.login.available_permits(),
            8,
            "a refused connection takes no place"
        );
        assert!(first.connection(peer(8), now).is_ok(), "another address");
        drop((visitors, one, two));
        assert!(locked(&first.login_sources.open).is_empty());
        assert!(locked(&first.shop.sources.open).is_empty());
    }

    /// With the committed limits: addresses that take all they can leave places for an internet cafe
    /// of forty players and for single players.
    #[test]
    fn few_addresses_cannot_fill_the_login() {
        const ATTACKERS: u32 = 10;
        const CAFE: u32 = 40;
        let limits = LoginLimits::default();
        let slots = Slots::new(&limits);
        let now = Instant::now();
        let mut held = Vec::new();
        for attacker in 0..ATTACKERS {
            while let Ok(slot) = slots.connection(peer(attacker), now) {
                held.push(slot);
            }
        }
        // Vacuum guard: they took three quarters and were stopped there.
        assert!(held.len() >= limits.connections.login * 3 / 4);
        let cafe: Vec<_> = (0..CAFE)
            .map(|_| slots.connection(peer(500), now).unwrap())
            .collect();
        for player in 600..700 {
            assert!(slots.connection(peer(player), now).is_ok());
        }
        assert_eq!(cafe.len(), 40);
    }

    /// Phase 8 Task 12: browsers that fill the panel take no place of the login, and the login none of
    /// theirs, though both come from one address.
    #[test]
    fn panel_visitors_take_no_login_place() {
        let limits = LoginLimits::default();
        let (login, panel) = (
            Slots::new(&limits),
            Slots::for_panel(&limits.for_panel(1024)),
        );
        let now = Instant::now();
        let mut browsers = Vec::new();
        let refused = loop {
            match panel.connection(peer(7), now) {
                Ok(slot) => browsers.push(slot),
                Err(no) => break no.limit,
            }
        };
        assert_eq!((browsers.len(), refused), (200, "panel_connections"));
        assert_eq!(
            login.login.available_permits(),
            limits.connections.login,
            "no place of the login is taken"
        );
        for _ in 0..limits.connections.login_per_source {
            browsers.push(login.connection(peer(7), now).unwrap());
        }
        assert!(panel.connection(peer(8), now).is_ok());
    }

    /// The first refusal is logged, then one a minute with the number held back.
    #[test]
    fn the_refusals_of_an_address_are_logged_once_a_minute() {
        let slots = slots(9, 9, 1);
        let start = Instant::now();
        let _held = slots.connection(peer(7), start).unwrap();
        let log = |ms: u64| {
            let now = start + Duration::from_millis(ms);
            slots.connection(peer(7), now).err().unwrap().log
        };
        assert_eq!(log(0), Some(0));
        assert_eq!(log(1), None);
        assert_eq!(log(59_999), None);
        assert_eq!(log(60_000), Some(2));
        assert_eq!(log(60_001), None);
    }

    #[test]
    fn a_few_connections_are_refused_with_an_answer() {
        let slots = slots(1, 1, 1);
        let now = Instant::now();
        let first = slots.refusal(peer(1), now).unwrap();
        let _second = slots.refusal(peer(2), now).unwrap();
        assert!(slots.refusal(peer(3), now).is_none(), "two places");
        drop(first);
        assert!(slots.refusal(peer(3), now).is_some());
    }

    #[test]
    fn a_connection_the_login_has_no_place_for_does_not_count_for_its_address() {
        let slots = slots(1, 1, 5);
        let now = Instant::now();
        let held = slots.connection(peer(7), now).unwrap();
        assert!(slots.connection(peer(8), now).is_err());
        assert_eq!(locked(&slots.login_sources.open).len(), 1);
        drop(held);
    }
}

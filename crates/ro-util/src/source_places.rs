//! Places for connections, with a share per client address (Phase 8 Task 4): one address cannot take
//! all of them ([`SourcePlaces`]). Used by the zone TCP listener, the UDP links in their login and the
//! side-service listeners.
//!
//! Once three quarters of the places are taken, an address that already holds its smaller share gets no
//! more: the last quarter stays open for everybody else.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::source_limit::{SourceKey, Sources};

/// Counter of the connections and requests a limit per address refused, by the limit's name
/// (label `limit`).
pub const SOURCE_REFUSED_TOTAL: &str = "ro_source_refused_total";

/// How often the log repeats a line that somebody outside can cause at will: a refused connection, a
/// refused request, a violation. One value for every crate; guessed
/// (`docs/phase-8/guessed-values.md`).
pub const REPEATED_LINE_INTERVAL: Duration = Duration::from_secs(60);

/// Lets one line of a repeated message into the log per interval, with the number held back.
#[derive(Debug, Default)]
pub struct LogGate {
    last: Option<Instant>,
    held_back: u64,
}

impl LogGate {
    /// The messages held back since the last line when a new line is due; else holds this one back.
    pub fn due(&mut self, now: Instant, interval: Duration) -> Option<u64> {
        if self
            .last
            .is_some_and(|last| now.saturating_duration_since(last) < interval)
        {
            self.held_back = self.held_back.saturating_add(1);
            return None;
        }
        self.last = Some(now);
        Some(std::mem::take(&mut self.held_back))
    }
}

/// A [`LogGate`] for each reason of a refusal that somebody can repeat at will. The reasons are our own
/// texts, so no client makes the table grow.
#[derive(Debug)]
pub struct RepeatedLines {
    interval: Duration,
    gates: Mutex<HashMap<&'static str, LogGate>>,
}

impl RepeatedLines {
    /// One line for each reason in `interval`.
    pub fn new(interval: Duration) -> Self {
        Self {
            interval,
            gates: Mutex::default(),
        }
    }

    /// The refusals for `reason` held back since its last line when one is due at `now`; `None` holds
    /// this one back.
    pub fn due(&self, reason: &'static str, now: Instant) -> Option<u64> {
        let mut gates = self.gates.lock().unwrap_or_else(PoisonError::into_inner);
        gates.entry(reason).or_default().due(now, self.interval)
    }
}

/// How many places there are, and how many one address may hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlaceLimits {
    /// All places.
    pub total: usize,
    /// Of one address.
    pub per_source: usize,
    /// Of one address while three quarters of the places are taken.
    pub per_source_crowded: usize,
}

impl PlaceLimits {
    /// `total` places with the shares given, cut so that one address never holds more than a quarter.
    pub fn shared(total: usize, per_source: usize, per_source_crowded: usize) -> Self {
        let per_source = per_source.clamp(1, (total / 4).max(1));
        Self {
            total,
            per_source,
            per_source_crowded: per_source_crowded.clamp(1, per_source),
        }
    }
}

/// Why there is no place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoPlaceReason {
    /// The address holds its share.
    Source,
    /// Every place is taken.
    Full,
}

/// A refused connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoPlace {
    /// Why.
    pub reason: NoPlaceReason,
    /// The refusals held back since the last log line when a new line is due; `None`: no line.
    pub log: Option<u64>,
}

/// The places of one listener. The table holds only addresses with an open connection, so the places
/// bound it.
#[derive(Debug)]
pub struct SourcePlaces {
    limits: PlaceLimits,
    sources: Sources,
    log_interval: Duration,
    table: Mutex<Table>,
}

#[derive(Debug, Default)]
struct Table {
    open: usize,
    full_log: LogGate,
    by_source: HashMap<SourceKey, Held>,
}

#[derive(Debug, Default)]
struct Held {
    open: usize,
    log: LogGate,
}

impl SourcePlaces {
    /// Free places. A refusal of one address, and of a full listener, is worth a log line once per
    /// `log_interval`.
    pub fn new(limits: PlaceLimits, sources: Sources, log_interval: Duration) -> Arc<Self> {
        Arc::new(Self {
            limits,
            sources,
            log_interval,
            table: Mutex::default(),
        })
    }

    fn table(&self) -> MutexGuard<'_, Table> {
        self.table.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The places taken.
    pub fn open(&self) -> usize {
        self.table().open
    }

    /// A place for a connection from `peer`, held until the [`Place`] is dropped.
    ///
    /// # Errors
    /// [`NoPlace`] when the address holds its share or every place is taken.
    pub fn enter(self: &Arc<Self>, peer: IpAddr, now: Instant) -> Result<Place, NoPlace> {
        let source = self.sources.key(peer);
        let mut table = self.table();
        let table = &mut *table;
        let free = self.limits.total.saturating_sub(table.open);
        if free == 0 {
            return Err(NoPlace {
                reason: NoPlaceReason::Full,
                log: table.full_log.due(now, self.log_interval),
            });
        }
        if let Some(source) = source {
            let share = if free <= self.limits.total / 4 {
                self.limits.per_source_crowded
            } else {
                self.limits.per_source
            };
            let held = table.by_source.entry(source).or_default();
            // A share is at least 1, so an address without a connection is never refused here and
            // leaves no empty entry behind.
            if held.open >= share.max(1) {
                return Err(NoPlace {
                    reason: NoPlaceReason::Source,
                    log: held.log.due(now, self.log_interval),
                });
            }
            held.open = held.open.saturating_add(1);
        }
        table.open = table.open.saturating_add(1);
        Ok(Place {
            places: Arc::clone(self),
            source,
        })
    }
}

/// One taken place; free again when dropped.
#[derive(Debug)]
pub struct Place {
    places: Arc<SourcePlaces>,
    /// `None`: an address that is not limited.
    source: Option<SourceKey>,
}

impl Drop for Place {
    fn drop(&mut self) {
        let mut table = self.places.table();
        table.open = table.open.saturating_sub(1);
        let Some(source) = self.source else {
            return;
        };
        let is_last = match table.by_source.get_mut(&source) {
            Some(held) => {
                held.open = held.open.saturating_sub(1);
                held.open == 0
            }
            None => false,
        };
        if is_last {
            table.by_source.remove(&source);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INTERVAL: Duration = Duration::from_secs(60);

    fn peer(n: u32) -> IpAddr {
        IpAddr::V4((0xCB00_7100 + n).into())
    }

    fn places(limits: PlaceLimits) -> Arc<SourcePlaces> {
        SourcePlaces::new(limits, Sources::default(), INTERVAL)
    }

    fn reason(result: Result<Place, NoPlace>) -> Option<NoPlaceReason> {
        result.err().map(|no| no.reason)
    }

    #[test]
    fn a_reason_is_written_once_an_interval_with_its_repeats() {
        let lines = RepeatedLines::new(INTERVAL);
        let start = Instant::now();
        assert_eq!(lines.due("ticket", start), Some(0));
        for _ in 0..1_000 {
            assert_eq!(lines.due("ticket", start), None);
        }
        assert_eq!(lines.due("body", start), Some(0), "each reason has its own");
        let almost = start + INTERVAL - Duration::from_millis(1);
        assert_eq!(lines.due("ticket", almost), None);
        let next = start + INTERVAL;
        assert_eq!(lines.due("ticket", next), Some(1_001));
        assert_eq!(lines.due("ticket", next + INTERVAL), Some(0));
    }

    #[test]
    fn one_address_never_gets_more_than_a_quarter() {
        let limits = PlaceLimits::shared(100, 200, 100);
        assert_eq!((limits.per_source, limits.per_source_crowded), (25, 25));
        let limits = PlaceLimits::shared(4096, 200, 100);
        assert_eq!((limits.per_source, limits.per_source_crowded), (200, 100));
        let limits = PlaceLimits::shared(1, 200, 0);
        assert_eq!((limits.per_source, limits.per_source_crowded), (1, 1));
    }

    #[test]
    fn an_address_over_its_share_leaves_the_places_of_others() {
        let places = places(PlaceLimits::shared(8, 2, 1));
        let now = Instant::now();
        let first = places.enter(peer(1), now).unwrap();
        let _second = places.enter(peer(1), now).unwrap();
        assert_eq!(
            reason(places.enter(peer(1), now)),
            Some(NoPlaceReason::Source)
        );
        assert_eq!(places.open(), 2, "a refused connection takes no place");
        let _other = places.enter(peer(2), now).unwrap();
        drop(first);
        assert!(places.enter(peer(1), now).is_ok(), "a freed place");
        assert_eq!(places.open(), 2, "the last one was dropped at once");
    }

    #[test]
    fn a_crowded_listener_keeps_its_last_quarter_for_addresses_that_hold_few() {
        let places = places(PlaceLimits::shared(16, 4, 2));
        let now = Instant::now();
        let mut held = Vec::new();
        for attacker in 0..3 {
            while let Ok(place) = places.enter(peer(attacker), now) {
                held.push(place);
            }
        }
        assert_eq!(held.len(), 12, "three addresses take three quarters");
        for attacker in 3..5 {
            while let Ok(place) = places.enter(peer(attacker), now) {
                held.push(place);
            }
        }
        assert_eq!(held.len(), 16, "then two for each address");
        assert_eq!(
            reason(places.enter(peer(9), now)),
            Some(NoPlaceReason::Full)
        );
        drop(held);
        assert_eq!(places.open(), 0);
        assert!(places.table().by_source.is_empty(), "nothing is remembered");
    }

    #[test]
    fn loopback_has_no_share_but_takes_a_place() {
        let places = places(PlaceLimits::shared(4, 1, 1));
        let now = Instant::now();
        let loopback = IpAddr::from([127, 0, 0, 1]);
        let _held: Vec<_> = (0..4)
            .map(|_| places.enter(loopback, now).unwrap())
            .collect();
        assert_eq!(
            reason(places.enter(loopback, now)),
            Some(NoPlaceReason::Full)
        );
    }

    #[test]
    fn the_refusals_of_an_address_are_logged_once_per_interval() {
        let places = places(PlaceLimits::shared(8, 1, 1));
        let start = Instant::now();
        let _held = places.enter(peer(1), start).unwrap();
        let log = |ms: u64| {
            let now = start + Duration::from_millis(ms);
            places.enter(peer(1), now).err().unwrap().log
        };
        assert_eq!(log(0), Some(0));
        assert_eq!(log(1), None);
        assert_eq!(log(59_999), None);
        assert_eq!(log(60_000), Some(2));
    }
}

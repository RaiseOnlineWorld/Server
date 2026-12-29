//! The limits per client address of a zone endpoint (Phase 8 Task 4; G-P8-15 (a)). All of them follow
//! from one assumption, `limits.players_per_address` (N, 100): the players of an internet cafe, or the
//! customers of a mobile carrier, share one address and must all be able to play.
//!
//! What counts as one address, and that loopback is not limited, is `ro_util::source_limit`'s.
//!
//! | What | Of one address | Why |
//! |---|---|---|
//! | open zone TCP connections | 2 N; N while the listener is crowded | a client holds one, and a second for a moment when it changes the zone |
//! | new zone TCP connections, 10 s | N | everybody comes back after a restart |
//! | UDP links in their login | N; N / 2 while crowded | a login takes under a second |
//! | new UDP links, 10 s | N | as TCP |
//! | RestartHandshakes, 10 s | 8 N | a client sends about 40 datagrams a second and the answer takes up to 200 ms to reach it |

use ro_util::source_limit::{self, Sources};
use ro_util::source_places::PlaceLimits;
use std::net::IpAddr;
use std::num::NonZeroU32;
use std::time::{Duration, Instant};

/// The window of the limits on new connections and on RestartHandshakes.
const WINDOW: Duration = Duration::from_secs(10);

/// The limits per address of one endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct SourceShares {
    players: u32,
}

impl SourceShares {
    pub(super) fn for_players(players: NonZeroU32) -> Self {
        Self {
            players: players.get(),
        }
    }

    fn players(self) -> usize {
        usize::try_from(self.players).unwrap_or(usize::MAX)
    }

    /// The places of the TCP listener, `total` in all.
    pub(super) fn tcp_connections(self, total: usize) -> PlaceLimits {
        PlaceLimits::shared(total, self.players().saturating_mul(2), self.players())
    }

    /// The places of the UDP links in their login, `total` in all.
    pub(super) fn udp_logins(self, total: usize) -> PlaceLimits {
        PlaceLimits::shared(total, self.players(), self.players().div_ceil(2))
    }

    /// New connections (TCP), or new links (UDP), within the window.
    pub(super) fn new_connections(self) -> u32 {
        self.players
    }

    /// RestartHandshakes within the window.
    pub(super) fn restarts(self) -> u32 {
        self.players.saturating_mul(8)
    }

    /// Handshake datagrams of an address without a link within the window (P9-596; guessed): a client's
    /// handshake takes two, a restarted one two more, and a lost answer is sent again.
    pub(super) fn handshakes(self) -> u32 {
        self.players.saturating_mul(8)
    }
}

/// How often each address may do something within a window of ten seconds.
#[derive(Debug)]
pub(super) struct SourceRate {
    rate: source_limit::SourceRate,
    refused: ::metrics::Counter,
}

impl SourceRate {
    /// At most `per_window` times within the window, counted from `now`; `refused` counts the rest.
    pub(super) fn new(
        per_window: u32,
        sources: Sources,
        now: Instant,
        refused: ::metrics::Counter,
    ) -> Self {
        Self {
            rate: source_limit::SourceRate::new(per_window, WINDOW, sources, now),
            refused,
        }
    }

    /// Whether `peer` may do it once more now.
    pub(super) fn admit(&mut self, peer: IpAddr, now: Instant) -> bool {
        let is_admitted = self.rate.admit(peer, now);
        if !is_admitted {
            self.refused.increment(1);
        }
        is_admitted
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, reason = "tests")]

    use super::*;
    use crate::violation_log::VIOLATION_LOG_INTERVAL;
    use ro_util::source_places::SourcePlaces;

    fn peer(n: u32) -> IpAddr {
        IpAddr::V4((0xCB00_7100 + n).into())
    }

    fn rate(per_window: u32, now: Instant) -> SourceRate {
        SourceRate::new(
            per_window,
            Sources::default(),
            now,
            ::metrics::Counter::noop(),
        )
    }

    /// Forty players of an internet cafe change the zone together, twice within ten seconds, on an
    /// endpoint that a few hostile addresses have crowded: nobody is refused.
    #[test]
    fn a_cafe_changes_the_zone_together_on_a_crowded_endpoint() {
        let shares = SourceShares::for_players(NonZeroU32::new(100).unwrap());
        let now = Instant::now();
        let tcp = SourcePlaces::new(
            shares.tcp_connections(4_096),
            Sources::default(),
            VIOLATION_LOG_INTERVAL,
        );
        let mut hostile = Vec::new();
        for attacker in 1..=20 {
            while let Ok(place) = tcp.enter(peer(attacker), now) {
                hostile.push(place);
            }
        }
        assert!(hostile.len() >= 3_072, "vacuum guard: it is crowded");
        let mut new = rate(shares.new_connections(), now);
        // The connection of the old zone is still open while the new one starts.
        let mut cafe = Vec::new();
        for _ in 0..2 {
            for _player in 0..40 {
                assert!(new.admit(peer(500), now));
                cafe.push(tcp.enter(peer(500), now).expect("a place"));
            }
        }
        assert_eq!(cafe.len(), 80);
    }

    #[test]
    fn an_address_that_opens_too_many_waits_and_others_do_not() {
        let start = Instant::now();
        let mut new = rate(3, start);
        for _ in 0..3 {
            assert!(new.admit(peer(1), start));
        }
        assert!(!new.admit(peer(1), start));
        assert!(new.admit(peer(2), start), "another address");
        assert!(!new.admit(peer(1), start + Duration::from_millis(9_999)));
        assert!(new.admit(peer(1), start + Duration::from_millis(10_000)));
        for _ in 0..100 {
            assert!(new.admit(IpAddr::from([127, 0, 0, 1]), start), "loopback");
        }
    }

    /// Every client behind one address sends until it is answered: eight datagrams each at 40 a second
    /// and a round trip of 200 ms.
    #[test]
    fn all_players_of_an_address_are_asked_to_restart_their_handshake() {
        let shares = SourceShares::for_players(NonZeroU32::new(100).unwrap());
        let now = Instant::now();
        let mut restarts = rate(shares.restarts(), now);
        for _ in 0..100 * 8 {
            assert!(restarts.admit(peer(1), now));
        }
        assert!(!restarts.admit(peer(1), now), "vacuum guard: it is a limit");
    }
}

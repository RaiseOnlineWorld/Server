//! A client that logs in at the zone's TCP port and never opens its UDP connection (found in Phase 8 Task
//! 4). It stands in the game without seeing it, for as long as its TCP connection lives, and an attacker
//! can fill an instance's places with such clients.
//!
//! It is no violation: a player whose machine loads the map for minutes, or whose router drops UDP,
//! looks the same. So nothing is counted against the player. After the time a lost UDP link gets as well,
//! the player leaves in the ordinary way, with the final save.

use std::time::{Duration, Instant};

/// How long a player may be in the game without a UDP link. Guessed: `udp_idle_timeout_ms`, the time a
/// player whose link is lost stays; a map that takes longer to load has lost its connection too.
pub const FIRST_LINK_DEADLINE: Duration = Duration::from_secs(180);

/// Whether the player who entered at `entered_at` leaves at `now` because no UDP link ever came.
/// `link_seen`: one was attached at some time; what happens when it is lost is the endpoint's rule.
pub fn first_link_overdue(entered_at: Instant, link_seen: bool, now: Instant) -> bool {
    !link_seen && now.saturating_duration_since(entered_at) >= FIRST_LINK_DEADLINE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_player_who_never_had_a_link_leaves() {
        let entered = Instant::now();
        let after = |ms: u64| entered + Duration::from_millis(ms);
        assert!(!first_link_overdue(entered, false, entered));
        assert!(!first_link_overdue(entered, false, after(179_999)));
        assert!(first_link_overdue(entered, false, after(180_000)));
        assert!(!first_link_overdue(entered, true, after(3_600_000)));
    }
}

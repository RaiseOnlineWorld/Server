//! When a zone opens another channel and when it closes one (Phase 8 Task 25, G-P8-17, K113 Q3): the
//! decision, and the pools World is given to apply it to.
//!
//! - The pool is the zone's rows of `game.game_server_zone_endpoint` (K116); no port is made up here.
//! - The next channel opens when every open channel has 80 % of its seats taken. One that is being opened
//!   counts as open with free seats, so two players who arrive at the limit open one channel.
//! - A channel that has been empty for ten minutes closes, never the first of the pool, and not when the
//!   others are so full that it would open again at once. It moves nobody.
//!
//! World applies [`next_step`] to the zones of the [`ChannelPools`] it is given
//! ([`crate::world::WorldHandle::manage_channels`]), after every message it handles and at every
//! [`spawn_channel_review`]. A zone World is not given keeps its channels as the boot opened them.
//! Event and dungeon rooms are not channels of a pool and never come here.

use crate::instance::ChannelStarter;
use crate::world::{ChannelNo, WorldError, WorldHandle};
use ro_util::ZoneId;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::task::JoinHandle;

/// From this part of its seats on a channel counts as full, percent. Guessed.
pub const FULL_PERCENT: u64 = 80;

/// How long a channel stays open without a player. Guessed.
pub const EMPTY_FOR: Duration = Duration::from_secs(10 * 60);

/// How often World looks at the load without another message to wake it, so that an empty channel
/// closes at most this late. Guessed.
pub const REVIEW_EVERY: Duration = Duration::from_secs(10);

/// The zones whose channels World opens and closes by load.
#[derive(Clone)]
pub struct ChannelPools {
    /// Each zone's channel numbers: those of its enabled game-server rows (K116). Order and repeats do
    /// not matter.
    pub zones: BTreeMap<ZoneId, Vec<ChannelNo>>,
    /// Starts the instance of a channel that opens, by load or again after its instance panicked (in
    /// every zone, also one not in `zones`: K274 (3), G-P8-24).
    pub starter: Arc<dyn ChannelStarter>,
}

impl std::fmt::Debug for ChannelPools {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChannelPools")
            .field("zones", &self.zones)
            .finish_non_exhaustive()
    }
}

/// Wakes World every `every` to look at the load ([`WorldHandle::review_channels`]); the task ends with
/// World. The decision reads World's own clock, never this timer.
pub fn spawn_channel_review(world: WorldHandle, every: Duration) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(every);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            interval.tick().await;
            if let Err(WorldError::Closed) = world.review_channels().await {
                return;
            }
        }
    })
}

/// An open channel, or one that is being opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenChannel {
    /// Its number.
    pub channel: ChannelNo,
    /// Its seats.
    pub seats: u32,
    /// Players in it and seats held for players on their way.
    pub taken: u32,
    /// Since when nobody is in it and no seat is held.
    pub empty_since: Option<Instant>,
}

impl OpenChannel {
    fn is_full(&self) -> bool {
        u64::from(self.taken) * 100 >= u64::from(self.seats) * FULL_PERCENT
    }
}

/// What a zone does now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Opens this channel of its pool.
    Open(ChannelNo),
    /// Closes this channel.
    Close(ChannelNo),
}

/// The next step of a zone with the channels `pool` and `open`, the pool in ascending order; `None`: it stays
/// as it is.
pub fn next_step(pool: &[ChannelNo], open: &[OpenChannel], now: Instant) -> Option<Step> {
    if open.iter().all(OpenChannel::is_full) {
        let is_open = |number: &ChannelNo| open.iter().any(|channel| channel.channel == *number);
        return pool
            .iter()
            .find(|number| !is_open(number))
            .copied()
            .map(Step::Open);
    }
    let first = pool.first();
    let idle = |channel: &&OpenChannel| {
        Some(&channel.channel) != first
            && channel.taken == 0
            && channel
                .empty_since
                .is_some_and(|since| now.saturating_duration_since(since) >= EMPTY_FOR)
    };
    // The highest number first, so that the players gather in the low ones.
    let candidate = open.iter().filter(idle).max_by_key(|c| c.channel)?;
    let others_have_room = open
        .iter()
        .any(|other| other.channel != candidate.channel && !other.is_full());
    others_have_room.then_some(Step::Close(candidate.channel))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use super::*;

    fn no(number: u16) -> ChannelNo {
        ChannelNo::new(number).unwrap()
    }

    fn pool() -> [ChannelNo; 3] {
        [1, 2, 3].map(no)
    }

    fn with(channel: u16, taken: u32) -> OpenChannel {
        OpenChannel {
            channel: no(channel),
            seats: 500,
            taken,
            empty_since: None,
        }
    }

    fn empty(channel: u16, since: Instant) -> OpenChannel {
        OpenChannel {
            empty_since: Some(since),
            ..with(channel, 0)
        }
    }

    #[test]
    fn a_new_channel_opens_before_the_old_ones_are_full() {
        let now = Instant::now();
        assert_eq!(next_step(&pool(), &[], now), Some(Step::Open(no(1))));
        assert_eq!(next_step(&pool(), &[with(1, 399)], now), None);
        let at_the_limit = [with(1, 400)];
        assert_eq!(
            next_step(&pool(), &at_the_limit, now),
            Some(Step::Open(no(2)))
        );
        assert_eq!(next_step(&pool(), &[with(1, 500), with(2, 399)], now), None);
        let all = [with(1, 500), with(2, 500), with(3, 500)];
        assert_eq!(next_step(&pool(), &all, now), None, "the pool is used up");
        // A gap in the numbers is filled first.
        let gap = [with(1, 500), with(3, 500)];
        assert_eq!(next_step(&pool(), &gap, now), Some(Step::Open(no(2))));
    }

    #[test]
    fn two_joins_at_the_limit_open_one_channel() {
        let now = Instant::now();
        let first = next_step(&pool(), &[with(1, 400)], now);
        assert_eq!(first, Some(Step::Open(no(2))));
        // Channel 2 is being opened when the second player arrives.
        assert_eq!(next_step(&pool(), &[with(1, 401), with(2, 0)], now), None);
    }

    #[test]
    fn an_empty_channel_closes_after_its_wait_and_the_first_never() {
        let start = Instant::now();
        let at = |s| start + Duration::from_secs(s);
        let open = [with(1, 10), empty(2, start), empty(3, start)];
        assert_eq!(next_step(&pool(), &open, at(599)), None);
        assert_eq!(next_step(&pool(), &open, at(600)), Some(Step::Close(no(3))));
        let quiet = [empty(1, start), empty(2, start)];
        assert_eq!(
            next_step(&pool(), &quiet, at(600)),
            Some(Step::Close(no(2)))
        );
        assert_eq!(next_step(&pool(), &[empty(1, start)], at(9_000)), None);
        // It would open again at once.
        let needed = [with(1, 450), empty(2, start)];
        assert_eq!(next_step(&pool(), &needed, at(600)), None);
    }
}

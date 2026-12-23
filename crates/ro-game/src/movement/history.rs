//! The history of a unit's accepted moves (G-P2-11 b): the speed check measures a move from every
//! recorded point, not only from the window's anchor ([`crate::movement::speed`]). A window that
//! restarts lets its last move and the next window's first move each use a full window's allowance;
//! the recorded points before the restart still bound the distance, so no span of server time
//! covers much more than the speed allows over it.
//!
//! - **Points.** The server times and positions of the accepted client moves, oldest first, up to
//!   the capacity (`movement.history_len`, guessed). The history starts at the unit's placement (the
//!   entry, every server-side position set and correction) and restarts at a move the check could
//!   not judge or a GM-mode move ([`crate::movement::AnchorKind::Restart`]): positions from before
//!   are not measured against.
//! - **Speed of each point (Task 22 review I-4).** Each point keeps the speed cap that applied when
//!   it was recorded. A point is measured with the highest cap since it (its own, the later points',
//!   the current one): a lowered cap never refuses moves made before it, and a raised one applies at
//!   once.
//! - **Arrival slack (review I-3).** A point's server time is when its state arrived; a state held up
//!   on the way (a TCP retransmission, Nagle with delayed ACK) is recorded late, and the next states,
//!   measured from it, would look too fast. A point is therefore measured over its interval plus the
//!   slack (`movement.history_slack_ms`, guessed 300 ms); the anchor is measured without it.

use crate::movement::AcceptedMove;
use std::collections::VecDeque;
use std::num::NonZeroUsize;
use std::time::Duration;

/// One recorded point: where and when, and the speed cap that applied then (cm/s).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HistoryPoint {
    /// The accepted position and its server time.
    pub at: AcceptedMove,
    /// The effective speed the move was judged with, cm/s.
    pub cap_cm_per_s: f32,
}

/// The recorded accepted moves of one unit, oldest first.
#[derive(Debug, Clone, PartialEq)]
pub struct MoveHistory {
    points: VecDeque<HistoryPoint>,
    capacity: NonZeroUsize,
    slack: Duration,
}

impl MoveHistory {
    /// A history of at most `capacity` points, measured with `slack`, that starts at the placement
    /// `seed` with the speed cap `cap_cm_per_s`.
    pub fn new(
        capacity: NonZeroUsize,
        slack: Duration,
        seed: AcceptedMove,
        cap_cm_per_s: f32,
    ) -> Self {
        let mut points = VecDeque::with_capacity(capacity.get());
        points.push_back(HistoryPoint {
            at: seed,
            cap_cm_per_s,
        });
        Self {
            points,
            capacity,
            slack,
        }
    }

    /// Records an accepted move judged with `cap_cm_per_s`; the oldest point goes once the history
    /// is full.
    pub fn record(&mut self, accepted: AcceptedMove, cap_cm_per_s: f32) {
        if self.points.len() >= self.capacity.get() {
            self.points.pop_front();
        }
        self.points.push_back(HistoryPoint {
            at: accepted,
            cap_cm_per_s,
        });
    }

    /// Starts again at `seed` (a placement, a correction, an unjudged or GM-mode move).
    pub fn restart(&mut self, seed: AcceptedMove, cap_cm_per_s: f32) {
        self.points.clear();
        self.points.push_back(HistoryPoint {
            at: seed,
            cap_cm_per_s,
        });
    }

    /// The recorded points, oldest first.
    pub fn points(&self) -> impl DoubleEndedIterator<Item = &HistoryPoint> {
        self.points.iter()
    }

    /// The recorded positions and times, oldest first.
    pub fn iter(&self) -> impl Iterator<Item = &AcceptedMove> {
        self.points.iter().map(|p| &p.at)
    }

    /// The highest speed cap of the recorded points, cm/s (0 for none).
    pub fn highest_cap(&self) -> f32 {
        self.points
            .iter()
            .map(|p| p.cap_cm_per_s)
            .fold(0.0, f32::max)
    }

    /// The arrival slack a point is measured with.
    pub fn slack(&self) -> Duration {
        self.slack
    }

    /// The number of recorded points (at least the placement, at most the capacity).
    pub fn len(&self) -> usize {
        self.points.len()
    }

    /// Never empty: it always holds its placement or a later move.
    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    /// The newest point: the last accepted move or the placement.
    pub fn last(&self) -> Option<&AcceptedMove> {
        self.points.back().map(|p| &p.at)
    }
}

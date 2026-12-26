//! The time-ordered queue of spawn wakes (plan Phase 3 Task 18, `npcst` §8 "respawn sweep" →
//! "a time-ordered respawn queue read each tick").
//!
//! A wake is written once, when its time is drawn (at instance start or in the apply of a death),
//! and removed once, by the apply of the effect it proposed ([`WakeQueue::claim`]). Compute reads the
//! due wakes without changing anything ([`WakeQueue::due`]). A wake inserted during an apply pass is
//! not claimable in that pass, so an effect never claims a wake its own pass scheduled; together
//! this releases every due wake exactly once, however late the tick (`Cadences.md` "Edge-triggered").

use std::collections::BTreeMap;
use std::time::Instant;

use ro_content::Placement;

use super::NpcKey;

/// The spawn bookkeeping of one body: its point and entry (positions in the manager's points) and a
/// boss's `RespawnTime`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Body {
    /// The point's position among the manager's points.
    pub point: usize,
    /// The entry's position among the point's entries.
    pub entry: u16,
    /// A boss that waits: its `RespawnTime`, ms; `None` for a field slot and a dungeon boss.
    pub boss_respawn_ms: Option<u32>,
}

/// The first spawn an [`crate::effect::Effect::SpawnNpc`] claimed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SpawnClaim {
    /// The body to create.
    pub body: Body,
    /// Whether it takes the upper-channel roll.
    pub rolls: bool,
}

/// What a scheduled wake does when its time comes.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Wake {
    /// The first spawn of one body of a slot.
    Spawn {
        /// The body's point and entry and, for a boss that waited, its `RespawnTime`.
        body: Body,
        /// Whether the spawn takes the upper-channel roll (a boss after a wait).
        rolls: bool,
        /// Where it appears.
        placement: Placement,
    },
    /// The corpse time of a body that respawns ends; it respawns at `respawn_at`.
    CorpseEnd {
        /// The body.
        npc: NpcKey,
        /// When its respawn is due.
        respawn_at: Instant,
    },
    /// A body respawns.
    Respawn {
        /// The body.
        npc: NpcKey,
        /// Where it comes back.
        placement: Placement,
    },
    /// A body that never respawns is removed after its corpse time.
    Despawn {
        /// The body.
        npc: NpcKey,
    },
}

impl Wake {
    /// The body a wake names, once it exists.
    fn npc(&self) -> Option<NpcKey> {
        match self {
            Self::Spawn { .. } => None,
            Self::CorpseEnd { npc, .. } | Self::Respawn { npc, .. } | Self::Despawn { npc } => {
                Some(*npc)
            }
        }
    }
}

/// What [`WakeQueue::retire`] found of a body that must not come back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Retired {
    /// It is alive: it stays until it is killed.
    Alive,
    /// It is a corpse: it is removed when its corpse time ends.
    Corpse,
    /// It is gone and waited for its respawn: nothing is left to see of it.
    Waiting,
}

/// The wakes by (due time, insertion number): time order, then insertion order.
#[derive(Debug, Default)]
pub(super) struct WakeQueue {
    wakes: BTreeMap<(Instant, u64), Wake>,
    next_seq: u64,
    /// Wakes inserted from this number on (during the current apply) are not claimable yet.
    claimable_below: u64,
}

impl WakeQueue {
    /// Schedules `wake` at `at`.
    pub(super) fn push(&mut self, at: Instant, wake: Wake) {
        self.wakes.insert((at, self.next_seq), wake);
        self.next_seq = self.next_seq.saturating_add(1);
    }

    /// The wakes due at `now`, in time order, then insertion order.
    pub(super) fn due(&self, now: Instant) -> impl Iterator<Item = &Wake> {
        self.wakes.range(..=(now, u64::MAX)).map(|(_, wake)| wake)
    }

    /// Start of an apply pass: the wakes inserted from now on are not claimable in this pass.
    pub(super) fn begin_apply(&mut self) {
        self.claimable_below = self.next_seq;
    }

    /// Removes and returns the first claimable wake due at `now` that `matches`.
    pub(super) fn claim(&mut self, now: Instant, matches: impl Fn(&Wake) -> bool) -> Option<Wake> {
        let below = self.claimable_below;
        let key = self
            .wakes
            .range(..=(now, u64::MAX))
            .find(|((_, seq), wake)| *seq < below && matches(wake))
            .map(|(key, _)| *key)?;
        self.wakes.remove(&key)
    }

    /// Drops every wake that names `npc`.
    pub(super) fn forget(&mut self, npc: NpcKey) {
        self.wakes.retain(|_, wake| wake.npc() != Some(npc));
    }

    /// Drops the first spawns of the bodies that `matches`.
    pub(super) fn drop_spawns(&mut self, matches: impl Fn(&Body) -> bool) {
        self.wakes
            .retain(|_, wake| !matches!(wake, Wake::Spawn { body, .. } if matches(body)));
    }

    /// Number of bodies whose first spawn is scheduled: each still needs an actor id.
    pub(super) fn first_spawns(&self) -> usize {
        self.wakes
            .values()
            .filter(|wake| matches!(wake, Wake::Spawn { .. }))
            .count()
    }

    /// Whether a wake names `npc`: a body is named from its death to its respawn, never while it lives.
    pub(super) fn names(&self, npc: NpcKey) -> bool {
        self.wakes.values().any(|wake| wake.npc() == Some(npc))
    }

    /// `npc` must not come back: its respawn is dropped, and the end of its corpse becomes its removal.
    pub(super) fn retire(&mut self, npc: NpcKey) -> Retired {
        let corpse_end = self
            .wakes
            .iter()
            .find(|(_, wake)| {
                matches!(wake, Wake::CorpseEnd { npc: n, .. } | Wake::Despawn { npc: n } if *n == npc)
            })
            .map(|(key, _)| *key);
        if let Some(key) = corpse_end {
            self.forget(npc);
            self.wakes.insert(key, Wake::Despawn { npc });
            return Retired::Corpse;
        }
        if self.names(npc) {
            self.forget(npc);
            return Retired::Waiting;
        }
        Retired::Alive
    }

    /// When the next wake is due, if any.
    pub(super) fn next_due_at(&self) -> Option<Instant> {
        self.wakes.keys().next().map(|(at, _)| *at)
    }

    /// Number of scheduled wakes.
    pub(super) fn len(&self) -> usize {
        self.wakes.len()
    }

    /// When the respawn of `npc` is scheduled, if it is.
    pub(super) fn respawn_due_at(&self, npc: NpcKey) -> Option<Instant> {
        self.wakes
            .iter()
            .find(|(_, wake)| matches!(wake, Wake::Respawn { npc: n, .. } if *n == npc))
            .map(|((at, _), _)| *at)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use glam::Vec3;
    use ro_content::Rotation;
    use slotmap::SlotMap;
    use std::time::Duration;

    fn spawn(point: usize) -> Wake {
        Wake::Spawn {
            body: Body {
                point,
                entry: 0,
                boss_respawn_ms: None,
            },
            rolls: false,
            placement: Placement {
                location_cm: Vec3::ZERO,
                rotation: Rotation {
                    pitch_deg: 0.0,
                    yaw_deg: 0.0,
                    roll_deg: 0.0,
                },
            },
        }
    }

    fn is_spawn(wake: &Wake) -> bool {
        matches!(wake, Wake::Spawn { .. })
    }

    #[test]
    fn due_wakes_come_in_time_then_insertion_order() {
        let now = Instant::now();
        let mut queue = WakeQueue::default();
        queue.push(now + Duration::from_secs(2), spawn(2));
        queue.push(now + Duration::from_secs(1), spawn(1));
        queue.push(now + Duration::from_secs(1), spawn(3));
        queue.push(now + Duration::from_secs(9), spawn(9));
        let due: Vec<&Wake> = queue.due(now + Duration::from_secs(2)).collect();
        assert_eq!(due, [&spawn(1), &spawn(3), &spawn(2)]);
        assert_eq!(queue.next_due_at(), Some(now + Duration::from_secs(1)));
    }

    #[test]
    fn a_wake_is_claimed_once_and_never_in_the_pass_that_scheduled_it() {
        let now = Instant::now();
        let mut queue = WakeQueue::default();
        queue.push(now, spawn(1));
        queue.begin_apply();
        // Scheduled during the apply pass, already due: not claimable in this pass.
        queue.push(now, spawn(2));
        assert_eq!(queue.claim(now, is_spawn), Some(spawn(1)));
        assert_eq!(queue.claim(now, is_spawn), None);
        assert_eq!(queue.len(), 1);
        queue.begin_apply();
        assert_eq!(queue.claim(now, is_spawn), Some(spawn(2)));
        assert_eq!(queue.claim(now, is_spawn), None);
    }

    #[test]
    fn a_retired_body_never_comes_back() {
        let now = Instant::now();
        let later = now + Duration::from_secs(20);
        let mut keys: SlotMap<NpcKey, ()> = SlotMap::with_key();
        let (alive, corpse, waiting) = (keys.insert(()), keys.insert(()), keys.insert(()));
        let respawn = |npc| Wake::Respawn {
            npc,
            placement: Placement {
                location_cm: Vec3::ZERO,
                rotation: Rotation {
                    pitch_deg: 0.0,
                    yaw_deg: 0.0,
                    roll_deg: 0.0,
                },
            },
        };
        let mut queue = WakeQueue::default();
        queue.push(
            now,
            Wake::CorpseEnd {
                npc: corpse,
                respawn_at: later,
            },
        );
        queue.push(later, respawn(corpse));
        queue.push(later, respawn(waiting));
        assert_eq!(queue.retire(alive), Retired::Alive);
        assert_eq!(queue.retire(corpse), Retired::Corpse);
        assert_eq!(queue.retire(waiting), Retired::Waiting);
        let left: Vec<&Wake> = queue.due(later).collect();
        assert_eq!(left, [&Wake::Despawn { npc: corpse }]);
        assert_eq!(queue.next_due_at(), Some(now), "the corpse keeps its time");
        // Again: the same answer, nothing changes.
        assert_eq!(queue.retire(corpse), Retired::Corpse);
        assert_eq!(queue.len(), 1);
    }

    #[test]
    fn dropping_first_spawns_leaves_the_other_bodies() {
        let now = Instant::now();
        let mut queue = WakeQueue::default();
        queue.push(now, spawn(1));
        queue.push(now, spawn(2));
        queue.push(now, spawn(1));
        assert_eq!(queue.first_spawns(), 3);
        queue.drop_spawns(|body| body.point == 1);
        assert_eq!(queue.first_spawns(), 1);
        assert_eq!(queue.due(now).collect::<Vec<_>>(), [&spawn(2)]);
    }

    #[test]
    fn forgetting_a_body_drops_its_wakes_only() {
        let now = Instant::now();
        let mut keys: SlotMap<NpcKey, ()> = SlotMap::with_key();
        let (a, b) = (keys.insert(()), keys.insert(()));
        let mut queue = WakeQueue::default();
        queue.push(
            now,
            Wake::CorpseEnd {
                npc: a,
                respawn_at: now,
            },
        );
        queue.push(now, Wake::Despawn { npc: b });
        queue.push(now, spawn(1));
        queue.forget(a);
        assert_eq!(queue.len(), 2);
        assert!(queue.due(now).all(|w| w.npc() != Some(a)));
    }
}

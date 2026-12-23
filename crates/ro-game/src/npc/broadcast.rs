//! A spawned NPC's movement to its observers (plan Phase 3 Task 20; study S7, `npcst` §3.3): s2c
//! TCP 0x02/0x02 `position_smoothsync_broadcast` with `actor_kind` 1, the SmoothSync state record
//! Phase 2 writes for players, written by the NPC from its canonical [`Unit`] (R-PROTO-6).
//!
//! **What the captures show** (the open points M-1 … M-4 of `npcst` §3.4, read with `ro-pcap
//! walk-tcp` from 54,120 states of the actors the streams list as monsters in S2-L, S3-L, D6B and
//! the official session 2026-12-12):
//! - **Cadence (M-2).** A moving monster's states arrive 250 ms apart at the least (p10 250 ms,
//!   median 253 ms, p90 267 ms over 37,596 intervals between two moving states): the official
//!   interval is 250 ms. The user keeps the 200 ms of the class default's 5 Hz
//!   (`NpcMoveBroadcastIntervalMs`, K146/K149, guessed: a recorded departure from the official
//!   value).
//! - **Speed unit (M-1).** The velocity bytes give the speed in cm/s and the position advances at
//!   it (distance per second / velocity: median 1.00); the wander states run at 300 cm/s, Idle's
//!   `movement_speed` 300.
//! - **Parts (M-3).** A state carries position, yaw, velocity and movement mode (MOVE_Walking; a
//!   few MOVE_Falling); never angular velocity or scale. Moving straight it carries the rotational
//!   rest flag (sync flags 171), turning it does not (43). A stop is sent as a state with zero
//!   velocity (171), one without velocity (163) and, about 0.47 s after the stop, the settled state
//!   with both rest flags (235).
//! - **Facing (M-4).** The yaw is the heading of the velocity (median difference 0°, p10/p90
//!   ±1.7°).
//!
//! **What the NPC writes.** While it moves (alive, with a velocity that is not zero at the wire's
//! resolution), one state every interval: position, yaw, velocity and movement mode, with the
//! rotational rest flag when its yaw byte is the one of its last state. The interval is kept on the
//! instance's tick grid as a whole number of ticks ([`interval_ticks`]: 6 ticks for 200 ms at 30
//! Hz), so it never waits for a further tick. When it stops, or dies (the death stops its motion),
//! one state at the next interval: the settled state with both rest flags and zero velocity (the captured stop sends two
//! states before it; the server sends the settled one only, guessed,
//! `docs/phase-3/guessed-values.md`). At a respawn, one settled state at the new placement (the
//! captures send the revived monster's states at its new placement before its UDP update, Task
//! 20's walk). Nothing is written while the NPC stands, and nothing for an NPC without observers.
//!
//! **Timestamps.** The owner timestamp and the world time are the instance's world clock at the
//! tick (the injected clock), and a state is written only at a later time than the actor's last
//! one, so both increase strictly per actor. The official owner timestamp leads the world time by
//! an amount fixed for a server run (0.29 s in S2/S3, 0.02 s on 2026-12-12: the engine's real time
//! against its game time); the server has no such drift and writes the same value in both
//! (guessed).

use std::time::Instant;

use glam::Vec3;
use ro_protocol::enums::EMovementMode;
use ro_protocol::facts;
use ro_protocol::tcp::{PositionSmoothsyncBroadcast, PositionSmoothsyncBroadcastSmoothSyncState};

use super::arena::Npc;
use crate::movement::broadcast::{SyncParts, velocity_bytes, yaw_byte};
use crate::unit::ActorId;

/// A non-negative `i64` fact as `u8`; out of range fails the build.
const fn fact_u8(value: i64) -> u8 {
    assert!(
        value >= 0 && value <= u8::MAX as i64,
        "fact out of u8 range"
    );
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "range checked by the assert above"
    )]
    let v = value as u8;
    v
}

/// The actor kind of a spawned monster in s2c 0x02/0x02 (`tcp.position_broadcast.actor_kind_monster`):
/// the client's actor map of NPCs and monsters.
pub const ACTOR_KIND_MONSTER: u8 = fact_u8(facts::TCP_POSITION_BROADCAST_ACTOR_KIND_MONSTER);

/// The velocity byte of a still axis (`tcp.smoothsync.velocity_byte_zero`).
const VELOCITY_ZERO: u8 = fact_u8(facts::TCP_SMOOTHSYNC_VELOCITY_BYTE_ZERO);

/// The parts of a moving state: position, yaw, velocity, movement mode.
const MOVING: SyncParts = SyncParts {
    position: true,
    rotation: true,
    velocity: true,
    movement_mode: true,
    at_position_rest: false,
    at_rotation_rest: false,
};

/// The parts of the settled state: every part and both rest flags (the captured sync flags 235).
const SETTLED: SyncParts = SyncParts {
    position: true,
    rotation: true,
    velocity: true,
    movement_mode: true,
    at_position_rest: true,
    at_rotation_rest: true,
};

/// The two clocks of a state, in seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StateTimes {
    /// The owner timestamp.
    pub owner: f64,
    /// The world time.
    pub world: f64,
}

/// The interval `interval_ms` as whole ticks of an instance ticking at `tick_hz`: the nearest whole
/// number, at least one (200 ms at 30 Hz: 6). A state then goes out every so many ticks, on the
/// tick grid; measured in time, six ticks of the engine's tick period (`1 s / 30`, rounded down to
/// whole nanoseconds) are a few nanoseconds short of 200 ms, which must not cost a seventh tick.
pub fn interval_ticks(interval_ms: u32, tick_hz: u32) -> u64 {
    let per_mille = u64::from(interval_ms).saturating_mul(u64::from(tick_hz));
    (per_mille.saturating_add(500) / 1000).max(1)
}

/// The last state an NPC wrote.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Written {
    /// The tick it went out in (the instance's tick count).
    tick: u64,
    /// The time of that tick.
    at: Instant,
    /// Its yaw byte.
    yaw: u8,
    /// Whether it was a moving state (a stop follows).
    moving: bool,
}

/// Where an NPC's movement broadcast stands.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MoveBroadcast {
    last: Option<Written>,
    /// A respawn placed the NPC: its settled state at the new placement is due.
    placed: bool,
}

impl MoveBroadcast {
    /// The NPC was placed anew (its respawn): the next pass writes its settled state.
    pub(crate) fn placed(&mut self) {
        self.placed = true;
    }

    /// The parts of the state `npc` writes in tick `tick` at `now`, `every` ticks after its last
    /// one at the least and at a later time than it (so its timestamps increase strictly); `None`
    /// when it writes nothing. Records the state as written: call it only when the state goes out
    /// (an NPC without observers writes nothing and keeps its record).
    pub(crate) fn next(
        &mut self,
        npc: &Npc,
        tick: u64,
        now: Instant,
        every: u64,
    ) -> Option<SyncParts> {
        self.next_of(moves(npc), npc.unit.yaw_deg, tick, now, every)
    }

    /// [`Self::next`] of any body the server moves (an NPC, a pet): whether it moves and where it
    /// faces.
    pub(crate) fn next_of(
        &mut self,
        moving: bool,
        yaw_deg: f32,
        tick: u64,
        now: Instant,
        every: u64,
    ) -> Option<SyncParts> {
        let yaw = yaw_byte(yaw_deg);
        let due = self
            .last
            .is_none_or(|last| tick.saturating_sub(last.tick) >= every && now > last.at);
        let parts = if !due {
            None
        } else if moving {
            Some(SyncParts {
                at_rotation_rest: self.last.is_some_and(|last| last.yaw == yaw),
                ..MOVING
            })
        } else if self.placed || self.last.is_some_and(|last| last.moving) {
            Some(SETTLED)
        } else {
            None
        }?;
        self.placed = false;
        self.last = Some(Written {
            tick,
            at: now,
            yaw,
            moving,
        });
        Some(parts)
    }

    /// Whether a state is due at `now` (a moving NPC, a stop or a placement), without recording
    /// anything: an NPC without observers is not asked.
    pub(crate) fn wants(&self, npc: &Npc) -> bool {
        self.wants_of(moves(npc))
    }

    /// [`Self::wants`] of any body the server moves.
    pub(crate) fn wants_of(&self, moving: bool) -> bool {
        self.placed || moving || self.last.is_some_and(|last| last.moving)
    }
}

/// Whether `npc` moves: alive, with a velocity that moves it at the wire's resolution (a byte other
/// than the still one). A dead body never moves, whatever its unit holds.
fn moves(npc: &Npc) -> bool {
    npc.is_alive() && is_moving(npc.unit.motion.velocity)
}

/// Whether a velocity moves the NPC at the wire's resolution.
pub(crate) fn is_moving(velocity: Option<Vec3>) -> bool {
    velocity.is_some_and(|v| velocity_bytes(v) != [VELOCITY_ZERO; 3])
}

/// Where a body the server moves stands and how it moves, for its movement state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Body {
    pub(crate) actor_id: ActorId,
    pub(crate) position: Vec3,
    pub(crate) yaw_deg: f32,
    pub(crate) velocity: Option<Vec3>,
}

impl Body {
    /// The movement state s2c 0x02/0x02 of the body with `parts`, at `times`: its actor id with the
    /// kind of NPCs, monsters and pets, its position and yaw, its velocity (zero in a settled state)
    /// and the walking movement mode. Angular velocity and scale are never written.
    pub(crate) fn state(self, parts: SyncParts, times: StateTimes) -> PositionSmoothsyncBroadcast {
        let velocity = if parts.at_position_rest {
            [VELOCITY_ZERO; 3]
        } else {
            velocity_bytes(self.velocity.unwrap_or(Vec3::ZERO))
        };
        let velocity = parts.velocity.then_some(velocity);
        let position = parts.position.then_some(self.position);
        PositionSmoothsyncBroadcast {
            actor_kind: ACTOR_KIND_MONSTER,
            actor_id: self.actor_id.get(),
            smooth_sync_state: PositionSmoothsyncBroadcastSmoothSyncState {
                sync_flags: parts.flags(),
                owner_timestamp: times.owner,
                world_time_seconds: times.world,
                movement_mode: parts.movement_mode.then_some(EMovementMode::MoveWalking),
                position_x: position.map(|p| p.x),
                position_y: position.map(|p| p.y),
                position_z: position.map(|p| p.z),
                yaw_byte: parts.rotation.then(|| yaw_byte(self.yaw_deg)),
                velocity_x_byte: velocity.map(|v| v[0]),
                velocity_y_byte: velocity.map(|v| v[1]),
                velocity_z_byte: velocity.map(|v| v[2]),
                angular_velocity_x: None,
                angular_velocity_y: None,
                angular_velocity_z: None,
            },
        }
    }
}

impl Npc {
    /// The NPC's movement state s2c 0x02/0x02 with `parts`, at `times` (see the module
    /// documentation).
    pub fn position_broadcast(
        &self,
        parts: SyncParts,
        times: StateTimes,
    ) -> PositionSmoothsyncBroadcast {
        Body {
            actor_id: self.actor_id,
            position: self.unit.position,
            yaw_deg: self.unit.yaw_deg,
            velocity: self.unit.motion.velocity,
        }
        .state(parts, times)
    }
}

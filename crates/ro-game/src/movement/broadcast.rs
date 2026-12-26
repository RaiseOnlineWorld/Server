//! The movement broadcast s2c 0x02/0x02 (Phase 2 Task 21; R-ARCH-6, R-PROTO-9): every accepted
//! SmoothSync state of a player goes to every player that sees it, written from the server's state.
//!
//! **Per accepted state.** The zone TCP session turns a c2s 0x02 into effects in compute
//! (`zone::tcp_session`): a position the speed check accepts becomes an
//! [`Effect::MoveTo`](crate::effect::Effect::MoveTo), a rotation without a position an
//! [`Effect::Turn`](crate::effect::Effect::Turn), and either is followed by an
//! [`Effect::MovementBroadcast`](crate::effect::Effect::MovementBroadcast) with the parts the
//! state carried ([`SyncParts`]) and its velocity, movement mode and timestamps. A refused position
//! is not broadcast. In apply, the broadcast effect first stores the state's velocity, movement
//! mode, rest flags and timestamps in the unit ([`crate::unit::Motion`]), then the player writes its
//! broadcast from its unit ([`crate::player::Player::position_broadcast`]) and the instance queues it
//! for every observer (interest management's observer index). The mover never gets its own (no
//! self-echo, R-03 #4). There is no throttle: the client sends about 5.7 states a second (R-03 #3),
//! and the official cadence is one broadcast per state (guessed, `docs/phase-2/guessed-values.md`).
//!
//! **Server state, never the client's blob.** Position and yaw are the unit's after the accepted
//! move or turn; velocity, movement mode and rest flags are the accepted state's as the unit keeps
//! them; angular velocity (`0x10`) and scale (`0x04`) are never written (G-P2-19: no captured
//! broadcast carries them). The owner timestamp and world time are the accepted state's, kept in the
//! unit (verbatim, not re-based to the server clock; guessed). They strictly increase per mover:
//! the zone TCP session refuses a state whose owner timestamp is not newer than the mover's last
//! accepted one as a whole (no move, no turn, no broadcast, one Low `UnexpectedMessage`), so the
//! server and the observers never disagree about where the mover is, and an observer's timestamps
//! of a mover only increase (the receiver orders its state buffer by them). A server-side position
//! set starts a new baseline ([`crate::unit::Unit::reset_motion`]): the client's clock may restart
//! after it.

use glam::Vec3;
use ro_protocol::enums::EMovementMode;
use ro_protocol::facts;
use ro_protocol::tcp::PositionSmoothsyncStateSmoothSyncState;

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

/// The actor kind of a player in s2c 0x02/0x02 (`tcp.position_broadcast.actor_kind_player`).
pub const ACTOR_KIND_PLAYER: u8 = fact_u8(facts::TCP_POSITION_BROADCAST_ACTOR_KIND_PLAYER);
const FLAG_POSITION: u8 = fact_u8(facts::TCP_SMOOTHSYNC_FLAG_POSITION);
const FLAG_ROTATION: u8 = fact_u8(facts::TCP_SMOOTHSYNC_FLAG_ROTATION);
const FLAG_VELOCITY: u8 = fact_u8(facts::TCP_SMOOTHSYNC_FLAG_VELOCITY);
const FLAG_MOVEMENT_MODE: u8 = fact_u8(facts::TCP_SMOOTHSYNC_FLAG_MOVEMENT_MODE);
const FLAG_AT_POSITION_REST: u8 = fact_u8(facts::TCP_SMOOTHSYNC_FLAG_AT_POSITION_REST);
const FLAG_AT_ROTATION_REST: u8 = fact_u8(facts::TCP_SMOOTHSYNC_FLAG_AT_ROTATION_REST);
const VELOCITY_ZERO: u8 = fact_u8(facts::TCP_SMOOTHSYNC_VELOCITY_BYTE_ZERO);
#[expect(
    clippy::cast_possible_truncation,
    reason = "a small cataloged step, exact enough in f32 for the byte's 255 values"
)]
const VELOCITY_STEP: f32 = facts::TCP_SMOOTHSYNC_VELOCITY_STEP_CM_S as f32;
#[expect(
    clippy::cast_precision_loss,
    reason = "a small cataloged bound, exact in f32"
)]
const VELOCITY_MAX: f32 = facts::TCP_SMOOTHSYNC_VELOCITY_MAX_CM_S as f32;
/// Degrees per full turn, for the yaw byte (1/256 turns).
const DEGREES_PER_TURN: f32 = 360.0;

/// Yaw byte values per full turn: one per value of the byte.
fn yaw_steps_per_turn() -> f32 {
    f32::from(u8::MAX) + 1.0
}

/// The parts of a SmoothSync state, as its sync flags announce them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SyncParts {
    /// The position follows.
    pub position: bool,
    /// The yaw byte follows.
    pub rotation: bool,
    /// The velocity bytes follow.
    pub velocity: bool,
    /// The movement mode follows.
    pub movement_mode: bool,
    /// The actor is at positional rest.
    pub at_position_rest: bool,
    /// The actor is at rotational rest.
    pub at_rotation_rest: bool,
}

impl SyncParts {
    /// The parts a client state carries (its decoded fields and rest flags). Angular velocity and
    /// scale are not parts the server keeps. The velocity is a part only with all three bytes,
    /// as [`velocity_of`] reads it (G-Q-70, Task 21 review M-3: not the x byte alone), so a broadcast never
    /// announces a velocity the unit does not hold.
    pub fn of(state: &PositionSmoothsyncStateSmoothSyncState) -> Self {
        Self {
            position: state.position_x.is_some(),
            rotation: state.yaw_byte.is_some(),
            velocity: state.velocity_x_byte.is_some()
                && state.velocity_y_byte.is_some()
                && state.velocity_z_byte.is_some(),
            movement_mode: state.movement_mode.is_some(),
            at_position_rest: state.sync_flags & FLAG_AT_POSITION_REST != 0,
            at_rotation_rest: state.sync_flags & FLAG_AT_ROTATION_REST != 0,
        }
    }

    /// The sync flags of these parts.
    pub fn flags(self) -> u8 {
        let bit = |on: bool, flag: u8| if on { flag } else { 0 };
        bit(self.position, FLAG_POSITION)
            | bit(self.rotation, FLAG_ROTATION)
            | bit(self.velocity, FLAG_VELOCITY)
            | bit(self.movement_mode, FLAG_MOVEMENT_MODE)
            | bit(self.at_position_rest, FLAG_AT_POSITION_REST)
            | bit(self.at_rotation_rest, FLAG_AT_ROTATION_REST)
    }
}

/// The state's velocity in cm/s, if it carries one: `(byte - zero) * step` per axis.
pub fn velocity_of(state: &PositionSmoothsyncStateSmoothSyncState) -> Option<Vec3> {
    let (Some(x), Some(y), Some(z)) = (
        state.velocity_x_byte,
        state.velocity_y_byte,
        state.velocity_z_byte,
    ) else {
        return None;
    };
    let axis = |byte: u8| (f32::from(byte) - f32::from(VELOCITY_ZERO)) * VELOCITY_STEP;
    Some(Vec3::new(axis(x), axis(y), axis(z)))
}

/// The velocity bytes of a velocity in cm/s: rounded to the step, clamped as the sender clamps
/// (bytes 1..=255; a non-finite axis is zero).
pub fn velocity_bytes(velocity: Vec3) -> [u8; 3] {
    let byte = |v: f32| {
        let v = if v.is_finite() { v } else { 0.0 };
        let steps = (v.clamp(-VELOCITY_MAX, VELOCITY_MAX) / VELOCITY_STEP).round();
        let byte = f32::from(VELOCITY_ZERO) + steps;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "clamped to 1..=255 just before"
        )]
        let byte = byte.clamp(1.0, f32::from(u8::MAX)) as u8;
        byte
    };
    [byte(velocity.x), byte(velocity.y), byte(velocity.z)]
}

/// The yaw of a SmoothSync yaw byte, in degrees: the byte counts 1/256 turns (catalog 0x02
/// `yaw_byte`, unit "1/256 turn").
pub fn yaw_from_byte(byte: u8) -> f32 {
    f32::from(byte) * (DEGREES_PER_TURN / yaw_steps_per_turn())
}

/// The SmoothSync yaw byte of a yaw in degrees: the nearest 1/256 turn, wrapped into one turn (a
/// non-finite yaw is 0).
pub fn yaw_byte(yaw_deg: f32) -> u8 {
    if !yaw_deg.is_finite() {
        return 0;
    }
    let steps = (yaw_deg / (DEGREES_PER_TURN / yaw_steps_per_turn()))
        .round()
        .rem_euclid(yaw_steps_per_turn());
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "rem_euclid keeps it in 0..256; 256 cannot occur after rounding then rem"
    )]
    let byte = steps as u8;
    byte
}

/// What one accepted state adds to the mover's [`crate::unit::Motion`] and announces in its
/// broadcast (the payload of [`crate::effect::Effect::MovementBroadcast`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AcceptedState {
    /// The parts the broadcast announces.
    pub parts: SyncParts,
    /// The state's velocity in cm/s, if it carried one.
    pub velocity: Option<Vec3>,
    /// The state's movement mode, if it carried one.
    pub movement_mode: Option<EMovementMode>,
    /// The state's owner timestamp (the mover's `UWorld::RealTimeSeconds`).
    pub owner_timestamp: f64,
    /// The state's world time (the mover's `UWorld::TimeSeconds`).
    pub world_time_s: f64,
}

impl AcceptedState {
    /// The broadcast parts of a client state the speed check accepted, or of a state without a
    /// position; `None` when its timestamps are not finite (the session refuses such a state as
    /// malformed before it gets here).
    pub fn of(state: &PositionSmoothsyncStateSmoothSyncState) -> Option<Self> {
        if !state.owner_timestamp.is_finite() || !state.world_time_seconds.is_finite() {
            return None;
        }
        Some(Self {
            parts: SyncParts::of(state),
            velocity: velocity_of(state),
            movement_mode: state.movement_mode,
            owner_timestamp: state.owner_timestamp,
            world_time_s: state.world_time_seconds,
        })
    }
}

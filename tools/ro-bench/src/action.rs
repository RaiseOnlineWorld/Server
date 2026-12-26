//! What a player sends of its own accord, and when it is due.

use crate::scenario::{WALK_CM_PER_S, walk};
use glam::Vec3;
use ro_game::movement::broadcast::{SyncParts, velocity_bytes, yaw_byte};
use ro_protocol::TcpMessage;
use ro_protocol::enums::{MagicOpcodeBluePrint, MagicSendType, ReplicationType};
use ro_protocol::tcp::{
    PositionSmoothsyncState, PositionSmoothsyncStateSmoothSyncState, SkillCast,
};
use std::time::Duration;

/// Whom an attack names.
#[derive(Debug, Clone, Copy)]
pub struct Target {
    /// Its kind.
    pub registry: ReplicationType,
    /// Its actor id.
    pub actor_id: u64,
    /// How far away it is.
    pub distance_cm: f32,
}

/// Whether something that happens every `period` is due at `now`; if so, `next` moves on by whole
/// periods until it lies ahead: what was missed is not caught up, and players that were out of step
/// stay so.
pub fn due(next: &mut Duration, period: Duration, now: Duration) -> bool {
    let Some(behind) = now.checked_sub(*next) else {
        return false;
    };
    let missed = behind
        .as_nanos()
        .checked_div(period.as_nanos())
        .unwrap_or(0);
    let periods = u32::try_from(missed).unwrap_or(u32::MAX).saturating_add(1);
    *next = next.saturating_add(period.saturating_mul(periods));
    true
}

/// The movement state of a walking player: position, facing and velocity.
pub fn movement(home: Vec3, walking: Duration, client_time: Duration) -> PositionSmoothsyncState {
    let at = walk(home, walking);
    let outward = (at - home).normalize_or_zero();
    // Along the circle, counter-clockwise.
    let velocity = Vec3::new(-outward.y, outward.x, 0.0) * WALK_CM_PER_S;
    let yaw_deg = velocity.y.atan2(velocity.x).to_degrees();
    let [x, y, z] = velocity_bytes(velocity);
    let parts = SyncParts {
        position: true,
        rotation: true,
        velocity: true,
        movement_mode: false,
        at_position_rest: false,
        at_rotation_rest: false,
    };
    PositionSmoothsyncState {
        smooth_sync_state: PositionSmoothsyncStateSmoothSyncState {
            sync_flags: parts.flags(),
            owner_timestamp: client_time.as_secs_f64(),
            world_time_seconds: client_time.as_secs_f64(),
            movement_mode: None,
            position_x: Some(at.x),
            position_y: Some(at.y),
            position_z: Some(at.z),
            yaw_byte: Some(yaw_byte(yaw_deg)),
            velocity_x_byte: Some(x),
            velocity_y_byte: Some(y),
            velocity_z_byte: Some(z),
            angular_velocity_x: None,
            angular_velocity_y: None,
            angular_velocity_z: None,
        },
    }
}

/// An instant cast at `target`.
pub fn cast(skill: i32, target: &Target) -> TcpMessage {
    TcpMessage::SkillCast(SkillCast {
        phase: MagicOpcodeBluePrint::MagicCasting,
        cast_mode: MagicSendType::Target,
        skill_id: skill.unsigned_abs(),
        target_actor_id: Some(target.actor_id),
        target_registry: Some(target.registry),
        target_location_x: Some(0.0),
        target_location_y: Some(0.0),
        target_location_z: Some(0.0),
        target_pos_x: None,
        target_pos_y: None,
        target_pos_z: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_deadline_keeps_its_step_and_never_catches_up() {
        let ms = Duration::from_millis;
        let mut next = ms(100);
        assert!(!due(&mut next, ms(200), ms(99)));
        assert!(due(&mut next, ms(200), ms(110)));
        assert_eq!(next, ms(300));
        assert!(due(&mut next, ms(200), ms(5_000)));
        assert_eq!(next, ms(5_100));
    }

    #[test]
    fn a_walking_player_faces_the_way_it_goes() {
        let state = movement(Vec3::ZERO, Duration::ZERO, Duration::from_secs(3)).smooth_sync_state;
        // At the east of its circle it goes north: a quarter turn, 64 of 256.
        assert_eq!(
            (state.position_x, state.position_y),
            (Some(crate::scenario::WALK_RADIUS_CM), Some(0.0))
        );
        assert_eq!(state.yaw_byte, Some(64));
        assert_eq!(state.owner_timestamp, 3.0);
    }
}

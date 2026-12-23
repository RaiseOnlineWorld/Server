//! Golden test of the movement broadcast s2c 0x02/0x02 (Phase 2 Task 21, R-PROTO-8, R-TEST-3/4)
//! against `tests/golden/2026-12-04/tcp-frames.jsonl`: every captured broadcast of a player is
//! written again by a player whose unit holds the captured state (position, yaw, velocity, movement
//! mode, timestamps; constructed from the decoded capture, never copied into the server, R-PROTO-9)
//! with the parts its sync flags announce, and must be the captured message, so its bytes are the
//! captured bytes. No tolerance.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{player, warrior_row};
use glam::Vec3;
use ro_game::movement::broadcast::{SyncParts, yaw_from_byte};
use ro_game::unit::ActorId;
use ro_pcap::{Fixture, assert_non_vacuous, load_fixture};
use ro_protocol::tcp::{PositionSmoothsyncBroadcast, PositionSmoothsyncStateSmoothSyncState};
use ro_protocol::{Dir, TcpMessage, decode_tcp, facts};

/// The captured broadcasts of players (actor kind 0) in the fixture: 94 in each of
/// `zone-20261204-141121-multi`, `zone-only-27000.pcap`, `zone-subnet-all.pcap` and
/// `zone-full-20261204-194822-ALLIFACES`.
const CAPTURED: usize = 376;

fn captured() -> Vec<(String, PositionSmoothsyncBroadcast, Vec<u8>)> {
    let fx = load_fixture("2026-12-04", "tcp-frames");
    let mut out = Vec::new();
    for r in &fx.records {
        if r["dir"] != "s2c" {
            continue;
        }
        let bytes = hex::decode(r["payload_hex"].as_str().unwrap()).unwrap();
        if let Ok(TcpMessage::PositionSmoothsyncBroadcast(b)) = decode_tcp(Dir::S2C, &bytes) {
            out.push((r["source_ref"].as_str().unwrap().to_owned(), b, bytes));
        }
    }
    out
}

fn bit(flags: u8, fact: i64) -> bool {
    flags & u8::try_from(fact).unwrap() != 0
}

#[tokio::test]
async fn broadcast_layout_matches_capture() {
    let fx = load_fixture("2026-12-04", "tcp-frames");
    let all = captured();
    assert_eq!(all.len(), CAPTURED);
    let mut compared = 0;
    for (source, theirs, bytes) in &all {
        assert_eq!(theirs.actor_kind, 0, "{source}: a player");
        let s = &theirs.smooth_sync_state;
        let flags = s.sync_flags;
        let parts = SyncParts {
            position: bit(flags, facts::TCP_SMOOTHSYNC_FLAG_POSITION),
            rotation: bit(flags, facts::TCP_SMOOTHSYNC_FLAG_ROTATION),
            velocity: bit(flags, facts::TCP_SMOOTHSYNC_FLAG_VELOCITY),
            movement_mode: bit(flags, facts::TCP_SMOOTHSYNC_FLAG_MOVEMENT_MODE),
            at_position_rest: bit(flags, facts::TCP_SMOOTHSYNC_FLAG_AT_POSITION_REST),
            at_rotation_rest: bit(flags, facts::TCP_SMOOTHSYNC_FLAG_AT_ROTATION_REST),
        };
        assert_eq!(
            parts.flags(),
            flags,
            "{source}: no angular velocity or scale"
        );
        // The state as the server keeps it.
        let mut p = player(&warrior_row(), 1);
        p.actor_id = ActorId::new(theirs.actor_id).unwrap();
        if let (Some(x), Some(y), Some(z)) = (s.position_x, s.position_y, s.position_z) {
            p.unit.position = Vec3::new(x, y, z);
        }
        if let Some(yaw) = s.yaw_byte {
            p.unit.yaw_deg = yaw_from_byte(yaw);
        }
        let as_client = PositionSmoothsyncStateSmoothSyncState {
            sync_flags: flags,
            owner_timestamp: s.owner_timestamp,
            world_time_seconds: s.world_time_seconds,
            movement_mode: s.movement_mode,
            position_x: s.position_x,
            position_y: s.position_y,
            position_z: s.position_z,
            yaw_byte: s.yaw_byte,
            velocity_x_byte: s.velocity_x_byte,
            velocity_y_byte: s.velocity_y_byte,
            velocity_z_byte: s.velocity_z_byte,
            angular_velocity_x: None,
            angular_velocity_y: None,
            angular_velocity_z: None,
        };
        p.unit.motion.velocity = ro_game::movement::broadcast::velocity_of(&as_client);
        p.unit.motion.movement_mode = s.movement_mode;
        p.unit.motion.owner_timestamp = Some(s.owner_timestamp);
        p.unit.motion.world_time_s = Some(s.world_time_seconds);
        let ours = p.position_broadcast(parts).unwrap();
        assert_eq!(&ours, theirs, "{source}");
        let mut written = Vec::new();
        TcpMessage::PositionSmoothsyncBroadcast(ours)
            .encode(&mut written)
            .unwrap();
        assert_eq!(&written, bytes, "{source}: byte for byte");
        compared += 1;
    }
    assert_non_vacuous(
        compared,
        &Fixture {
            records: Vec::new(),
            min_samples: fx.min_samples.min(CAPTURED),
        },
    );
    assert_eq!(compared, CAPTURED);
}

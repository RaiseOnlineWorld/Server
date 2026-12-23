//! The movement states s2c 0x02/0x02 of a spawned NPC.

use super::*;
use ro_util::Clock;

// covers: tcp:0x02:position_smoothsync_broadcast
#[tokio::test]
async fn npc_movement_comes_from_the_canonical_position() {
    let mut w = Wire::new(1, 0).await;
    let (key, npc) = w.only();
    let _ = tcp(&mut w).await;
    let to = npc.unit.position + Vec3::new(150.0, 40.0, 0.0);
    let velocity = Vec3::new(300.0, 80.0, 0.0);
    w.place(key, to, 15.0, Some(velocity));
    w.later(INTERVAL_MS);
    let moved = states(&tcp(&mut w).await);
    assert_eq!(moved.len(), 1);
    let s = &moved[0].smooth_sync_state;
    assert_eq!(moved[0].actor_id, npc.actor_id.get());
    assert_eq!(
        (s.position_x, s.position_y, s.position_z),
        (Some(to.x), Some(to.y), Some(to.z))
    );
    assert_eq!(s.yaw_byte, Some(yaw_byte(15.0)));
    let v = velocity_bytes(velocity);
    assert_eq!(
        (s.velocity_x_byte, s.velocity_y_byte, s.velocity_z_byte),
        (Some(v[0]), Some(v[1]), Some(v[2]))
    );
    assert_eq!(s.movement_mode, Some(EMovementMode::MoveWalking));
    assert_eq!(
        s.sync_flags, 43,
        "position, yaw, velocity, movement mode; turned since the spawn"
    );
    assert!(s.angular_velocity_x.is_none());
}

#[tokio::test]
async fn moving_npc_writes_its_state_every_interval_on_the_tick_grid_and_once_at_the_stop() {
    let mut w = Wire::new(1, 0).await;
    let (key, npc) = w.only();
    let _ = tcp(&mut w).await;
    let mut position = npc.unit.position;
    let velocity = Vec3::new(300.0, 0.0, 0.0);
    // 2 s of walking at the engine's tick period: a state at the first tick, then one every sixth
    // tick (200 ms at 30 Hz as whole ticks), never a seventh.
    for _ in 0..60 {
        position += velocity * TICK_PERIOD.as_secs_f32();
        w.place(key, position, 0.0, Some(velocity));
        w.step();
    }
    let walked = states(&tcp(&mut w).await);
    assert_eq!(walked.len(), 10, "ticks 1, 7, 13, ..., 55 of 60");
    // The harness clock moves by its own resolution per step (whole milliseconds of the tick
    // period): the states are six of its steps apart, never seven.
    let before = w.h.clock.now();
    w.h.clock.advance(TICK_PERIOD);
    let step = w.h.clock.now().saturating_duration_since(before);
    let interval = step * u32::try_from(INTERVAL_TICKS).unwrap();
    for pair in walked.windows(2) {
        let (a, b) = (&pair[0].smooth_sync_state, &pair[1].smooth_sync_state);
        let dt = b.world_time_seconds - a.world_time_seconds;
        assert_eq!(
            (dt * 1e9).round(),
            (interval.as_secs_f64() * 1e9).round(),
            "exactly six ticks apart"
        );
        assert!(b.owner_timestamp > a.owner_timestamp);
    }
    // Moving straight: the yaw did not change, so the rotational rest flag (171) after the first.
    assert_eq!(walked[0].smooth_sync_state.sync_flags, 43);
    assert!(
        walked[1..]
            .iter()
            .all(|s| s.smooth_sync_state.sync_flags == 171)
    );
    // The stop: one settled state at the next interval, then nothing while it stands.
    w.place(key, position, 0.0, None);
    for _ in 0..30 {
        w.step();
    }
    let after = states(&tcp(&mut w).await);
    assert_eq!(after.len(), 1, "one state at the stop");
    let s = &after[0].smooth_sync_state;
    assert_eq!(
        s.sync_flags, 235,
        "both rest flags (the captured settled state)"
    );
    assert_eq!(
        (s.velocity_x_byte, s.velocity_y_byte, s.velocity_z_byte),
        (Some(128), Some(128), Some(128))
    );
    assert_eq!(s.position_x, Some(position.x));
}

#[tokio::test]
async fn a_monster_killed_while_walking_sends_one_settled_state_then_nothing() {
    let mut w = Wire::new(1, 0).await;
    let (key, npc) = w.only();
    let _ = tcp(&mut w).await;
    let velocity = Vec3::new(300.0, 0.0, 0.0);
    let mut position = npc.unit.position;
    for _ in 0..12 {
        position += velocity * TICK_PERIOD.as_secs_f32();
        w.place(key, position, 0.0, Some(velocity));
        w.step();
    }
    assert!(!states(&tcp(&mut w).await).is_empty(), "it walked");
    w.kill(key);
    // The death stops the motion; a late move of the dead body does not walk it either.
    assert!(w.npc(key).unit.motion.velocity.is_none());
    w.place(key, position, 0.0, Some(velocity));
    for _ in 0..60 {
        w.step();
    }
    let after = states(&tcp(&mut w).await);
    assert_eq!(
        after.len(),
        1,
        "one settled state, then nothing through the corpse time"
    );
    let s = &after[0].smooth_sync_state;
    assert_eq!(s.sync_flags, 235);
    assert_eq!(
        (s.velocity_x_byte, s.velocity_y_byte, s.velocity_z_byte),
        (Some(128), Some(128), Some(128))
    );
}

#[tokio::test]
async fn an_unobserved_moving_npc_writes_its_first_state_once_back_in_view() {
    // The monster walks outside every view: nothing is written and its broadcast records nothing,
    // so its first state in view is a first state (no rotational rest flag: sync flags 43).
    let mut w = Wire::new_from(content_with(slot_at(1, FAR)), 0).await;
    let (key, npc) = w.only();
    assert!(w.observers(key).is_empty());
    let _ = tcp(&mut w).await;
    let velocity = Vec3::new(300.0, 0.0, 0.0);
    let mut position = npc.unit.position;
    for _ in 0..30 {
        position += velocity * TICK_PERIOD.as_secs_f32();
        w.place(key, position, 0.0, Some(velocity));
        w.step();
    }
    assert!(
        states(&tcp(&mut w).await).is_empty(),
        "nothing while nobody sees it"
    );
    // Into view, still walking with the same heading.
    let mut position = w.h.viewer_at() + Vec3::X * 1000.0;
    for _ in 0..12 {
        position += velocity * TICK_PERIOD.as_secs_f32();
        w.place(key, position, 0.0, Some(velocity));
        w.step();
    }
    assert_eq!(w.h.opens_of(npc.net.net_guid).len(), 1, "opened");
    let seen = states(&tcp(&mut w).await);
    assert!(!seen.is_empty());
    assert_eq!(
        seen[0].smooth_sync_state.sync_flags, 43,
        "no state was recorded while it was unobserved"
    );
}

/// The messages queued so far (for the per-tick reads of the movement tests).
async fn tcp_quick(w: &mut Wire) -> Vec<TcpMessage> {
    w.h.tcp.drain().await.into_iter().map(unwrapped).collect()
}

#[tokio::test]
async fn npc_without_observers_writes_nothing() {
    // The monster spawns outside the grid cells of every viewer: nobody observes it, and its walk
    // writes nothing (the next test shows that its broadcast records nothing either).
    let mut w = Wire::new_from(content_with(slot_at(1, FAR)), 0).await;
    let (key, npc) = w.only();
    assert!(w.observers(key).is_empty());
    assert!(!w.filed_near(key, w.h.viewer_at(), 9000));
    let _ = tcp(&mut w).await;
    let mut position = npc.unit.position;
    for _ in 0..24 {
        position += Vec3::X * 10.0;
        w.place(key, position, 0.0, Some(Vec3::new(300.0, 0.0, 0.0)));
        w.step();
    }
    assert!(states(&tcp(&mut w).await).is_empty(), "nothing is written");
}

#[tokio::test]
async fn movement_timestamps_increase_strictly_per_actor() {
    let mut w = Wire::new(3, 0).await;
    let keys: Vec<NpcKey> = w.npcs().iter().map(|(k, _)| *k).collect();
    let _ = tcp(&mut w).await;
    let mut seen: std::collections::BTreeMap<u64, Vec<(f64, f64)>> = Default::default();
    for round in 0..12 {
        for key in &keys {
            let npc = w.npc(*key);
            let velocity = if round % 4 == 3 {
                None
            } else {
                Some(Vec3::new(200.0, 100.0, 0.0))
            };
            w.place(*key, npc.unit.position + Vec3::X * 5.0, 30.0, velocity);
        }
        // Two ticks at the same instant: nothing may repeat a timestamp.
        w.h.ack();
        w.later(INTERVAL_MS / 2);
        for state in states(&tcp_quick(&mut w).await) {
            let s = state.smooth_sync_state;
            seen.entry(state.actor_id)
                .or_default()
                .push((s.owner_timestamp, s.world_time_seconds));
        }
    }
    assert_eq!(seen.len(), 3, "every actor wrote");
    for (actor, times) in &seen {
        assert!(times.len() >= 2, "{actor}");
        for pair in times.windows(2) {
            assert!(
                pair[1].0 > pair[0].0,
                "owner timestamps of {actor}: {times:?}"
            );
            assert!(pair[1].1 > pair[0].1, "world times of {actor}: {times:?}");
        }
    }
    // One clock for both: the server has no drift of a real time over a game time (guessed).
    for times in seen.values() {
        assert!(times.iter().all(|(owner, world)| owner == world));
    }
}
